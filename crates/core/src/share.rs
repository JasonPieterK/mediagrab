//! Local network file share with a random token, and QR code output.
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const MAX_CONNS: usize = 8;
/// The whole request head must arrive within this time.
const HEAD_DEADLINE: Duration = Duration::from_secs(10);
const HEAD_MAX: usize = 8192;
/// The share closes itself after this long with no request and no open transfer.
const IDLE_LIMIT: Duration = Duration::from_secs(30 * 60);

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

/// Own address on the local network. None when no route is known.
pub fn lan_ip() -> Option<String> {
    UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| s.connect("10.255.255.255:1").map(|_| s)) // No packet is sent.
        .and_then(|s| s.local_addr())
        .ok()
        .map(|a| a.ip())
        .filter(|ip| !ip.is_unspecified() && !ip.is_loopback())
        .map(|ip| ip.to_string())
}

/// Own address on the local network. Falls back to 127.0.0.1.
pub fn local_ip() -> String {
    lan_ip().unwrap_or_else(|| "127.0.0.1".into())
}

/// 9 random bytes from the OS as 18 hex chars. No weaker fallback: the share does not start without it.
fn token() -> std::io::Result<String> {
    let mut b = [0u8; 9];
    getrandom::fill(&mut b).map_err(|e| std::io::Error::other(format!("no secure random: {e}")))?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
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
    let token = token()?;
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
    listener.set_nonblocking(true)?; // Poll, so stop and the idle limit are seen without a wake-up connection.
    let addr = listener.local_addr()?;
    let stop = Arc::new(AtomicBool::new(false));
    let (flag, index) = (stop.clone(), format!("/{token}/"));
    std::thread::spawn(move || {
        let files = Arc::new(files);
        let live = Arc::new(AtomicUsize::new(0));
        let mut last = Instant::now();
        while !flag.load(Ordering::SeqCst) {
            if idle_over(live.load(Ordering::SeqCst), last.elapsed(), IDLE_LIMIT) {
                flag.store(true, Ordering::SeqCst);
                break;
            }
            let Ok((c, _)) = listener.accept() else {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            };
            last = Instant::now();
            if c.set_nonblocking(false).is_err() || live.fetch_add(1, Ordering::SeqCst) >= MAX_CONNS {
                live.fetch_sub(1, Ordering::SeqCst);
                continue;
            }
            let (files, index, live, flag) = (files.clone(), index.clone(), live.clone(), flag.clone());
            std::thread::spawn(move || {
                let _ = handle(c, &files, &index, &flag);
                live.fetch_sub(1, Ordering::SeqCst);
            });
        }
    });
    let url = format!("http://{host}:{}/{token}/", addr.port());
    Ok((ShareServer { stop, addr }, url))
}

/// True when nothing is open and nothing came in for `limit`.
fn idle_over(live: usize, quiet: Duration, limit: Duration) -> bool {
    live == 0 && quiet >= limit
}

/// The first `max` existing files that lie inside `root` (after resolving `..` and links).
pub fn files_under(paths: impl Iterator<Item = PathBuf>, root: &std::path::Path, max: usize) -> Vec<PathBuf> {
    let Ok(root) = root.canonicalize() else { return vec![] };
    paths
        .filter_map(|p| p.canonicalize().ok())
        .filter(|p| p.is_file() && p.starts_with(&root))
        .take(max)
        .collect()
}

/// Share files on the local network. Returns (server, index url).
pub fn share_files(paths: &[PathBuf]) -> std::io::Result<(ShareServer, String)> {
    // Bind the LAN address only, not every interface. Without one, loopback.
    let ip = local_ip();
    share_files_on(paths, &format!("{ip}:0"), &ip)
}

