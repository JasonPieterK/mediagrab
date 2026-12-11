//! Playlist picker, resume list and per-channel presets: pure parts. The UI glue is in the app crate.
use crate::cmd::Mode;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq)]
pub struct PlItem {
    pub title: String,
    pub dur: String,
}

pub fn flat_args(url: &str) -> Vec<String> {
    [
        "--flat-playlist",
        "--yes-playlist",
        "--print",
        "%(id)s\t%(duration_string)s\t%(title)s",
        url,
    ]
    .map(String::from)
    .into()
}

/// One item per line, in playlist order. The list position is the `--playlist-items` index.
pub fn parse_flat(out: &str) -> Vec<PlItem> {
    out.lines()
        .filter_map(|l| {
            let p: Vec<&str> = l.splitn(3, '\t').collect();
            (p.len() == 3).then(|| PlItem {
                title: p[2].into(),
                dur: if p[1] == "NA" {
                    String::new()
                } else {
                    p[1].into()
                },
            })
        })
        .collect()
}

fn run(exe: &str, a: &[String], secs: u64) -> String {
    crate::ytdlp::run(exe, &a.iter().map(String::as_str).collect::<Vec<_>>(), secs)
}

pub fn fetch_playlist(exe: &str, url: &str) -> Vec<PlItem> {
    parse_flat(&run(exe, &flat_args(url), 120))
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

pub fn channel_args(url: &str) -> Vec<String> {
    [
        "--no-playlist",
        "--skip-download",
        "--print",
        "%(channel_id)s\t%(channel)s",
        url,
    ]
    .map(String::from)
    .into()
}

/// (channel id, channel name) from the probe output.
pub fn parse_channel(out: &str) -> Option<(String, String)> {
    let (id, name) = out.lines().next()?.split_once('\t')?;
    (!matches!(id.trim(), "" | "NA")).then(|| (id.trim().into(), name.trim().into()))
}

pub fn probe_channel(exe: &str, url: &str) -> Option<(String, String)> {
    parse_channel(&run(exe, &channel_args(url), 45))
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
        let r = parse_flat("a1\t3:21\tSong A\nb2\tNA\tSong\tB\nbad\n");
        assert_eq!(r.len(), 2);
        assert_eq!((r[0].dur.as_str(), r[0].title.as_str()), ("3:21", "Song A"));
        assert_eq!((r[1].dur.as_str(), r[1].title.as_str()), ("", "Song\tB"));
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
