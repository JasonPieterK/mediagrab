//! yt-dlp helpers: find the executable, search, metadata, playlists, channel latest, update.
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
pub struct SearchRow {
    pub id: String,
    pub url: String,
    pub dur: String,
    pub channel: String,
    pub views: Option<u64>,
    pub title: String,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Meta {
    pub id: String,
    pub title: String,
    pub channel: String,
    pub seconds: f64,
    pub dur: String,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub url: String,
    pub title: String,
}

const NAME: &str = if cfg!(windows) {
    "yt-dlp.exe"
} else {
    "yt-dlp"
};

/// Bundled next to the app first, then PATH, then WinGet.
pub fn find_exe() -> Option<PathBuf> {
    let bundled = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join(NAME)));
    let on_path = std::env::var_os("PATH")
        .into_iter()
        .flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
        .map(|d| d.join(NAME));
    let winget = std::env::var_os("LOCALAPPDATA")
        .map(|l| PathBuf::from(l).join("Microsoft/WinGet/Packages"))
        .and_then(|d| std::fs::read_dir(d).ok())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("yt-dlp.yt-dlp"))
        .map(|e| e.path().join(NAME));
    bundled
        .into_iter()
        .chain(on_path)
        .chain(winget)
        .find(|p| p.is_file())
}

/// What a helper run printed. `out` keeps the partial text after a timeout or cancel.
#[derive(Default)]
pub struct Out {
    pub out: String,
    pub err: String,
    pub timed_out: bool,
}

fn drain(r: Option<impl Read + Send + 'static>) -> (Arc<Mutex<Vec<u8>>>, Option<std::thread::JoinHandle<()>>) {
    let buf = Arc::new(Mutex::new(Vec::new()));
    let h = r.map(|mut r| {
        let b = buf.clone();
        std::thread::spawn(move || {
            let mut chunk = [0u8; 8192];
            while let Ok(n) = r.read(&mut chunk) {
                if n == 0 {
                    break;
                }
                b.lock().unwrap_or_else(|e| e.into_inner()).extend_from_slice(&chunk[..n]);
            }
        })
    });
    (buf, h)
}

fn text(b: &Mutex<Vec<u8>>) -> String {
    String::from_utf8_lossy(&b.lock().unwrap_or_else(|e| e.into_inner())).into_owned()
}

