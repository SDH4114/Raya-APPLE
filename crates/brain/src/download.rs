//! Fetching large files: goes on where it stopped, and keeps nothing whose checksum is wrong.

use anyhow::{Result, bail};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::Path,
    time::Duration,
};

pub struct Wanted<'a> {
    pub url: &'a str,
    /// Empty where nobody gives one: small files of models that the user chose. Those have only their length to go by.
    pub sha256: &'a str,
    pub bytes: u64,
}

/// `on_progress` gets the bytes there are so far; `false` from it stops, and the next time goes on from there.
pub fn fetch(wanted: &Wanted, to: &Path, on_progress: &mut dyn FnMut(u64) -> bool) -> Result<()> {
    if to.is_file() {
        return Ok(());
    }
    fs::create_dir_all(to.parent().unwrap_or(Path::new(".")))?;
    let part = to.with_added_extension("part");
    let mut have = part.metadata().map_or(0, |m| m.len());
    if have > wanted.bytes {
        File::create(&part)?;
        have = 0;
    }
    if have < wanted.bytes {
        let config = ureq::Agent::config_builder().timeout_connect(Some(Duration::from_secs(15))).build();
        let mut request = ureq::Agent::from(config).get(wanted.url);
        if have > 0 {
            request = request.header("Range", format!("bytes={have}-"));
        }
        let response = request.call()?;
        let goes_on = response.status() == 206;
        let mut file = OpenOptions::new().create(true).write(true).append(goes_on).truncate(!goes_on).open(&part)?;
        if !goes_on {
            have = 0;
        }
        let mut body = response.into_body().into_reader();
        let mut buffer = vec![0; 256 << 10];
        loop {
            let n = body.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            file.write_all(&buffer[..n])?;
            have += n as u64;
            if have > wanted.bytes {
                bail!("The file is larger than it should be.");
            }
            if !on_progress(have) {
                bail!("The download was stopped.");
            }
        }
        file.sync_all()?;
        if have < wanted.bytes {
            bail!("The connection broke off. The download goes on from here next time.");
        }
    }
    if !wanted.sha256.is_empty() && checksum(&part)? != wanted.sha256 {
        // Emptied, so that the next time starts anew.
        File::create(&part)?;
        bail!("The file arrived damaged.");
    }
    Ok(fs::rename(part, to)?)
}

fn checksum(path: &Path) -> Result<String> {
    let (mut file, mut hash, mut buffer) = (File::open(path)?, Sha256::new(), vec![0; 1 << 20]);
    loop {
        match file.read(&mut buffer)? {
            0 => return Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect()),
            n => hash.update(&buffer[..n]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{net::TcpListener, thread};

    /// Serves "hello world" from whatever byte it's asked for, as often as asked.
    fn server(times: usize) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/file", listener.local_addr().unwrap());
        thread::spawn(move || {
            for _ in 0..times {
                let (mut stream, _) = listener.accept().unwrap();
                let mut buffer = [0; 2048];
                let n = stream.read(&mut buffer).unwrap();
                let head = String::from_utf8_lossy(&buffer[..n]).to_lowercase();
                let from: usize = head.split("bytes=").nth(1).and_then(|r| r.split('-').next()?.parse().ok()).unwrap_or(0);
                let body = &"hello world"[from..];
                let status = if from > 0 { "206 Partial Content" } else { "200 OK" };
                write!(stream, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            }
        });
        url
    }
    const HELLO: &str = "b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9";

    #[test]
    fn it_goes_on_where_it_stopped() {
        let folder = tempfile::tempdir().unwrap();
        let to = folder.path().join("a/file.gguf");
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::write(folder.path().join("a/file.gguf.part"), "hello ").unwrap();
        let (url, mut seen) = (server(1), vec![]);
        fetch(&Wanted { url: &url, sha256: HELLO, bytes: 11 }, &to, &mut |n| {
            seen.push(n);
            true
        })
        .unwrap();
        assert_eq!(fs::read_to_string(&to).unwrap(), "hello world");
        assert_eq!(seen, [11]);
    }

    #[test]
    fn a_wrong_file_is_not_kept() {
        let folder = tempfile::tempdir().unwrap();
        let to = folder.path().join("file");
        let url = server(2);
        let wrong = Wanted { url: &url, sha256: "00", bytes: 11 };
        assert!(fetch(&wrong, &to, &mut |_| true).unwrap_err().to_string().contains("damaged"));
        assert!(!to.exists());
        fetch(&Wanted { sha256: HELLO, ..wrong }, &to, &mut |_| true).unwrap();
    }
}
