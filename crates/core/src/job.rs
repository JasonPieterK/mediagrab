//! One download job: subprocess, output parsing, retries, pause and kill. Port of `engine.py:Job`.
use crate::cmd::{build_cmd, Config};
pub use crate::store::FileRec;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const FATAL: [&str; 12] = [
    "private video",
    "unavailable",
    "not available",
    "sign in",
    "copyright",
    "unsupported url",
    "members-only",
    "login required",
    "rate-limit",
    "ffmpeg",
    "could not copy",
    "requested format",
];
/// Only these failures are worth another try.
const TRANSIENT: [&str; 13] = [
    "timed out",
    "timeout",
    "connection",
    "network is",
    "urlopen error",
    "http error 403",
    "http error 5",
    "bad gateway",
    "service unavailable",
    "temporary failure",
    "incomplete",
    "reset by peer",
    "eof occurred",
];
pub const NO_SOUND: &str = "This video has no sound, so there is no MP3 to save.";
pub const MAX_ATTEMPTS: u32 = 3;
/// The last try asks YouTube as another client. yt-dlp ignores this on other sites.
/// It must need no JavaScript runtime and no PO token. An older yt-dlp skips an unknown name.
const LAST_TRY_ARGS: [&str; 2] = ["--extractor-args", "youtube:player_client=ios_producer"];
const REFUSED: &str = "YouTube refused the download (403). Update yt-dlp, then retry.";
pub(crate) const BOT: &str = "YouTube blocked this. Update yt-dlp, then retry.";

fn is_youtube(url: &str) -> bool {
    let host = url.split("//").nth(1).unwrap_or(url).split(['/', '?']).next().unwrap_or("");
    let host = host.to_lowercase();
    ["youtube.com", "youtu.be"].iter().any(|d| host == *d || host.ends_with(&format!(".{d}")))
}

/// The command for one attempt. A 403 on the try before the last one changes the client.
fn attempt_args(cmd: &[String], last_err: &str, attempt: u32) -> Vec<String> {
    let mut a = cmd[1..].to_vec();
    if attempt >= MAX_ATTEMPTS && last_err.to_lowercase().contains("http error 403") {
        // Options go first: the command ends with "--" and the URL.
        a.splice(0..0, LAST_TRY_ARGS.map(String::from));
    }
    a
}