/// Run a program. The whole process tree dies on timeout or when `cancel` is set.
pub fn run_full(prog: &str, args: &[&str], secs: u64, cancel: Option<&AtomicBool>) -> Out {
    let mut c = Command::new(prog);
    c.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8");
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
    let Ok(mut child) = c.spawn() else {
        return Out::default();
    };
    let ((o, oh), (e, eh)) = (drain(child.stdout.take()), drain(child.stderr.take()));
    let end = Instant::now() + Duration::from_secs(secs);
    let mut timed_out = false;
    loop {
        if matches!(child.try_wait(), Ok(Some(_)) | Err(_)) {
            break;
        }
        if cancel.is_some_and(|c| c.load(SeqCst)) || Instant::now() >= end {
            timed_out = !cancel.is_some_and(|c| c.load(SeqCst));
            crate::job::kill_tree(&mut child);
            let _ = child.wait();
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    // The tree is gone, so the pipes are closed and the readers end.
    for h in [oh, eh].into_iter().flatten() {
        let _ = h.join();
    }
    Out { out: text(&o), err: text(&e), timed_out }
}

fn run_prog(prog: &str, args: &[&str], secs: u64) -> String {
    run_full(prog, args, secs, None).out
}

/// Args every yt-dlp helper call shares.
fn base() -> Vec<&'static str> {
    vec!["--no-warnings", "--encoding", "utf-8"]
}

pub(crate) fn run(exe: &str, args: &[&str], secs: u64) -> String {
    run_ex(exe, args, secs, None).out
}

pub(crate) fn run_ex(exe: &str, args: &[&str], secs: u64, cancel: Option<&AtomicBool>) -> Out {
    let mut a = base();
    a.extend(args);
    run_full(exe, &a, secs, cancel)
}

/// `--cookies-from-browser X` when set.
pub fn cookie_args(cookies: &str) -> Vec<String> {
    if cookies.is_empty() {
        vec![]
    } else {
        vec!["--cookies-from-browser".into(), cookies.into()]
    }
}

fn watch(id: &str) -> String {
    format!("https://www.youtube.com/watch?v={id}")
}

/// Lines of id, duration, channel, uploader, views, title. yt-dlp prints "NA" for missing fields.
pub fn parse_search(out: &str) -> Vec<SearchRow> {
    let na = |s: &str| if s == "NA" { String::new() } else { s.to_string() };
    out.lines()
        .filter_map(|l| {
            let p: Vec<&str> = l.splitn(6, '\t').collect();
            (p.len() == 6).then(|| SearchRow {
                id: p[0].into(),
                url: watch(p[0]),
                dur: na(p[1]),
                channel: if p[2] == "NA" { na(p[3]) } else { p[2].into() },
                views: p[4].parse().ok(),
                title: p[5].into(),
            })
        })
        .collect()
}

/// 1234567 -> "1.2M views".
pub fn views_text(n: u64) -> String {
    let short = if n < 1000 {
        n.to_string()
    } else {
        // Pick the unit after rounding, so 999_999 is "1M", not "1000K".
        let (mut v, mut i) = (n as f64 / 1e3, 0);
        while i < 2 && (v * 10.0).round() / 10.0 >= 1000.0 {
            v /= 1e3;
            i += 1;
        }
        format!("{v:.1}{}", ["K", "M", "B"][i])
    };
    format!("{} views", short.replace(".0", ""))
}

pub fn parse_meta(out: &str) -> Option<Meta> {
    let p: Vec<&str> = out.trim().split('\t').collect();
    (p.len() == 5).then(|| Meta {
        id: p[0].into(),
        title: p[1].into(),
        channel: p[2].into(),
        seconds: p[3].parse().unwrap_or(0.0),
        dur: p[4].into(),
    })
}

/// Lines of `id`, link, title. A line with only id and title (old format), or a link that is not
/// http(s) or "NA", falls back to the YouTube watch link.
pub fn parse_items(out: &str) -> Vec<Item> {
    out.lines()
        .filter_map(|l| {
            let p: Vec<&str> = l.splitn(3, '\t').collect();
            let (id, link, title) = match p[..] {
                [i, u, t] => (i, u, t),
                [i, t] => (i, "", t),
                _ => return None,
            };
            Some(Item {
                url: if is_web_url(link) { link.trim().into() } else { watch(id) },
                title: title.into(),
            })
        })
        .collect()
}

pub const PAGE: u32 = 8;

/// yt-dlp args for one 1-based page of search results.
pub fn search_args(query: &str, page: u32) -> Vec<String> {
    let page = page.max(1);
    vec![
        "--flat-playlist".into(),
        "--playlist-items".into(),
        format!("{}-{}", (page - 1) * PAGE + 1, page * PAGE),
        "--print".into(),
        "%(id)s\t%(duration_string)s\t%(channel)s\t%(uploader)s\t%(view_count)s\t%(title)s".into(),
        "--".into(),
        format!("ytsearch{}:{query}", page * PAGE),
    ]
}

pub fn search(exe: &str, query: &str, page: u32) -> Vec<SearchRow> {
    let a = search_args(query, page);
    parse_search(&run(exe, &a.iter().map(String::as_str).collect::<Vec<_>>(), 60))
}

/// Args for the row title lookup. A playlist link reads its first entry only.
pub fn meta_args(url: &str, cookies: &str) -> Vec<String> {
    let mut a: Vec<String> = ["--no-playlist", "--skip-download"].map(String::from).into();
    if crate::cmd::is_playlist(url) {
        a.extend(["--flat-playlist", "--playlist-items", "1"].map(String::from));
    }
    a.extend(cookie_args(cookies));
    a.extend(
        ["--print", "%(id)s\t%(title)s\t%(channel)s\t%(duration)s\t%(duration_string)s", "--", url]
            .map(String::from),
    );
    a
}

pub fn meta(exe: &str, url: &str, cookies: &str) -> Option<Meta> {
    let a = meta_args(url, cookies);
    parse_meta(&run(exe, &a.iter().map(String::as_str).collect::<Vec<_>>(), 45))
}

pub fn playlist_titles(exe: &str, url: &str, cookies: &str) -> Vec<String> {
    let mut a: Vec<String> = ["--flat-playlist", "--yes-playlist"].map(String::from).into();
    a.extend(cookie_args(cookies));
    a.extend(["--print", "%(playlist_index)s\t%(title)s", "--", url].map(String::from));
    run(exe, &a.iter().map(String::as_str).collect::<Vec<_>>(), 90)
        .lines()
        .filter_map(|l| l.split_once('\t').map(|(_, t)| t.to_string()))
        .collect()
}

/// True for http and https links only.
pub fn is_web_url(url: &str) -> bool {
    let low = url.trim().to_ascii_lowercase();
    low.starts_with("https://") || low.starts_with("http://")
}

pub fn channel_latest(exe: &str, url: &str, count: u32, cookies: &str) -> Vec<Item> {
    // Channels come back from data.json, which anyone can edit.
    if !is_web_url(url) {
        return vec![];
    }
    let mut a: Vec<String> = ["--flat-playlist", "--playlist-end", &count.to_string()].map(String::from).into();
    a.extend(cookie_args(cookies));
    a.extend(["--print", "%(id)s\t%(title)s", "--", url].map(String::from));
    parse_items(&run(exe, &a.iter().map(String::as_str).collect::<Vec<_>>(), 90))
}

/// A YouTube video id: 6 to 16 letters, digits, `_` or `-`.
pub fn valid_thumb_id(id: &str) -> bool {
    (6..=16).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

const THUMB_MAX: u64 = 2 * 1024 * 1024;

/// Empty on error, on an id that is not a video id, or on a body over 2 MB.
pub fn thumbnail_bytes(video_id: &str) -> Vec<u8> {
    if !valid_thumb_id(video_id) {
        return vec![];
    }
    let url = format!("https://i.ytimg.com/vi/{video_id}/mqdefault.jpg");
    let get = || -> Result<Vec<u8>, ureq::Error> {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(8)))
            .build()
            .into();
        agent
            .get(&url)
            .header("User-Agent", "yt-grab")
            .call()?
            .body_mut()
            .with_config()
            .limit(THUMB_MAX)
            .read_to_vec()
    };
    get().unwrap_or_default()
}

