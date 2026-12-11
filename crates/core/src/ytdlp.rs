//! yt-dlp helpers: find the executable, search, metadata, playlists, channel latest, update.
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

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

/// Run a program and return stdout. Empty string on error or timeout.
fn run_prog(prog: &str, args: &[&str], secs: u64) -> String {
    let mut c = Command::new(prog);
    c.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
    let Ok(mut child) = c.spawn() else {
        return String::new();
    };
    let Some(mut out) = child.stdout.take() else {
        return String::new();
    };
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = out.read_to_end(&mut buf);
        let _ = tx.send(buf);
    });
    match rx.recv_timeout(Duration::from_secs(secs)) {
        Ok(buf) => {
            let _ = child.wait();
            String::from_utf8_lossy(&buf).into_owned()
        }
        Err(_) => {
            let _ = child.kill();
            let _ = child.wait();
            String::new()
        }
    }
}

pub(crate) fn run(exe: &str, args: &[&str], secs: u64) -> String {
    let mut a = vec!["--no-warnings"];
    a.extend(args);
    run_prog(exe, &a, secs)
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

pub fn parse_items(out: &str) -> Vec<Item> {
    out.lines()
        .filter_map(|l| {
            l.split_once('\t').map(|(i, t)| Item {
                url: watch(i),
                title: t.into(),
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

pub fn meta(exe: &str, url: &str) -> Option<Meta> {
    parse_meta(&run(
        exe,
        &[
            "--no-playlist",
            "--skip-download",
            "--print",
            "%(id)s\t%(title)s\t%(channel)s\t%(duration)s\t%(duration_string)s",
            "--",
            url,
        ],
        45,
    ))
}

pub fn playlist_titles(exe: &str, url: &str) -> Vec<String> {
    run(
        exe,
        &[
            "--flat-playlist",
            "--yes-playlist",
            "--print",
            "%(playlist_index)s\t%(title)s",
            "--",
            url,
        ],
        90,
    )
    .lines()
    .filter_map(|l| l.split_once('\t').map(|(_, t)| t.to_string()))
    .collect()
}

/// True for http and https links only.
pub fn is_web_url(url: &str) -> bool {
    let low = url.trim().to_ascii_lowercase();
    low.starts_with("https://") || low.starts_with("http://")
}

pub fn channel_latest(exe: &str, url: &str, count: u32) -> Vec<Item> {
    // Channels come back from data.json, which anyone can edit.
    if !is_web_url(url) {
        return vec![];
    }
    let n = count.to_string();
    parse_items(&run(
        exe,
        &[
            "--flat-playlist",
            "--playlist-end",
            &n,
            "--print",
            "%(id)s\t%(title)s",
            "--",
            url,
        ],
        90,
    ))
}

/// Empty on error.
pub fn thumbnail_bytes(video_id: &str) -> Vec<u8> {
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
            .read_to_vec()
    };
    get().unwrap_or_default()
}

/// Try the yt-dlp updater, then winget. Returns a one-line result.
pub fn update_ytdlp(exe: &str) -> String {
    let out = run(exe, &["-U"], 120);
    let last = out.trim().lines().last().unwrap_or("").to_string();
    let low = last.to_lowercase();
    if !last.is_empty() && !low.contains("error") && !low.contains("unable") {
        return last;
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
    fn parsers() {
        let r = parse_search("abc\t3:00\tCh\tUp\t5\tSong\nbad line\n");
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].url, "https://www.youtube.com/watch?v=abc");
        assert_eq!(parse_meta("i\tT\tC\t90.0\t1:30\n").unwrap().seconds, 90.0);
        assert!(parse_meta("x\ty").is_none());
        assert_eq!(parse_items("i1\tA\ni2\tB").len(), 2);
    }
}
