//! One Raya at a time. A second start asks the first to come forward; so can a shortcut set in the desktop's own settings, where
//! the system doesn't let programs have one: `raya --open`, `raya --listen`.

use anyhow::Result;
use raya_core::files;
use serde::{Deserialize, Serialize};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    path::Path,
    thread,
    time::Duration,
};

#[derive(Default, Serialize, Deserialize)]
struct Link {
    port: u16,
    /// Pages in a browser can reach the port too, but not read this.
    secret: String,
}

/// Whether a Raya that runs already took the message.
pub fn pass_on(home: &Path, message: &str) -> bool {
    let link: Link = files::read(&home.join("link.json")).unwrap_or_default();
    if link.port == 0 {
        return false;
    }
    let sent = || -> std::io::Result<bool> {
        let mut stream = TcpStream::connect_timeout(&([127, 0, 0, 1], link.port).into(), Duration::from_millis(500))?;
        stream.set_read_timeout(Some(Duration::from_secs(2)))?;
        writeln!(stream, "{} {message}", link.secret)?;
        let mut answer = String::new();
        BufReader::new(stream.take(16)).read_line(&mut answer)?;
        Ok(answer.trim() == "raya")
    };
    sent().unwrap_or_default()
}

pub fn listen(home: &Path, on_message: impl Fn(&str) + Send + 'static) -> Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let link = Link { port: listener.local_addr()?.port(), secret: raya_brain::local::secret()? };
    files::write(&home.join("link.json"), &serde_json::to_string(&link)?)?;
    thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let mut line = String::new();
            if BufReader::new((&stream).take(256)).read_line(&mut line).is_err() {
                continue;
            }
            match line.trim().split_once(' ') {
                Some((secret, message)) if secret == link.secret => {
                    let _ = stream.write_all(b"raya\n");
                    on_message(message);
                }
                _ => (),
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn only_those_who_know_the_secret_are_heard() {
        let folder = tempfile::tempdir().unwrap();
        assert!(!pass_on(folder.path(), "open"), "nobody is there");
        let (heard, messages) = mpsc::channel();
        listen(folder.path(), move |message| heard.send(message.to_string()).unwrap()).unwrap();
        let link: Link = files::read(&folder.path().join("link.json")).unwrap();
        // What a page in a browser could send.
        for wrong in ["GET /open HTTP/1.1\r\n\r\n", "wrong open\n", "\n"] {
            let mut stream = TcpStream::connect(("127.0.0.1", link.port)).unwrap();
            stream.write_all(wrong.as_bytes()).unwrap();
            let mut answer = String::new();
            let _ = stream.read_to_string(&mut answer);
            assert_eq!(answer, "", "{wrong}");
        }
        assert!(pass_on(folder.path(), "listen"));
        assert_eq!(messages.recv_timeout(Duration::from_secs(2)).as_deref(), Ok("listen"));
        assert!(messages.try_recv().is_err());
    }
}
