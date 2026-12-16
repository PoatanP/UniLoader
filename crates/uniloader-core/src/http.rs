use std::io::Read;
use std::path::Path;
use std::sync::OnceLock;

use sha1::{Digest, Sha1};

use crate::error::{Error, IoCtx, Result};

pub const USER_AGENT: &str = concat!("UniLoader/", env!("CARGO_PKG_VERSION"));

pub fn client() -> &'static reqwest::blocking::Client {
    static C: OnceLock<reqwest::blocking::Client> = OnceLock::new();
    C.get_or_init(|| {
        reqwest::blocking::Client::builder()
            .user_agent(USER_AGENT)
            .timeout(std::time::Duration::from_secs(120))
            .build()
            .expect("http client")
    })
}

/// Download `url` to `dest` via a temp file, verifying SHA-1 when given.
pub fn download(url: &str, dest: &Path, expected_sha1: Option<&str>) -> Result<()> {
    let mut resp = client().get(url).send()?.error_for_status()?;
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).at(parent)?;
    }
    let tmp = dest.with_extension("part");
    let mut file = std::fs::File::create(&tmp).at(&tmp)?;
    let mut hasher = Sha1::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = resp.read(&mut buf).at(&tmp)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        std::io::Write::write_all(&mut file, &buf[..n]).at(&tmp)?;
    }
    drop(file);
    if let Some(want) = expected_sha1 {
        let got = hex::encode(hasher.finalize());
        if !got.eq_ignore_ascii_case(want) {
            let _ = std::fs::remove_file(&tmp);
            return Err(Error::Other(format!("checksum mismatch for {url}")));
        }
    }
    std::fs::rename(&tmp, dest).at(dest)
}

pub fn sha1_file(path: &Path) -> Result<String> {
    let data = std::fs::read(path).at(path)?;
    Ok(hex::encode(Sha1::digest(&data)))
}
