//! Playlist picker, resume list and per-channel presets: pure parts. The UI glue is in the app crate.
use crate::cmd::Mode;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq)]
pub struct PlItem {
    pub id: String,
    pub url: String,
    pub title: String,
    pub dur: String,
}

/// Most items one picker confirm adds.
pub const ADD_CAP: usize = 500;
/// Mix lists (list=RD) never end, so the read stops here.
pub const MIX_CAP: usize = 300;

pub fn list_cap(url: &str) -> Option<usize> {
    url.contains("list=RD").then_some(MIX_CAP)
}

pub fn flat_args(url: &str, cookies: &str) -> Vec<String> {
    let mut a: Vec<String> = ["--flat-playlist", "--yes-playlist"].map(String::from).into();
    if let Some(n) = list_cap(url) {
        a.extend(["--playlist-end".into(), n.to_string()]);
    }
    a.extend(crate::ytdlp::cookie_args(cookies));
    a.extend(
        ["--print", "%(id)s\t%(duration_string)s\t%(url)s\t%(title)s", "--", url].map(String::from),
    );
    a
}

/// One item per line, in playlist order. The link is the entry URL, or the YouTube watch link of the id.
pub fn parse_flat(out: &str) -> Vec<PlItem> {
    out.lines()
        .filter_map(|l| {
            let p: Vec<&str> = l.splitn(4, '\t').collect();
            (p.len() == 4 && !p[0].is_empty() && p[0] != "NA").then(|| PlItem {
                id: p[0].into(),
                url: if p[2].starts_with("http") {
                    p[2].into()
                } else {
                    format!("https://www.youtube.com/watch?v={}", p[0])
                },
                title: p[3].into(),
                dur: if p[1] == "NA" { String::new() } else { p[1].into() },
            })
        })
        .collect()
}

/// Items read so far. A timeout keeps what arrived. Err = nothing usable, with the reason.
pub fn fetch_playlist(
    exe: &str,
    url: &str,
    cookies: &str,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<Vec<PlItem>, String> {
    let a = flat_args(url, cookies);
    let o = crate::ytdlp::run_ex(exe, &a.iter().map(String::as_str).collect::<Vec<_>>(), 120, Some(cancel));
    let items = parse_flat(&o.out);
    if !items.is_empty() {
        return Ok(items);
    }
    Err(read_error(&o.err, o.timed_out))
}

/// One line for the dialog: the last yt-dlp ERROR, else a timeout note.
pub fn read_error(err: &str, timed_out: bool) -> String {
    err.lines()
        .rev()
        .find_map(|l| l.trim().strip_prefix("ERROR:"))
        .map(|l| {
            if l.contains("not a bot") {
                crate::job::BOT.into()
            } else {
                l.trim().chars().take(160).collect()
            }
        })
        .unwrap_or_else(|| {
            if timed_out { "Reading took too long." } else { "No items found." }.into()
        })
}

fn run(exe: &str, a: &[String], secs: u64) -> String {
    crate::ytdlp::run(exe, &a.iter().map(String::as_str).collect::<Vec<_>>(), secs)
}

/// Ticked rows to a yt-dlp spec: [true, false, true, true] gives "1,3-4".
pub fn items_spec(sel: &[bool]) -> String {
    let mut out: Vec<String> = vec![];
    let mut i = 0;
    while i < sel.len() {
        if !sel[i] {
            i += 1;
            continue;
        }
        let start = i;
        while i + 1 < sel.len() && sel[i + 1] {
            i += 1;
        }
        out.push(if i > start {
            format!("{}-{}", start + 1, i + 1)
        } else {
            (i + 1).to_string()
        });
        i += 1;
    }
    out.join(",")
}

/// A queued job that was not finished. Stored in `data.json`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pending {
    pub url: String,
    pub mode: String,
    pub quality: String,
    pub items: String,
}

pub fn mode_from_str(s: &str) -> Option<Mode> {
    [
        Mode::Mp3,
        Mode::M4a,
        Mode::Flac,
        Mode::Wav,
        Mode::Opus,
        Mode::Mp4,
        Mode::Gif,
    ]
    .into_iter()
    .find(|m| m.as_str() == s)
}

/// Saved format, quality and folder for one channel.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChanPreset {
    pub id: String,
    pub name: String,
    pub mode: String,
    pub quality: String,
    /// Output folder, "" = the normal one.
    pub dest: String,
}

pub fn channel_args(url: &str, cookies: &str) -> Vec<String> {
    let mut a: Vec<String> = ["--no-playlist", "--skip-download"].map(String::from).into();
    a.extend(crate::ytdlp::cookie_args(cookies));
    a.extend(["--print", "%(channel_id)s\t%(channel)s", "--", url].map(String::from));
    a
}

/// (channel id, channel name) from the probe output.
pub fn parse_channel(out: &str) -> Option<(String, String)> {
    let (id, name) = out.lines().next()?.split_once('\t')?;
    (!matches!(id.trim(), "" | "NA")).then(|| (id.trim().into(), name.trim().into()))
}

pub fn probe_channel(exe: &str, url: &str, cookies: &str) -> Option<(String, String)> {
    parse_channel(&run(exe, &channel_args(url, cookies), 45))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn spec() {
        assert_eq!(items_spec(&[true, false, true, true]), "1,3-4");
        assert_eq!(items_spec(&[true, true, true]), "1-3");
        assert_eq!(items_spec(&[false, false]), "");
        assert_eq!(items_spec(&[false, true]), "2");
    }
    #[test]
    fn flat() {
        let r = parse_flat("a1\t3:21\tNA\tSong A\nb2\tNA\thttps://s/b\tSong\tB\nbad\n");
        assert_eq!(r.len(), 2);
        assert_eq!((r[0].dur.as_str(), r[0].title.as_str()), ("3:21", "Song A"));
        assert_eq!(r[0].url, "https://www.youtube.com/watch?v=a1");
        assert_eq!((r[1].dur.as_str(), r[1].title.as_str(), r[1].url.as_str()), ("", "Song\tB", "https://s/b"));
    }
    #[test]
    fn mix_cap_and_errors() {
        let has = |a: &[String], x: &str| a.iter().any(|v| v == x);
        assert!(has(&flat_args("https://y/watch?v=1&list=RDabc", ""), "--playlist-end"));
        assert!(!has(&flat_args("https://y/playlist?list=PL1", ""), "--playlist-end"));
        assert_eq!(read_error("x\nERROR: [y] Private\n", false), "[y] Private");
        assert_eq!(read_error("", true), "Reading took too long.");
        assert_eq!(read_error("ERROR: confirm you are not a bot", false), crate::job::BOT);
    }
    #[test]
    fn modes_and_channel() {
        assert_eq!(mode_from_str("mp4"), Some(Mode::Mp4));
        assert_eq!(mode_from_str("x"), None);
        assert_eq!(
            parse_channel("UC123\tSome Chan\n"),
            Some(("UC123".into(), "Some Chan".into()))
        );
        assert_eq!(parse_channel("NA\tx"), None);
        assert_eq!(parse_channel(""), None);
    }
}
