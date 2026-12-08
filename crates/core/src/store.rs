//! Settings, history, stats, badges and tips in `data.json`. Port of `store.py`.
use crate::cmd::Opts;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
#[cfg(not(windows))]
use std::time::{SystemTime, UNIX_EPOCH};

const HISTORY_MAX: usize = 200;
const TIPS: [&str; 10] = [
    "Open the action list on the first screen to see every action.",
    "Turn on clipboard watch. Copy links and they queue themselves.",
    "Type a song name instead of a link to search.",
    "Drop a .txt file of links into the link box to queue them all.",
    "Pause and resume while downloads run.",
    "Parallel downloads: raise the count in Options.",
    "Presets remember a whole setup. Save one in Options.",
    "Trim in Options, like 1:05-2:30, to keep just a section.",
    "Even out volume with Normalize when tracks sound uneven.",
    "Downloads suddenly failing? Update yt-dlp.",
];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stats {
    pub files: u64,
    pub bytes: u64,
    pub streak: u64,
    pub last_day: String,
    pub playlists: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub url: String,
    pub path: String,
    pub title: String,
    pub fmt: String,
    pub date: String,
    pub size: u64,
}

/// A finished file from a job.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FileRec {
    pub url: String,
    pub path: String,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Data {
    pub theme: String,
    pub chime: String,
    pub history: Vec<Entry>,
    pub presets: Vec<Value>,
    pub channels: Vec<Value>,
    pub badges: Vec<String>,
    pub opts: Opts,
    pub stats: Stats,
    /// Unknown keys stay in the file.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for Data {
    fn default() -> Self {
        Data {
            theme: "dark".into(),
            chime: "soft".into(),
            history: vec![],
            presets: vec![],
            channels: vec![],
            badges: vec![],
            opts: Opts::default(),
            stats: Stats::default(),
            extra: Map::new(),
        }
    }
}

pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("USERPROFILE")
                .or_else(|| std::env::var_os("HOME"))
                .map(PathBuf::from)
        })
        .unwrap_or_default();
    base.join("yt_grab")
}

pub fn downloads_dir() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_default()
        .join("Downloads")
}