/// Retry on network, HTTP 403 or 5xx or timeout errors, never on a fatal one.
pub fn should_retry(err: &str, attempts: u32) -> bool {
    let low = err.to_lowercase();
    attempts < MAX_ATTEMPTS
        && TRANSIENT.iter().any(|w| low.contains(w))
        && (low.contains("http error 5") || !FATAL.iter().any(|w| low.contains(w)))
}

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
    // ffprobe finds no audio track: the clip is silent, so there is nothing to extract.
    if line.contains("unable to obtain file audio codec") {
        s.err = NO_SOUND.into();
        return;
    }
    let mut p = line.splitn(4, '|');
    let mut next = || p.next().unwrap_or("");
    if line.starts_with("T|") {
        let (_, idx, n, title) = (next(), next(), next(), next());
        if s.pos != format!("{idx}/{n}") {
            s.pct = 0.0;
        }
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
        // Never step back: video then audio each count from 0.
        if let Ok(v) = f[1].trim().trim_end_matches('%').parse::<f64>() {
            s.pct = v.max(s.pct);
        }
        s.speed = clean(f[2]);
        s.eta = clean(f[3]);
        if let Ok(v) = f[4].trim().parse() {
            if s.speeds.len() == 14 {
                s.speeds.pop_front();
            }
            s.speeds.push_back(v);
        }
    } else if line.starts_with("ERROR:") {
        s.err = line.replace("ERROR:", "").trim().into();
        let low = s.err.to_lowercase();
        if low.contains("not a bot") {
            s.err = BOT.into();
        }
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
    /// When set, the next attempt starts at this time. Polling never sleeps.
    retry_at: Option<Instant>,
    /// The child exited but its pipes are still open since this time.
    exit_at: Option<Instant>,
    killed: bool,
    /// This attempt asks as the other client, because the one before got a 403.
    switched: bool,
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
            retry_at: None,
            exit_at: None,
            killed: false,
            switched: false,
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
        if self.killed {
            return Err(std::io::Error::other("cancelled"));
        }
        let args = {
            let mut s = lock(&self.shared);
            s.attempts += 1;
            s.pct = 0.0;
            let args = attempt_args(&self.cmd, &s.err, s.attempts);
            s.err.clear();
            args
        };
        self.switched = args.len() >= self.cmd.len();
        let mut c = Command::new(&self.cmd[0]);
        c.args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .env("PYTHONUTF8", "1")
            .env("PYTHONIOENCODING", "utf-8");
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
        if let Some(t) = self.retry_at {
            if Instant::now() < t {
                return false;
            }
            self.retry_at = None;
            if self.killed {
                return self.finish(true);
            }
            if self.start().is_ok() {
                return false;
            }
            return self.finish(true);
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
        // Never block the caller: wait for the pipes to drain over later polls, 3 s at most.
        if !self.readers.iter().all(|h| h.is_finished())
            && self.exit_at.get_or_insert_with(Instant::now).elapsed() < Duration::from_secs(3)
        {
            return false;
        }
        self.exit_at = None;
        for h in self.readers.drain(..) {
            if h.is_finished() {
                let _ = h.join();
            }
        }
        let failed = !status.success();
        let retry = {
            let s = lock(&self.shared);
            failed && !self.killed && should_retry(&s.err, s.attempts)
        };
        if retry {
            self.retry_at = Some(Instant::now() + Duration::from_secs(1));
            return false;
        }
        self.finish(failed)
    }

    fn finish(&mut self, failed: bool) -> bool {
        let mut s = lock(&self.shared);
        s.ok = !failed;
        if s.ok {
            s.err.clear();
        } else if !self.killed
            && is_youtube(&s.url)
            && (self.switched || s.err.to_lowercase().contains("http error 403"))
        {
            s.err = REFUSED.into();
        }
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
        self.killed = true;
        if !self.running() {
            return;
        }
        let paused = lock(&self.shared).paused;
        if let Some(c) = self.child.as_mut() {
            if paused {
                set_paused(c.id(), false);
            }
            kill_tree(c);
        }
    }
}

