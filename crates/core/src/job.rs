//! One download job: subprocess, output parsing, retries, pause and kill. Port of `engine.py:Job`.
use crate::cmd::{build_cmd, Config};
pub use crate::store::FileRec;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

pub const FATAL: [&str; 9] = [
    "private video",
    "unavailable",
    "not available",
    "sign in",
    "copyright",
    "unsupported url",
    "members-only",
    "login required",
    "rate-limit",
];
pub const MAX_ATTEMPTS: u32 = 3;
#[cfg(windows)]
const NO_WINDOW: u32 = 0x0800_0000;

/// State the UI reads. Clone it with `Job::snapshot`.
#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub url: String,
    pub title: String,
    pub pos: String,
    pub pct: f64,
    pub speed: String,
    pub eta: String,
    pub err: String,
    pub files: Vec<FileRec>,
    pub speeds: VecDeque<f64>,
    pub attempts: u32,
    pub done: bool,
    pub ok: bool,
    pub skipped: bool,
    pub paused: bool,
}

fn clean(s: &str) -> String {
    let s = s.trim();
    if matches!(s, "" | "NA" | "Unknown") {
        "--".into()
    } else {
        s.into()
    }
}

/// Parse one output line (T| F| P| or ERROR).
pub fn parse_line(s: &mut Snapshot, line: &str) {
    let line = line.trim();
    let mut p = line.splitn(4, '|');
    let mut next = || p.next().unwrap_or("");
    if line.starts_with("T|") {
        let (_, idx, n, title) = (next(), next(), next(), next());
        s.title = title.into();
        s.pos = if !idx.is_empty() && !n.is_empty() {
            format!("{idx}/{n}")
        } else {
            String::new()
        };
    } else if line.starts_with("F|") {
        let (_, url, path, title) = (next(), next(), next(), next());
        // The channel trails the title after a tab. Older lines have none.
        let (title, channel) = title.rsplit_once('\t').unwrap_or((title, ""));
        if !s.files.iter().any(|f| f.path == path) {
            s.files.push(FileRec {
                url: url.into(),
                path: path.into(),
                title: title.into(),
                channel: channel.into(),
            });
        }
    } else if line.starts_with("P|") {
        let f: Vec<&str> = line
            .split('|')
            .chain(std::iter::repeat(""))
            .take(5)
            .collect();
        if let Ok(v) = f[1].trim().trim_end_matches('%').parse() {
            s.pct = v;
        }
        s.speed = clean(f[2]);
        s.eta = clean(f[3]);
        if let Ok(v) = f[4].trim().parse() {
            if s.speeds.len() == 14 {
                s.speeds.pop_front();
            }
            s.speeds.push_back(v);
        }
    } else if line.contains("ERROR") {
        s.err = line.replace("ERROR:", "").trim().into();
        let low = s.err.to_lowercase();
        if s.url.contains("instagram")
            && (low.contains("login required") || low.contains("rate-limit"))
        {
            s.err = "Instagram needs login. Pick your browser for cookies in options.".into();
        }
    }
}

pub struct Job {
    cmd: Vec<String>,
    shared: Arc<Mutex<Snapshot>>,
    child: Option<Child>,
    readers: Vec<JoinHandle<()>>,
}

fn lock(m: &Mutex<Snapshot>) -> std::sync::MutexGuard<'_, Snapshot> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn pump(r: impl Read + Send + 'static, shared: Arc<Mutex<Snapshot>>) -> JoinHandle<()> {
    std::thread::spawn(move || {
        // Lossy UTF-8, like Python errors="replace".
        for raw in BufReader::new(r).split(b'\n').map_while(Result::ok) {
            parse_line(&mut lock(&shared), &String::from_utf8_lossy(&raw));
        }
    })
}

impl Job {
    pub fn new(exe: &str, url: &str, cfg: &Config, force: bool) -> Job {
        let host = url
            .split("//")
            .nth(1)
            .and_then(|r| r.split('/').next())
            .filter(|h| !h.is_empty())
            .unwrap_or(url);
        let snap = Snapshot {
            url: url.into(),
            title: host.into(),
            speed: "--".into(),
            eta: "--".into(),
            ..Default::default()
        };
        Job {
            cmd: build_cmd(exe, url, cfg, force),
            shared: Arc::new(Mutex::new(snap)),
            child: None,
            readers: vec![],
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        lock(&self.shared).clone()
    }
    pub fn shared(&self) -> Arc<Mutex<Snapshot>> {
        self.shared.clone()
    }

    /// Start one attempt. Error means the process did not start.
    pub fn start(&mut self) -> std::io::Result<()> {
        {
            let mut s = lock(&self.shared);
            s.attempts += 1;
            s.pct = 0.0;
        }
        let mut c = Command::new(&self.cmd[0]);
        c.args(&self.cmd[1..])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut c, NO_WINDOW);
        let mut child = c.spawn()?;
        self.readers.clear();
        if let Some(o) = child.stdout.take() {
            self.readers.push(pump(o, self.shared.clone()));
        }
        if let Some(e) = child.stderr.take() {
            self.readers.push(pump(e, self.shared.clone()));
        }
        self.child = Some(child);
        Ok(())
    }