/// Missing or bad file gives defaults.
pub fn load(dir: &Path) -> Data {
    std::fs::read_to_string(dir.join("data.json"))
        .ok()
        .and_then(|s| serde_json::from_str(s.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_default()
}

/// `trim` and `shutdown` are session only. Python used indent 1.
pub fn save(dir: &Path, data: &Data) -> std::io::Result<()> {
    let mut copy = data.clone();
    copy.opts.trim.clear();
    copy.opts.shutdown = false;
    let mut v = serde_json::to_value(&copy).map_err(std::io::Error::other)?;
    if let Some(o) = v.get_mut("opts").and_then(Value::as_object_mut) {
        o.remove("trim");
        o.remove("shutdown");
    }
    let mut buf = Vec::new();
    let fmt = serde_json::ser::PrettyFormatter::with_indent(b" ");
    let mut ser = serde_json::Serializer::with_formatter(&mut buf, fmt);
    v.serialize(&mut ser).map_err(std::io::Error::other)?;
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join("data.json"), buf)
}

pub fn archive_path(dir: &Path, mode: &str) -> PathBuf {
    let _ = std::fs::create_dir_all(dir);
    dir.join(format!("archive_{mode}.txt"))
}

type Badge = (&'static str, fn(&Stats) -> bool);
const BADGES: [Badge; 9] = [
    ("First grab", |s| s.files >= 1),
    ("10 files", |s| s.files >= 10),
    ("100 files", |s| s.files >= 100),
    ("500 files", |s| s.files >= 500),
    ("3 day streak", |s| s.streak >= 3),
    ("7 day streak", |s| s.streak >= 7),
    ("30 day streak", |s| s.streak >= 30),
    ("Playlist pro", |s| s.playlists >= 1),
    ("1 GB saved", |s| s.bytes >= 1 << 30),
];

/// Days since 1970-01-01 to "YYYY-MM-DD".
pub fn day_string(days: i64) -> String {
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Local day number. Same scale as UTC days, so `day_string` works.
#[cfg(windows)]
pub fn today() -> i64 {
    #[repr(C)]
    #[derive(Default)]
    struct SystemTime {
        y: u16,
        m: u16,
        dow: u16,
        d: u16,
        h: u16,
        mi: u16,
        s: u16,
        ms: u16,
    }
    extern "system" {
        fn GetLocalTime(t: *mut SystemTime);
    }
    let mut t = SystemTime::default();
    // SAFETY: t is a valid SYSTEMTIME. The call only writes to it.
    unsafe { GetLocalTime(&mut t) };
    // Days from civil date.
    let (y, m, d) = (
        i64::from(t.y) - i64::from(t.m <= 2),
        i64::from(t.m),
        i64::from(t.d),
    );
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
}

/// Day number in UTC. No time zone data without extra crates.
#[cfg(not(windows))]
pub fn today() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| (d.as_secs() / 86400) as i64)
        .unwrap_or(0)
}

/// Pure part of `record`. Returns new badge names. Does not save.
pub fn record_on(
    data: &mut Data,
    files: &[FileRec],
    mode: &str,
    playlists: u64,
    day: i64,
    size_of: impl Fn(&str) -> u64,
) -> Vec<String> {
    let (now, yest) = (day_string(day), day_string(day - 1));
    let st = &mut data.stats;
    let mut added = Vec::new();
    for f in files {
        let size = size_of(&f.path);
        st.files += 1;
        st.bytes += size;
        added.push(Entry {
            url: f.url.clone(),
            path: f.path.clone(),
            title: f.title.clone(),
            fmt: mode.to_uppercase(),
            date: now.clone(),
            size,
        });
    }
    st.playlists += playlists;
    added.reverse();
    added.append(&mut data.history);
    added.truncate(HISTORY_MAX);
    data.history = added;
    if !files.is_empty() && st.last_day != now {
        st.streak = if st.last_day == yest {
            st.streak + 1
        } else {
            1
        };
        st.last_day = now;
    }
    let fresh: Vec<String> = BADGES
        .iter()
        .filter(|(n, t)| t(&data.stats) && !data.badges.iter().any(|b| b == n))
        .map(|(n, _)| n.to_string())
        .collect();
    data.badges.extend(fresh.iter().cloned());
    fresh
}

/// Adds files to history and stats, then saves. Returns new badge names.
pub fn record(
    dir: &Path,
    data: &mut Data,
    files: &[FileRec],
    mode: &str,
    playlists: u64,
) -> Vec<String> {
    let fresh = record_on(data, files, mode, playlists, today(), |p| {
        std::fs::metadata(p).map(|m| m.len()).unwrap_or(0)
    });
    let _ = save(dir, data);
    fresh
}

pub fn tip_of_the_day() -> &'static str {
    TIPS[(today() + 719163) as usize % TIPS.len()] // Python ordinal = days since epoch + 719163
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mg_store_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }
    fn f(n: usize) -> Vec<FileRec> {
        (0..n)
            .map(|i| FileRec {
                url: "u".into(),
                path: format!("p{i}"),
                title: format!("t{i}"),
            })
            .collect()
    }

    #[test]
    fn day_format() {
        assert_eq!(day_string(0), "1970-01-01");
        assert_eq!(day_string(19782), "2024-02-29");
    }
    #[test]
    fn old_file_loads_and_round_trips() {
        let d = tmp("rt");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("data.json"), r#"{"theme":"light","opts":{"parallel":5},"history":[{"url":"a","path":"b","title":"c","fmt":"MP3","date":"2024-01-01","size":3}],"foo":1}"#).unwrap();
        let mut data = load(&d);
        assert_eq!(data.theme, "light");
        assert_eq!(data.opts.parallel, 5);
        assert!(data.opts.dedupe);
        assert_eq!(data.history[0].size, 3);
        data.opts.trim = "1:00-2:00".into();
        data.opts.shutdown = true;
        save(&d, &data).unwrap();
        let text = std::fs::read_to_string(d.join("data.json")).unwrap();
        assert!(!text.contains("trim") && !text.contains("shutdown"));
        assert!(text.contains("\n \"theme\""));
        let back = load(&d);
        assert_eq!(back.history, data.history);
        assert_eq!(back.extra.get("foo"), Some(&Value::from(1)));
        assert_eq!(load(&tmp("none")), Data::default());
    }
    #[test]
    fn streak_and_badges() {
        let mut d = Data::default();
        let sz = |_: &str| 1u64;
        let b = record_on(&mut d, &f(1), "mp3", 0, 100, sz);
        assert_eq!(b, vec!["First grab"]);
        assert_eq!(d.stats.streak, 1);
        record_on(&mut d, &f(1), "mp3", 0, 100, sz);
        assert_eq!(d.stats.streak, 1);
        record_on(&mut d, &f(1), "mp3", 1, 101, sz);
        assert_eq!(d.stats.streak, 2);
        let b = record_on(&mut d, &f(1), "mp3", 0, 102, sz);
        assert_eq!(b, vec!["3 day streak"]);
        record_on(&mut d, &f(1), "mp3", 0, 110, sz);
        assert_eq!(d.stats.streak, 1);
        assert!(d.badges.contains(&"Playlist pro".to_string()));
        assert_eq!(d.history[0].fmt, "MP3");
    }
    #[test]
    fn history_cap_and_order() {
        let mut d = Data::default();
        record_on(&mut d, &f(150), "mp4", 0, 5, |_| 0);
        record_on(&mut d, &f(100), "mp4", 0, 5, |_| 0);
        assert_eq!(d.history.len(), 200);
        assert_eq!(d.history[0].title, "t99");
        assert_eq!(d.stats.files, 250);
        assert!(d.badges.contains(&"100 files".to_string()));
    }
}