/// Request head (request line and headers), read within `HEAD_DEADLINE` in total.
fn read_head(c: &mut TcpStream) -> std::io::Result<String> {
    let end = Instant::now() + HEAD_DEADLINE;
    let mut buf = Vec::new();
    let mut b = [0u8; 512];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() || buf.len() > HEAD_MAX {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        c.set_read_timeout(Some(left))?;
        match c.read(&mut b)? {
            0 => return Err(std::io::ErrorKind::UnexpectedEof.into()),
            n => buf.extend_from_slice(&b[..n]),
        }
    }
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

/// Inclusive byte range from a `Range` header value for a file of `len` bytes.
/// Ok(None) = no range, or one we ignore (several ranges, other units). Err = cannot be satisfied.
fn parse_range(v: &str, len: u64) -> Result<Option<(u64, u64)>, ()> {
    let Some(r) = v.trim().strip_prefix("bytes=").filter(|r| !r.contains(',')) else {
        return Ok(None);
    };
    let Some((a, b)) = r.trim().split_once('-') else { return Ok(None) };
    let (a, b) = (a.trim(), b.trim());
    let (s, e) = match (a.parse::<u64>(), b.parse::<u64>()) {
        (Ok(s), Ok(e)) => (s, e.min(len.saturating_sub(1))),
        (Ok(s), Err(_)) if b.is_empty() => (s, len.saturating_sub(1)),
        (Err(_), Ok(n)) if a.is_empty() && n > 0 => (len.saturating_sub(n), len.saturating_sub(1)),
        _ => return Ok(None),
    };
    if len == 0 || s >= len || s > e {
        return Err(());
    }
    Ok(Some((s, e)))
}

fn handle(mut c: TcpStream, files: &HashMap<String, PathBuf>, index: &str, stop: &AtomicBool) -> std::io::Result<()> {
    // A silent or endless client must not hold a thread.
    c.set_write_timeout(Some(Duration::from_secs(30)))?;
    let head = read_head(&mut c)?;
    let mut lines = head.lines();
    let mut it = lines.next().unwrap_or("").split_whitespace();
    let (head_only, path) = match (it.next(), it.next()) {
        (Some("GET"), Some(p)) => (false, p),
        (Some("HEAD"), Some(p)) => (true, p),
        _ => return c.write_all(b"HTTP/1.1 405 Method Not Allowed\r\nAllow: GET, HEAD\r\nContent-Length: 0\r\n\r\n"),
    };
    let range = lines
        .find_map(|l| l.split_once(':').filter(|(k, _)| k.eq_ignore_ascii_case("range")))
        .map(|(_, v)| v.to_string());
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
        write!(c, "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\r\n", body.len())?;
        if !head_only {
            c.write_all(body.as_bytes())?;
        }
        Ok(())
    } else if let Some(mut f) = files.get(path).and_then(|p| std::fs::File::open(p).ok()) {
        let len = f.metadata()?.len();
        let (start, end, status) = match parse_range(range.as_deref().unwrap_or(""), len) {
            Ok(Some((s, e))) => (s, e, format!("206 Partial Content\r\nContent-Range: bytes {s}-{e}/{len}")),
            Ok(None) => (0, len.saturating_sub(1), "200 OK".into()),
            Err(()) => return c.write_all(format!("HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{len}\r\nContent-Length: 0\r\n\r\n").as_bytes()),
        };
        let n = if len == 0 { 0 } else { end - start + 1 };
        write!(c, "HTTP/1.1 {status}\r\nContent-Type: application/octet-stream\r\nAccept-Ranges: bytes\r\nContent-Length: {n}\r\n\r\n")?;
        if head_only || n == 0 {
            return Ok(());
        }
        std::io::Seek::seek(&mut f, std::io::SeekFrom::Start(start))?;
        let mut left = n;
        let mut buf = vec![0u8; 1 << 16];
        while left > 0 && !stop.load(Ordering::SeqCst) {
            let cap = left.min(buf.len() as u64) as usize;
            let k = f.read(&mut buf[..cap])?;
            if k == 0 {
                break;
            }
            c.write_all(&buf[..k])?;
            left -= k as u64;
        }
        Ok(())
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

    fn raw(port: u16, req: &str) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.write_all(req.as_bytes()).unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        out
    }

    #[test]
    fn head_and_range() {
        let dir = std::env::temp_dir().join(format!("mg_share3_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let a = dir.join("f.txt");
        std::fs::write(&a, "0123456789").unwrap();
        let (srv, url) = share_files_on(&[a], "127.0.0.1:0", "127.0.0.1").unwrap();
        let port = srv.addr.port();
        let tok = url.trim_end_matches('/').rsplit('/').next().unwrap().to_string();
        let h = raw(port, &format!("HEAD /{tok}/f.txt HTTP/1.1\r\n\r\n"));
        assert!(h.starts_with("HTTP/1.1 200") && h.contains("Content-Length: 10") && !h.ends_with("9"));
        let r = raw(port, &format!("GET /{tok}/f.txt HTTP/1.1\r\nrange: bytes=2-4\r\n\r\n"));
        assert!(r.starts_with("HTTP/1.1 206") && r.contains("bytes 2-4/10") && r.ends_with("234"));
        let r = raw(port, &format!("GET /{tok}/f.txt HTTP/1.1\r\nRange: bytes=99-\r\n\r\n"));
        assert!(r.starts_with("HTTP/1.1 416"));
        assert!(raw(port, &format!("POST /{tok}/ HTTP/1.1\r\n\r\n")).starts_with("HTTP/1.1 405"));
        srv.stop();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn range_parsing() {
        assert_eq!(parse_range("bytes=0-3", 10), Ok(Some((0, 3))));
        assert_eq!(parse_range("bytes=5-", 10), Ok(Some((5, 9))));
        assert_eq!(parse_range("bytes=-3", 10), Ok(Some((7, 9))));
        assert_eq!(parse_range("bytes=2-99", 10), Ok(Some((2, 9))));
        assert_eq!(parse_range("bytes=10-", 10), Err(()));
        assert_eq!(parse_range("bytes=5-2", 10), Err(()));
        assert_eq!(parse_range("bytes=0-1,4-5", 10), Ok(None));
        assert_eq!(parse_range("items=0-1", 10), Ok(None));
        assert_eq!(parse_range("", 10), Ok(None));
    }

    #[test]
    fn only_files_under_root() {
        let dir = std::env::temp_dir().join(format!("mg_share4_{}", std::process::id()));
        let (root, other) = (dir.join("dl"), dir.join("other"));
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        let (a, b) = (root.join("sub").join("a.txt"), other.join("b.txt"));
        std::fs::write(&a, "a").unwrap();
        std::fs::write(&b, "b").unwrap();
        let sneaky = root.join("..").join("other").join("b.txt");
        let got = files_under([a.clone(), b, sneaky, root.join("none.txt"), root.clone()].into_iter(), &root, 20);
        assert_eq!(got, vec![a.canonicalize().unwrap()]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn idle_rule() {
        let (m, l) = (Duration::from_secs(60), Duration::from_secs(30));
        assert!(idle_over(0, m, l));
        assert!(!idle_over(1, m, l));
        assert!(!idle_over(0, l / 2, l));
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
