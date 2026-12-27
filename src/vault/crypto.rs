use crate::vault::LibraryError;
use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, Payload};
use chacha20poly1305::{Key, KeyInit, XChaCha20Poly1305, XNonce};
use rand::Rng;
use zeroize::Zeroizing;

pub(crate) const KEY_LEN: usize = 32;
pub(crate) const NONCE_LEN: usize = 24;
pub(crate) const TAG_LEN: usize = 16;
pub(crate) const SALT_LEN: usize = 16;

pub(crate) const ARGON2ID: u32 = 1;

pub(crate) const DEFAULT_M_COST: u32 = 128 * 1024;
pub(crate) const DEFAULT_T_COST: u32 = 3;
pub(crate) const DEFAULT_P_COST: u32 = 1;

// The header is unauthenticated until the key has been derived, so a crafted
// file could otherwise demand terabytes of memory or years of work.
pub(crate) const MAX_M_COST: u32 = 1024 * 1024; // 1 GiB, in KiB
pub(crate) const MAX_T_COST: u32 = 16;
pub(crate) const MAX_P_COST: u32 = 16;

const BLOB_CONTEXT: &str = "pvlib v1 blob";
const META_CONTEXT: &str = "pvlib v1 meta";
const COMMIT_CONTEXT: &str = "pvlib v1 commit";

pub(crate) type SecretKey = Zeroizing<[u8; KEY_LEN]>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct KdfParams {
    pub(crate) algorithm: u32,
    pub(crate) m_cost: u32,
    pub(crate) t_cost: u32,
    pub(crate) p_cost: u32,
}

impl Default for KdfParams {
    fn default() -> Self {
        Self {
            algorithm: ARGON2ID,
            m_cost: DEFAULT_M_COST,
            t_cost: DEFAULT_T_COST,
            p_cost: DEFAULT_P_COST,
        }
    }
}

#[derive(Clone)]
pub(crate) struct Keys {
    pub(crate) blob: SecretKey,
    pub(crate) meta: SecretKey,
    pub(crate) commit: SecretKey,
}

impl Keys {
    pub(crate) fn from_master(master: &SecretKey) -> Self {
        Self {
            blob: Zeroizing::new(blake3::derive_key(BLOB_CONTEXT, master.as_slice())),
            meta: Zeroizing::new(blake3::derive_key(META_CONTEXT, master.as_slice())),
            commit: Zeroizing::new(blake3::derive_key(COMMIT_CONTEXT, master.as_slice())),
        }
    }
}

impl std::fmt::Debug for Keys {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Keys(<redacted>)")
    }
}

pub(crate) fn random_bytes<const N: usize>() -> [u8; N] {
    let mut bytes = [0u8; N];
    rand::rng().fill_bytes(&mut bytes);
    bytes
}

pub(crate) fn random_master_key() -> SecretKey {
    Zeroizing::new(random_bytes::<KEY_LEN>())
}

pub(crate) fn derive_kek(
    password: &str,
    salt: &[u8; SALT_LEN],
    params: KdfParams,
) -> Result<SecretKey, LibraryError> {
    if params.algorithm != ARGON2ID {
        return Err(LibraryError::UnsupportedKdf(params.algorithm));
    }
    if params.m_cost > MAX_M_COST || params.t_cost > MAX_T_COST || params.p_cost > MAX_P_COST {
        return Err(LibraryError::Kdf(
            "the file asks for more memory or work than AssetVault allows".into(),
        ));
    }

    let argon2 = Argon2::new(
        Algorithm::Argon2id,
        Version::V0x13,
        Params::new(params.m_cost, params.t_cost, params.p_cost, Some(KEY_LEN))
            .map_err(|error| LibraryError::Kdf(error.to_string()))?,
    );

    let mut kek = Zeroizing::new([0u8; KEY_LEN]);
    argon2
        .hash_password_into(password.as_bytes(), salt, kek.as_mut_slice())
        .map_err(|error| LibraryError::Kdf(error.to_string()))?;

    Ok(kek)
}

pub(crate) fn seal(
    key: &[u8; KEY_LEN],
    nonce: &[u8; NONCE_LEN],
    aad: &[u8],
    plaintext: &[u8],
) -> Result<Vec<u8>, LibraryError> {
    XChaCha20Poly1305::new(&Key::from(*key))
        .encrypt(
            &XNonce::from(*nonce),
            Payload {
                msg: plaintext,
                aad,
            },
        )
        .map_err(|_| LibraryError::Corrupt("could not encrypt"))
}

pub(crate) fn open(
    key: &[u8; KEY_LEN],
    nonce: &[u8; NONCE_LEN],
    aad: &[u8],
    ciphertext: &[u8],
) -> Result<Vec<u8>, LibraryError> {
    XChaCha20Poly1305::new(&Key::from(*key))
        .decrypt(
            &XNonce::from(*nonce),
            Payload {
                msg: ciphertext,
                aad,
            },
        )
        .map_err(|_| LibraryError::Corrupt("authentication failed"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_params() -> KdfParams {
        KdfParams {
            m_cost: 8,
            t_cost: 1,
            ..KdfParams::default()
        }
    }

    #[test]
    fn the_same_password_and_salt_derive_the_same_key() {
        let salt = [7u8; SALT_LEN];

        let first = derive_kek("hunter2", &salt, test_params()).unwrap();
        let second = derive_kek("hunter2", &salt, test_params()).unwrap();

        assert_eq!(first.as_slice(), second.as_slice());
    }

    #[test]
    fn a_different_salt_derives_a_different_key() {
        let first = derive_kek("hunter2", &[1u8; SALT_LEN], test_params()).unwrap();
        let second = derive_kek("hunter2", &[2u8; SALT_LEN], test_params()).unwrap();

        assert_ne!(first.as_slice(), second.as_slice());
    }

    #[test]
    fn the_three_subkeys_differ_from_each_other_and_from_the_master() {
        let master = random_master_key();
        let keys = Keys::from_master(&master);

        assert_ne!(keys.blob.as_slice(), keys.meta.as_slice());
        assert_ne!(keys.meta.as_slice(), keys.commit.as_slice());
        assert_ne!(keys.blob.as_slice(), master.as_slice());
    }

    #[test]
    fn a_sealed_message_opens_with_the_same_key_nonce_and_aad() {
        let key = [3u8; KEY_LEN];
        let nonce = [5u8; NONCE_LEN];

        let sealed = seal(&key, &nonce, b"context", b"a photo").unwrap();

        assert_eq!(open(&key, &nonce, b"context", &sealed).unwrap(), b"a photo");
    }

    #[test]
    fn opening_with_different_aad_fails() {
        let key = [3u8; KEY_LEN];
        let nonce = [5u8; NONCE_LEN];

        let sealed = seal(&key, &nonce, b"context", b"a photo").unwrap();

        assert!(open(&key, &nonce, b"elsewhere", &sealed).is_err());
    }

    #[test]
    fn a_flipped_ciphertext_bit_fails_to_open() {
        let key = [3u8; KEY_LEN];
        let nonce = [5u8; NONCE_LEN];

        let mut sealed = seal(&key, &nonce, b"context", b"a photo").unwrap();
        sealed[0] ^= 1;

        assert!(open(&key, &nonce, b"context", &sealed).is_err());
    }

    #[test]
    fn a_sealed_message_is_the_plaintext_length_plus_a_tag() {
        let sealed = seal(&[3u8; KEY_LEN], &[5u8; NONCE_LEN], b"", b"0123456789").unwrap();

        assert_eq!(sealed.len(), 10 + TAG_LEN);
    }
}
