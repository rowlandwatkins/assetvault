# Synthetic MCP client fixture

`demo.pvlib` is a disposable encrypted AssetVault used by `scripts/test-mcp-client.py`, `scripts/test-mcp-pi-client.py`, and the MCP service tests. It contains no personal data.

- Password: `guide` (intentionally public and only for this synthetic fixture)
- `ada.jpg`: project synthetic camera-EXIF image, one Ada face, caption `Existing`, internal concept `assetvault:custom`
- `hidden.jpg`: distinct synthetic image, one Ada face, marked `assetvault:hidden`
- SHA-256: `ad038241d99c2989663b61ab95cc55f5d338cfa90eeaade0a34e3addea5bac1a`

The clients copy this file to a temporary directory before every run; the checked-in fixture is never mutated. Run the real Pi CLI/SDK/low-level acceptance with Pi 1.11+ and Node 22+ installed:

```sh
python3 scripts/test-mcp-pi-client.py
# Non-standard locations can be supplied explicitly:
python3 scripts/test-mcp-pi-client.py --pi /path/to/pi --node /path/to/node
```

Regenerate from the repository root (vault IDs, salts, and therefore the file hash will change):

```sh
ASSETVAULT_MCP_FIXTURE=tests/fixtures/mcp/demo.pvlib \
  cargo test mcp::service::tests::generate_mcp_client_fixture -- --ignored --exact --nocapture
```

Update the hash above after regeneration. The generator exists only under `cfg(test)` and is not included in application binaries.

## Individual face-removal fixture

`remove-face-demo.pvlib` is a separate synthetic vault for `scripts/test-remove-face-vault.py`. It contains no personal data and uses the same intentionally public password `guide`.

- `first.jpg`: two assigned Ada detections with distinct boxes and person details
- `second.jpg`: one assigned Ada detection belonging to a different person ID
- `stray.jpg`: one unnamed detection
- SHA-256: `1326b93701286368bc66abe4867b456a28955f49579dac076326afdef2150c03`

The driver copies this file before testing. After the removals, verify the modified copy and restart overlays with:

```sh
ASSETVAULT_VERIFY_REMOVE_VAULT=/tmp/av-remove-vault-linux/Documents/demo.pvlib \
  cargo test faces::vault::tests::verify_remove_face_vault_fixture -- --ignored --exact --nocapture
ASSETVAULT_REOPEN_ONLY=1 python3 scripts/test-remove-face-vault.py
```

Run the folder flow with a fresh synthetic SQLite index:

```sh
python3 scripts/fixture-remove-face-folder.py /tmp/av-remove-folder-linux
python3 scripts/test-remove-face-folder.py
```

Run the vault flow with a fresh copy of this fixture:

```sh
python3 scripts/test-remove-face-vault.py
```

Regenerate the checked-in fixture (IDs, salts, and hash will change):

```sh
ASSETVAULT_REMOVE_FACE_FIXTURE=tests/fixtures/mcp/remove-face-demo.pvlib \
  cargo test faces::vault::tests::generate_remove_face_vault_fixture -- --ignored --exact --nocapture
```

Update the hash above after regeneration. Both generator and verifier exist only under `cfg(test)`.
