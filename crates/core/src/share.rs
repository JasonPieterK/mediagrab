//! Local network file share with a random token, and QR code output.
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MAX_CONNS: usize = 16;

pub struct ShareServer {
    stop: Arc<AtomicBool>,
    addr: SocketAddr,
}

impl ShareServer {
    /// Stop the server. Open downloads may finish.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        // A dummy connection wakes up accept().
        let _ = TcpStream::connect(SocketAddr::from((Ipv4Addr::LOCALHOST, self.addr.port())));
    }
}

impl Drop for ShareServer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Own address on the local network. Falls back to 127.0.0.1.
pub fn local_ip() -> String {
    UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| s.connect("10.255.255.255:1").map(|_| s)) // No packet is sent.
        .and_then(|s| s.local_addr())
        .map(|a| a.ip().to_string())
        .unwrap_or_else(|_| "127.0.0.1".into())
}

fn token() -> String {
    // 9 bytes from the OS. 18 hex chars.
    let mut b = [0u8; 9];
    if getrandom::fill(&mut b).is_err() {
        // Fallback: clock bits. Weaker, but the link stays short lived.
        let n = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        b.copy_from_slice(&n.to_le_bytes()[..9]);
    }
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Serve only the given files. Bind on `bind` (use "0.0.0.0:0" for LAN). Returns (server, url).
pub fn share_files_on(
    paths: &[PathBuf],
    bind: &str,
    host: &str,
) -> std::io::Result<(ShareServer, String)> {
    let token = token();
    let mut files: HashMap<String, PathBuf> = HashMap::new();
    for (i, p) in paths.iter().filter(|p| p.is_file()).enumerate() {
        let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let mut key = format!("/{token}/{}", enc(name));
        if files.contains_key(&key) {
            key = format!("/{token}/{i}-{}", enc(name));
        }
        files.insert(key, p.clone());
    }
    let listener = TcpListener::bind(bind)?;
    let addr = listener.local_addr()?;
    let stop = Arc::new(AtomicBool::new(false));
    let (flag, index) = (stop.clone(), format!("/{token}/"));
    std::thread::spawn(move || {
        let files = Arc::new(files);
        let live = Arc::new(AtomicUsize::new(0));
        for conn in listener.incoming() {
            if flag.load(Ordering::SeqCst) {
                break;
            }
            if let Ok(c) = conn {
                if live.fetch_add(1, Ordering::SeqCst) >= MAX_CONNS {
                    live.fetch_sub(1, Ordering::SeqCst);
                    continue;
                }
                let (files, index, live) = (files.clone(), index.clone(), live.clone());
                std::thread::spawn(move || {
                    let _ = handle(c, &files, &index);
                    live.fetch_sub(1, Ordering::SeqCst);
                });
            }
        }
    });
    let url = format!("http://{host}:{}/{token}/", addr.port());
    Ok((ShareServer { stop, addr }, url))
}

/// Share files on the local network. Returns (server, index url).
pub fn share_files(paths: &[PathBuf]) -> std::io::Result<(ShareServer, String)> {
    share_files_on(paths, "0.0.0.0:0", &local_ip())
}

fn handle(mut c: TcpStream, files: &HashMap<String, PathBuf>, index: &str) -> std::io::Result<()> {
    // A silent or endless client must not hold a thread.
    c.set_read_timeout(Some(Duration::from_secs(5)))?;
    c.set_write_timeout(Some(Duration::from_secs(30)))?;
    let mut line = String::new();
    BufReader::new(c.try_clone()?.take(8192)).read_line(&mut line)?;
    let mut it = line.split_whitespace();
    let path = match (it.next(), it.next()) {
        (Some("GET"), Some(p)) => p,
        _ => return c.write_all(b"HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\n\r\n"),
    };
    if path == index {
        let mut links: Vec<_> = files.iter().collect();
        links.sort();
        let links: String = links
            .iter()
            .map(|(k, v)| {
                format!(
                    "<p><a href=\"{k}\">{}</a></p>",
                    esc(&v.file_name().unwrap_or_default().to_string_lossy())
                )
            })
            .collect();
        let body = format!("<meta name=\"viewport\" content=\"width=device-width\"><body style=\"font:18px sans-serif;padding:16px\"><h3>Grab media</h3>{links}");
        write!(c, "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\r\n{body}", body.len())
    } else if let Some(mut f) = files.get(path).and_then(|p| std::fs::File::open(p).ok()) {
        let len = f.metadata()?.len();
        write!(c, "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {len}\r\n\r\n")?;
        let mut buf = vec![0u8; 1 << 16];
        loop {
            let n = f.read(&mut buf)?;
            if n == 0 {
                return Ok(());
            }
            c.write_all(&buf[..n])?;
        }
    } else {
        c.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n")
    }
}

/// QR matrix with a 2 module border. true = dark. Empty on error.
pub fn qr_matrix(url: &str) -> Vec<Vec<bool>> {
    use qrcode::{Color, QrCode};
    let Ok(code) = QrCode::new(url.as_bytes()) else {
        return vec![];
    };
    let w = code.width();
    let b = 2;
    let mut m = vec![vec![false; w + 2 * b]; w + 2 * b];
    for (i, c) in code.to_colors().into_iter().enumerate() {
        m[i / w + b][i % w + b] = c == Color::Dark;
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get(port: u16, path: &str) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(s, "GET {path} HTTP/1.1\r\n\r\n").unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        out
    }

    #[test]
    fn routes_only_allowed_files() {
        let dir = std::env::temp_dir().join(format!("mg_share_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (a, b) = (dir.join("a b.txt"), dir.join("secret.txt"));
        std::fs::write(&a, "hello").unwrap();
        std::fs::write(&b, "no").unwrap();
        let (srv, url) = share_files_on(&[a], "127.0.0.1:0", "127.0.0.1").unwrap();
        let port = srv.addr.port();
        let tok = url
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap()
            .to_string();
        assert_eq!(tok.len(), 18);
        assert!(get(port, &format!("/{tok}/")).contains("a b.txt"));
        assert!(get(port, &format!("/{tok}/a%20b.txt")).ends_with("hello"));
        assert!(get(port, &format!("/{tok}/secret.txt")).starts_with("HTTP/1.1 404"));
        assert!(get(port, "/a%20b.txt").starts_with("HTTP/1.1 404"));
        srv.stop();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn same_name_gets_index_key() {
        let dir = std::env::temp_dir().join(format!("mg_share2_{}", std::process::id()));
        let (d1, d2) = (dir.join("1"), dir.join("2"));
        std::fs::create_dir_all(&d1).unwrap();
        std::fs::create_dir_all(&d2).unwrap();
        let (a, b) = (d1.join("x.txt"), d2.join("x.txt"));
        std::fs::write(&a, "one").unwrap();
        std::fs::write(&b, "two").unwrap();
        let (srv, url) = share_files_on(&[a, b], "127.0.0.1:0", "127.0.0.1").unwrap();
        let port = srv.addr.port();
        let tok = url.trim_end_matches('/').rsplit('/').next().unwrap().to_string();
        assert!(get(port, &format!("/{tok}/x.txt")).ends_with("one"));
        assert!(get(port, &format!("/{tok}/1-x.txt")).ends_with("two"));
        srv.stop();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn ip_and_qr() {
        assert!(!local_ip().is_empty());
        let m = qr_matrix("http://1.2.3.4:5/x/");
        assert!(m.len() > 10 && m.len() == m[0].len());
    }
}
