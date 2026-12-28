//! Explicit, public SafeTensor downloads to a folder. No vault or downloader
//! database involved. Only publish a complete, hash-checked file, never execute it.
use crate::{ai_search::Site, format_size};
use reqwest::{Url, blocking::Client};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    path::PathBuf,
    sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    time::Duration,
};

const DELIVERY: &str =
    "civitai-delivery-worker-prod.5ac0637cfd0766c97916cefa3764fbdf.r2.cloudflarestorage.com";
const RESERVE: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone)]
pub(crate) struct Source {
    pub name: String,
    pub bytes: u64,
    url: Url,
    pub(crate) sha256: [u8; 32],
}
#[derive(Clone)]
pub(crate) struct Download {
    pub source: Source,
    pub folder: PathBuf,
}
#[derive(Default)]
pub(crate) struct Progress {
    pub cancel: AtomicBool,
    pub received: AtomicU64,
    pub previews_done: std::sync::atomic::AtomicUsize,
    pub checking_existing: AtomicBool,
    pub archive_additions: std::sync::atomic::AtomicUsize,
}

fn trusted(url: &Url, host: &str) -> bool {
    url.scheme() == "https"
        && url.host_str() == Some(host)
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.fragment().is_none()
}
pub(crate) fn parse_sha256(hash: &str) -> Option<[u8; 32]> {
    if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut bytes = [0; 32];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hash[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(bytes)
}
impl Source {
    pub fn from_listing(file: &Value, version: u64, site: Site) -> Option<Self> {
        let name = file["name"].as_str()?;
        if file["type"] != "Model"
            || file["metadata"]["format"] != "SafeTensor"
            || !name.to_ascii_lowercase().ends_with(".safetensors")
            || name.starts_with('.')
            || name.contains(['/', '\\', ':'])
            || name.chars().any(char::is_control)
            || name.len() > 255
        {
            return None;
        }
        let url = Url::parse(file["downloadUrl"].as_str()?).ok()?;
        if !trusted(&url, site.host())
            || url.path() != format!("/api/download/models/{version}")
            || url
                .query_pairs()
                .any(|(key, _)| !matches!(&*key, "type" | "format" | "size" | "fp" | "fileId"))
        {
            return None;
        }
        let sha256 = parse_sha256(file["hashes"]["SHA256"].as_str()?)?;
        let bytes = (file["sizeKB"].as_f64()? * 1024.).round() as u64;
        if bytes == 0 {
            return None;
        }
        Some(Self {
            name: name.into(),
            url,
            bytes,
            sha256,
        })
    }
}

pub(crate) enum Failure {
    Cancelled,
    Error(String),
}
impl Failure {
    pub(crate) fn error(message: impl Into<String>) -> Self {
        Self::Error(message.into())
    }
}
impl Progress {
    pub(crate) fn check(&self) -> Result<(), Failure> {
        if self.cancel.load(Relaxed) {
            Err(Failure::Cancelled)
        } else {
            Ok(())
        }
    }
}

impl Download {
    pub fn run(&self, progress: &Progress) -> Result<(), Failure> {
        if crate::edition::is_store() {
            return Err(Failure::error(crate::edition::OFFLINE));
        }
        self.preflight()?;
        progress.check()?;
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .no_gzip()
            .no_brotli()
            .no_deflate()
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(60))
            .user_agent(concat!("AssetVault/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|_| Failure::error("Could not start HTTP client"))?;
        let get = |url| {
            client
                .get(url)
                .header("Accept-Encoding", "identity")
                .send()
                .map_err(|_| Failure::error("Could not connect to file server"))
        };
        let mut response = get(self.source.url.clone())?;
        if response.status().is_redirection() {
            let target = response
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| Url::parse(s).ok())
                .filter(|u| trusted(u, DELIVERY))
                .ok_or_else(|| Failure::error("Unrecognised file redirect"))?;
            progress.check()?;
            response = get(target)?;
        }
        if response.status() != reqwest::StatusCode::OK {
            return Err(Failure::error(format!(
                "File request returned HTTP {}",
                response.status().as_u16()
            )));
        }
        if response
            .content_length()
            .is_some_and(|len| len != self.source.bytes)
        {
            return Err(Failure::error("File size differs from listing"));
        }
        self.receive(response, progress)
    }
    fn preflight(&self) -> Result<(), Failure> {
        let dest = self.folder.join(&self.source.name);
        match dest.symlink_metadata() {
            Ok(_) => {
                return Err(Failure::error(
                    "File already exists — choose another folder",
                ));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(Failure::error("Cannot inspect destination")),
        }
        check_space(&self.folder, self.source.bytes)
    }
    pub(crate) fn receive(&self, mut input: impl Read, progress: &Progress) -> Result<(), Failure> {
        let mut temp = tempfile::Builder::new()
            .prefix(".assetvault-")
            .suffix(".part")
            .tempfile_in(&self.folder)
            .map_err(|_| Failure::error("Cannot create temporary file"))?;
        let mut digest = Sha256::new();
        let mut buf = vec![0u8; 256 * 1024];
        let mut total = 0u64;
        loop {
            progress.check()?;
            let n = input
                .read(&mut buf)
                .map_err(|_| Failure::error("Transfer interrupted"))?;
            if n == 0 {
                break;
            }
            total += n as u64;
            if total > self.source.bytes {
                return Err(Failure::error("Received more than the listed size"));
            }
            temp.write_all(&buf[..n])
                .map_err(|_| Failure::error("Cannot write to destination"))?;
            digest.update(&buf[..n]);
            progress.received.fetch_add(n as u64, Relaxed);
        }
        progress.check()?;
        if total != self.source.bytes {
            return Err(Failure::error("Incomplete download"));
        }
        if digest.finalize()[..] != self.source.sha256 {
            return Err(Failure::error("SHA-256 mismatch — discarded"));
        }
        temp.as_file()
            .sync_all()
            .map_err(|_| Failure::error("Could not flush file"))?;
        progress.check()?;
        temp.persist_noclobber(self.folder.join(&self.source.name))
            .map_err(|_| Failure::error("Cannot save file without overwriting"))?;
        Ok(())
    }
}

pub(crate) fn check_space(folder: &std::path::Path, bytes: u64) -> Result<(), Failure> {
    let available = crate::fsutil::available_space(folder)
        .map_err(|_| Failure::error("Cannot check free space"))?;
    if available.saturating_sub(RESERVE) < bytes {
        return Err(Failure::error(format!(
            "Not enough space for {} plus 64 MB reserve",
            format_size(bytes)
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::path::Path;
    fn sample() -> Value {
        json!({"type":"Model","name":"example.safetensors","metadata":{"format":"SafeTensor"},"sizeKB":3./1024.,"hashes":{"SHA256":"BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD"},"downloadUrl":"https://civitai.red/api/download/models/42?type=Model&format=SafeTensor"})
    }
    fn download(folder: &Path) -> Download {
        Download {
            source: Source::from_listing(&sample(), 42, Site::Red).unwrap(),
            folder: folder.into(),
        }
    }
    #[test]
    fn validates_provider_identity_hash_and_file_name() {
        let mut f = sample();
        assert!(Source::from_listing(&f, 43, Site::Red).is_none());
        assert!(Source::from_listing(&f, 42, Site::Com).is_none());
        for name in [
            "../../model.safetensors",
            "/model.safetensors",
            "model.pkl",
            "dir\\model.safetensors",
        ] {
            f["name"] = json!(name);
            assert!(Source::from_listing(&f, 42, Site::Red).is_none());
        }
        let mut f = sample();
        f["hashes"]["SHA256"] = json!("bad");
        assert!(Source::from_listing(&f, 42, Site::Red).is_none());
        assert!(!trusted(
            &Url::parse("https://unrelated.r2.cloudflarestorage.com/file").unwrap(),
            DELIVERY
        ));
    }
    #[test]
    #[cfg_attr(feature = "app-store", ignore = "checks the ordinary edition")]
    fn streams_a_multi_buffer_response_over_loopback() {
        use std::net::TcpListener;
        let dir = tempfile::tempdir().unwrap();
        let mut job = download(dir.path());
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        // Substitute a local fixture only after checking the listing URL.
        job.source.url = Url::parse(&format!(
            "http://{}/fixture",
            listener.local_addr().unwrap()
        ))
        .unwrap();
        let payload = vec![0x17; 640 * 1024 + 7];
        job.source.bytes = payload.len() as u64;
        job.source.sha256 = Sha256::digest(&payload).into();
        let server = std::thread::spawn(move || {
            let (mut conn, _) = listener.accept().unwrap();
            conn.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut request = Vec::new();
            while !request.ends_with(b"\r\n\r\n") {
                let mut b = [0];
                conn.read_exact(&mut b).unwrap();
                request.push(b[0]);
            }
            write!(
                conn,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                payload.len()
            )
            .unwrap();
            conn.write_all(&payload).unwrap();
        });
        let p = Progress::default();
        assert!(job.run(&p).is_ok());
        server.join().unwrap();
        assert_eq!(p.received.load(Relaxed), job.source.bytes);
        assert_eq!(
            dir.path().join(job.source.name).metadata().unwrap().len(),
            job.source.bytes
        );
    }
    #[test]
    fn store_edition_refuses_downloads() {
        let folder = tempfile::tempdir().unwrap();
        let result = crate::edition::as_store(|| download(folder.path()).run(&Progress::default()));
        assert!(matches!(result, Err(Failure::Error(m)) if m == crate::edition::OFFLINE));
        assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 0);
    }
    #[test]
    fn refuses_insufficient_space_before_requesting_data() {
        let dir = tempfile::tempdir().unwrap();
        let mut job = download(dir.path());
        job.source.bytes = u64::MAX;
        assert!(matches!(job.preflight(),Err(Failure::Error(s)) if s.contains("space")));
    }
    #[test]
    fn verified_download_is_published_once() {
        let dir = tempfile::tempdir().unwrap();
        let job = download(dir.path());
        let p = Progress::default();
        assert!(job.preflight().is_ok());
        assert!(job.receive(&b"abc"[..], &p).is_ok());
        assert_eq!(p.received.load(Relaxed), 3);
        assert!(job.preflight().is_err());
        assert!(job.receive(&b"abc"[..], &p).is_err());
        assert_eq!(
            std::fs::read(dir.path().join(&job.source.name)).unwrap(),
            b"abc"
        );
        assert_eq!(dir.path().read_dir().unwrap().count(), 1);
    }
    #[test]
    fn cancellation_bad_digest_and_wrong_size_leave_no_file() {
        let dir = tempfile::tempdir().unwrap();
        let job = download(dir.path());
        let p = Progress::default();
        for data in ["abd", "ab", "abcd"] {
            assert!(job.receive(data.as_bytes(), &p).is_err());
        }
        p.cancel.store(true, Relaxed);
        assert!(matches!(
            job.receive(&b"abc"[..], &p),
            Err(Failure::Cancelled)
        ));
        assert_eq!(dir.path().read_dir().unwrap().count(), 0);
    }
}