/// The updater's last line, or None when it failed. yt-dlp prints its errors on stderr.
fn updated_line(o: &Out) -> Option<String> {
    if o.timed_out || o.err.contains("ERROR:") {
        return None;
    }
    o.out.trim().lines().last().map(String::from)
}

/// Try the yt-dlp updater, then winget. Returns a one-line result.
pub fn update_ytdlp(exe: &str) -> String {
    let o = run_ex(exe, &["--update-to", "nightly"], 120, None);
    if let Some(line) = updated_line(&o) {
        return line;
    }
    let w = run_prog(
        "winget",
        &[
            "upgrade",
            "--id",
            "yt-dlp.yt-dlp",
            "-e",
            "--accept-source-agreements",
            "--accept-package-agreements",
        ],
        300,
    );
    w.lines()
        .map(str::trim)
        .rfind(|l| !l.is_empty() && !l.chars().all(|c| "-\\|/ ".contains(c)))
        .map(String::from)
        .unwrap_or_else(|| "Update failed. Try: winget upgrade yt-dlp.yt-dlp".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn update_result() {
        let mut o = Out {
            out: "Current version: a\nUpdated yt-dlp to nightly@b\n".into(),
            ..Default::default()
        };
        assert_eq!(updated_line(&o).as_deref(), Some("Updated yt-dlp to nightly@b"));
        o.err = "ERROR: Unable to write to yt-dlp.exe".into();
        assert_eq!(updated_line(&o), None);
        assert_eq!(updated_line(&Out::default()), None);
    }
    #[test]
    fn search_real_output() {
        let real = "mGzoZP-5LEM\t3:56\tPhil Wickham\tPhil Wickham\t1200000\tPhil Wickham - Angels (Glory To God) - Live [Official Video]\n-S9HLhsjch0\t3:44\tPhil Wickham\tPhil Wickham\tNA\tPhil Wickham - Angels (Glory To God) [Official Lyric Video]\n";
        let rows = parse_search(real);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].url, "https://www.youtube.com/watch?v=-S9HLhsjch0");
        assert_eq!(rows[0].channel, "Phil Wickham");
        assert_eq!(rows[0].views, Some(1_200_000));
        assert_eq!(rows[1].views, None);
    }
    #[test]
    fn search_args_page() {
        let a = search_args("lofi", 2);
        assert_eq!(a[2], "9-16");
        assert_eq!(a[6], "ytsearch16:lofi");
        assert_eq!(search_args("x", 1)[2], "1-8");
    }

    #[test]
    fn parse_search_na_and_views() {
        let r = parse_search("id1\tNA\tNA\tUploader\tNA\tA\ttitle\n");
        assert_eq!(r[0].id, "id1");
        assert_eq!(r[0].dur, "");
        assert_eq!(r[0].channel, "Uploader");
        assert_eq!(r[0].title, "A\ttitle");
        assert_eq!(views_text(1_234_567), "1.2M views");
        assert_eq!(views_text(2_000), "2K views");
        assert_eq!(views_text(12), "12 views");
        assert_eq!(views_text(999_999), "1M views");
        assert_eq!(views_text(999_949), "999.9K views");
        assert_eq!(views_text(999_999_999), "1B views");
        assert!(is_web_url("HTTPS://x") && !is_web_url("-x") && !is_web_url("file:///c"));
    }
    #[test]
    fn meta_args_rules() {
        let has = |a: &[String], x: &str| a.iter().any(|v| v == x);
        let a = meta_args("https://x/playlist?list=PL1", "firefox");
        assert!(has(&a, "--flat-playlist") && has(&a, "--cookies-from-browser") && has(&a, "firefox"));
        let b = meta_args("https://x/watch?v=1", "");
        assert!(!has(&b, "--flat-playlist") && !has(&b, "--cookies-from-browser"));
    }
    #[test]
    fn parsers() {
        let r = parse_search("abc\t3:00\tCh\tUp\t5\tSong\nbad line\n");
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].url, "https://www.youtube.com/watch?v=abc");
        assert_eq!(parse_meta("i\tT\tC\t90.0\t1:30\n").unwrap().seconds, 90.0);
        assert!(parse_meta("x\ty").is_none());
        assert_eq!(parse_items("i1\tA\ni2\tB").len(), 2);
    }
}