/// yt-dlp starts ffmpeg and other children; kill them all.
#[cfg(windows)]
pub(crate) fn kill_tree(c: &mut Child) {
    let mut t = Command::new("taskkill");
    t.args(["/T", "/F", "/PID", &c.id().to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    std::os::windows::process::CommandExt::creation_flags(&mut t, NO_WINDOW);
    let _ = t.status();
    let _ = c.kill();
}

#[cfg(not(windows))]
pub(crate) fn kill_tree(c: &mut Child) {
    let _ = c.kill();
}

/// `pid` and all its descendants.
#[cfg(windows)]
fn tree(pid: u32) -> Vec<u32> {
    #[repr(C)]
    struct Entry {
        size: u32,
        usage: u32,
        pid: u32,
        heap: usize,
        module: u32,
        threads: u32,
        parent: u32,
        pri: i32,
        flags: u32,
        exe: [u16; 260],
    }
    let mut all = Vec::new();
    // SAFETY: Entry matches PROCESSENTRY32W and size is set. The snapshot handle is closed once.
    unsafe {
        let h = CreateToolhelp32Snapshot(2, 0);
        if h as isize != -1 {
            let mut e: Entry = std::mem::zeroed();
            e.size = std::mem::size_of::<Entry>() as u32;
            let mut ok = Process32FirstW(h, &mut e as *mut _ as *mut _) != 0;
            while ok {
                all.push((e.pid, e.parent));
                ok = Process32NextW(h, &mut e as *mut _ as *mut _) != 0;
            }
            CloseHandle(h);
        }
    }
    let mut out = vec![pid];
    let mut i = 0;
    while i < out.len() {
        let p = out[i];
        let kids: Vec<u32> = all
            .iter()
            .filter(|(c, par)| *par == p && !out.contains(c))
            .map(|x| x.0)
            .collect();
        out.extend(kids);
        i += 1;
    }
    out
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> *mut core::ffi::c_void;
    fn Process32FirstW(h: *mut core::ffi::c_void, e: *mut core::ffi::c_void) -> i32;
    fn Process32NextW(h: *mut core::ffi::c_void, e: *mut core::ffi::c_void) -> i32;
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
    for pid in tree(pid) {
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
    fn retry_rules() {
        assert!(should_retry("HTTP Error 503: Service Unavailable", 1));
        assert!(should_retry("<urlopen error timed out>", 2));
        assert!(!should_retry("timed out", 3));
        assert!(!should_retry("", 1));
        assert!(!should_retry("Requested format is not available", 1));
        assert!(!should_retry("ffmpeg exited with code 1, connection", 1));
        assert!(!should_retry("Video unavailable. connection", 1));
    }
    #[test]
    fn retries_403_then_changes_client() {
        let err = "unable to download video data: HTTP Error 403: Forbidden";
        assert!(should_retry(err, 1) && should_retry(err, 2) && !should_retry(err, 3));
        let cmd: Vec<String> = ["yt", "-x", "--", "url"].map(String::from).into();
        assert_eq!(attempt_args(&cmd, err, 2), cmd[1..]);
        let last = attempt_args(&cmd, err, 3);
        assert_eq!(last[..2], LAST_TRY_ARGS);
        assert_eq!(last[2..], cmd[1..]);
        assert_eq!(attempt_args(&cmd, "timed out", 3), cmd[1..]);
    }
    #[test]
    fn final_403_says_what_to_do() {
        assert!(is_youtube("https://www.youtube.com/watch?v=1") && is_youtube("https://youtu.be/1"));
        assert!(!is_youtube("https://notyoutube.com/1") && !is_youtube("https://vimeo.com/youtube.com"));
    }
    #[test]
    fn failed_other_client_still_says_403() {
        let cfg = Config {
            opts: Default::default(),
            mode: crate::cmd::Mode::Mp3,
            out_dir: "D".into(),
            quality: String::new(),
            archive: "A.txt".into(),
            items: Default::default(),
        };
        let mut j = Job::new("no-such-exe", "https://youtu.be/1", &cfg, false);
        {
            let mut s = lock(&j.shared);
            s.attempts = MAX_ATTEMPTS - 1;
            s.err = "HTTP Error 403: Forbidden".into();
        }
        assert!(j.start().is_err() && j.switched);
        lock(&j.shared).err = "Requested format is not available.".into();
        j.finish(true);
        assert_eq!(j.snapshot().err, REFUSED);
    }
    #[test]
    fn error_prefix_and_progress_floor() {
        let mut s = snap("u");
        parse_line(&mut s, "[download] no ERROR here");
        assert_eq!(s.err, "");
        parse_line(&mut s, "P|80%|a|b|1");
        parse_line(&mut s, "P|10%|a|b|1");
        assert_eq!(s.pct, 80.0);
        parse_line(&mut s, "T|2|5|Next");
        parse_line(&mut s, "P|10%|a|b|1");
        assert_eq!(s.pct, 10.0);
    }
    #[test]
    fn error_and_instagram() {
        let mut s = snap("https://instagram.com/x");
        parse_line(&mut s, "ERROR: [x] Video unavailable");
        assert_eq!(s.err, "[x] Video unavailable");
        parse_line(&mut s, "ERROR: login required");
        assert!(s.err.starts_with("Instagram needs login"));
    }
    #[test]
    fn bot_check_gets_short_message() {
        let mut s = snap("https://youtu.be/1");
        parse_line(&mut s, "ERROR: [youtube] 1: Sign in to confirm you\u{2019}re not a bot. Use --cookies");
        assert_eq!(s.err, BOT);
    }
    #[test]
    fn no_audio_gets_clear_message() {
        let mut s = snap("https://instagram.com/x");
        parse_line(&mut s, "WARNING: unable to obtain file audio codec with ffprobe");
        assert_eq!(s.err, NO_SOUND);
    }
}