    /// True once the job is finished for good (success, skip or out of retries).
    pub fn poll(&mut self) -> bool {
        if lock(&self.shared).done {
            return true;
        }
        let status = match self.child.as_mut().map(|c| c.try_wait()) {
            Some(Ok(Some(st))) => st,
            Some(Ok(None)) => return false,
            _ => {
                // not started, or wait failed
                let mut s = lock(&self.shared);
                s.done = true;
                return true;
            }
        };
        for h in self.readers.drain(..) {
            let _ = h.join();
        }
        let failed = !status.success();
        let retry = {
            let s = lock(&self.shared);
            let low = s.err.to_lowercase();
            failed && s.attempts < MAX_ATTEMPTS && !FATAL.iter().any(|w| low.contains(w))
        };
        if retry {
            std::thread::sleep(Duration::from_secs(1));
            if self.start().is_ok() {
                return false;
            }
        }
        let mut s = lock(&self.shared);
        s.ok = !failed;
        s.skipped = s.ok && s.files.is_empty();
        s.done = true;
        true
    }

    fn running(&mut self) -> bool {
        matches!(self.child.as_mut().map(|c| c.try_wait()), Some(Ok(None)))
    }

    pub fn toggle_pause(&mut self) {
        if lock(&self.shared).done || !self.running() {
            return;
        }
        let p = !lock(&self.shared).paused;
        lock(&self.shared).paused = p;
        if let Some(c) = &self.child {
            set_paused(c.id(), p);
        }
    }

    pub fn kill(&mut self) {
        if !self.running() {
            return;
        }
        let paused = lock(&self.shared).paused;
        if let Some(c) = self.child.as_mut() {
            if paused {
                set_paused(c.id(), false);
            }
            let _ = c.kill();
        }
    }
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut core::ffi::c_void;
    fn CloseHandle(h: *mut core::ffi::c_void) -> i32;
}
#[cfg(windows)]
#[link(name = "ntdll")]
extern "system" {
    fn NtSuspendProcess(h: *mut core::ffi::c_void) -> i32;
    fn NtResumeProcess(h: *mut core::ffi::c_void) -> i32;
}

#[cfg(windows)]
fn set_paused(pid: u32, paused: bool) {
    // SAFETY: handle is checked for null and closed once.
    unsafe {
        let h = OpenProcess(0x1F0FFF, 0, pid);
        if !h.is_null() {
            if paused {
                NtSuspendProcess(h);
            } else {
                NtResumeProcess(h);
            }
            CloseHandle(h);
        }
    }
}

/// No-op outside Windows.
#[cfg(not(windows))]
fn set_paused(_pid: u32, _paused: bool) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(url: &str) -> Snapshot {
        Snapshot {
            url: url.into(),
            ..Default::default()
        }
    }

    #[test]
    fn t_line() {
        let mut s = snap("u");
        parse_line(&mut s, "T|2|10|A | B\n");
        assert_eq!((s.title.as_str(), s.pos.as_str()), ("A | B", "2/10"));
        parse_line(&mut s, "T|||Solo");
        assert_eq!((s.title.as_str(), s.pos.as_str()), ("Solo", ""));
    }
    #[test]
    fn f_line_dedupes() {
        let mut s = snap("u");
        parse_line(&mut s, "F|http://p|/a/b.mp3|Title");
        parse_line(&mut s, "F|http://p|/a/b.mp3|Title");
        assert_eq!(s.files.len(), 1);
        assert_eq!(s.files[0].path, "/a/b.mp3");
        assert_eq!(s.files[0].channel, "");
        parse_line(&mut s, "F|http://p|/a/c.mp3|A | B\tChan");
        assert_eq!((s.files[1].title.as_str(), s.files[1].channel.as_str()), ("A | B", "Chan"));
    }
    #[test]
    fn p_line() {
        let mut s = snap("u");
        parse_line(&mut s, "P| 42.5%|1.2MiB/s|00:10|1234567.0");
        assert_eq!(
            (s.pct, s.speed.as_str(), s.eta.as_str()),
            (42.5, "1.2MiB/s", "00:10")
        );
        assert_eq!(s.speeds.len(), 1);
        parse_line(&mut s, "P|50%|NA|Unknown|NA");
        assert_eq!(
            (s.speed.as_str(), s.eta.as_str(), s.speeds.len()),
            ("--", "--", 1)
        );
        for _ in 0..20 {
            parse_line(&mut s, "P|1%|a|b|5");
        }
        assert_eq!(s.speeds.len(), 14);
    }
    #[test]
    fn error_and_instagram() {
        let mut s = snap("https://instagram.com/x");
        parse_line(&mut s, "ERROR: [x] Video unavailable");
        assert_eq!(s.err, "[x] Video unavailable");
        parse_line(&mut s, "ERROR: login required");
        assert!(s.err.starts_with("Instagram needs login"));
    }
}
