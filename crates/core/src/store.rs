//! Settings, history, stats and tips in `data.json`. Port of `store.py`.
use crate::cmd::Opts;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
#[cfg(not(windows))]
use std::time::{SystemTime, UNIX_EPOCH};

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
    pub channel: String,
}

/// A finished file from a job.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FileRec {
    pub url: String,
    pub path: String,
    pub title: String,
    #[serde(default)]
    pub channel: String,
}

/// Window size, position and last page. `set` is false until the first save.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Win {
    pub set: bool,
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub page: i32,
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
    pub sched: crate::sched::Schedule,
    /// Jobs that were queued or running when the app closed.
    pub pending: Vec<crate::engine::Pending>,
    pub chan_presets: Vec<crate::engine::ChanPreset>,
    /// Last version that showed "What's new". Empty = never.
    pub seen_version: String,
    /// User turned off the release notes dialog.
    pub whats_new_off: bool,
    /// Accent swatch, 0 = theme default.
    pub accent: u32,
    /// Text size in percent, 0 = 100.
    pub text_pct: u32,
    pub win: Win,
    /// Queue shows lanes with runners instead of rows.
    pub race_view: bool,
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
            sched: Default::default(),
            pending: vec![],
            chan_presets: vec![],
            seen_version: String::new(),
            whats_new_off: false,
            accent: 0,
            text_pct: 0,
            win: Win::default(),
            race_view: false,
            extra: Map::new(),
        }
    }
}

pub fn data_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("MEDIAGRAB_DATA_DIR").filter(|d| !d.is_empty()) {
        let d = PathBuf::from(d);
        let _ = std::fs::create_dir_all(&d);
        return d;
    }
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

/// Overlay `v` on the defaults of `T` key by key. A bad key keeps its default.
fn lenient_obj<T: Default + Serialize + serde::de::DeserializeOwned>(v: Value) -> T {
    let Ok(Value::Object(mut base)) = serde_json::to_value(T::default()) else {
        return T::default();
    };
    if let Value::Object(m) = v {
        for (k, x) in m {
            let old = base.insert(k.clone(), x);
            if serde_json::from_value::<T>(Value::Object(base.clone())).is_err() {
                match old {
                    Some(o) => base.insert(k, o),
                    None => base.remove(&k),
                };
            }
        }
    }
    serde_json::from_value(Value::Object(base)).unwrap_or_default()
}

fn field_or<T: serde::de::DeserializeOwned>(m: &mut Map<String, Value>, k: &str, out: &mut T) {
    if let Some(x) = m.remove(k).and_then(|v| serde_json::from_value(v).ok()) {
        *out = x;
    }
}

/// Read each field on its own, so one wrong type does not wipe the rest.
pub fn parse_lenient(text: &str) -> Option<Data> {
    let Value::Object(mut m) = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()? else {
        return None;
    };
    let mut d = Data::default();
    field_or(&mut m, "theme", &mut d.theme);
    field_or(&mut m, "chime", &mut d.chime);
    field_or(&mut m, "presets", &mut d.presets);
    field_or(&mut m, "channels", &mut d.channels);
    field_or(&mut m, "badges", &mut d.badges);
    field_or(&mut m, "seen_version", &mut d.seen_version);
    field_or(&mut m, "whats_new_off", &mut d.whats_new_off);
    if let Some(Value::Array(a)) = m.remove("history") {
        d.history = a.into_iter().filter_map(lenient_entry).collect();
    }
    if let Some(v) = m.remove("opts") {
        d.opts = lenient_obj(v);
    }
    if let Some(v) = m.remove("stats") {
        d.stats = lenient_obj(v);
    }
    d.extra = m;
    Some(d)
}

fn lenient_entry(v: Value) -> Option<Entry> {
    matches!(v, Value::Object(_)).then(|| lenient_obj(v))
}

/// Missing file gives defaults. A file that does not parse is copied to `data.json.bad` first.
pub fn load(dir: &Path) -> Data {
    let p = dir.join("data.json");
    let Ok(bytes) = std::fs::read(&p) else {
        return Data::default();
    };
    parse_lenient(&String::from_utf8_lossy(&bytes)).unwrap_or_else(|| {
        let _ = std::fs::copy(&p, dir.join("data.json.bad"));
        Data::default()
    })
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
    // Write beside, then rename: a crash mid-write cannot cut data.json.
    let tmp = dir.join("data.json.tmp");
    std::fs::write(&tmp, buf)?;
    std::fs::rename(&tmp, dir.join("data.json"))
}

pub fn archive_path(dir: &Path, mode: &str) -> PathBuf {
    let _ = std::fs::create_dir_all(dir);
    dir.join(format!("archive_{mode}.txt"))
}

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

#[cfg(windows)]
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

#[cfg(windows)]
fn local_time() -> SystemTime {
    extern "system" {
        fn GetLocalTime(t: *mut SystemTime);
    }
    let mut t = SystemTime::default();
    // SAFETY: t is a valid SYSTEMTIME. The call only writes to it.
    unsafe { GetLocalTime(&mut t) };
    t
}

/// Local hour 0 to 23.
#[cfg(windows)]
pub fn local_hour() -> u8 {
    local_time().h as u8
}

/// UTC hour. No time zone data without extra crates.
#[cfg(not(windows))]
pub fn local_hour() -> u8 {
    (SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
        / 3600
        % 24) as u8
}

/// Local day number. Same scale as UTC days, so `day_string` works.
#[cfg(windows)]
pub fn today() -> i64 {
    let t = local_time();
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

/// Pure part of `record`. Does not save.
pub fn record_on(
    data: &mut Data,
    files: &[FileRec],
    mode: &str,
    playlists: u64,
    day: i64,
    size_of: impl Fn(&str) -> u64,
) {
    let now = day_string(day);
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
            channel: f.channel.clone(),
        });
    }
    st.playlists += playlists;
    added.reverse();
    added.append(&mut data.history);
    data.history = added;
}

/// Adds files to history and stats, then saves.
pub fn record(
    dir: &Path,
    data: &mut Data,
    files: &[FileRec],
    mode: &str,
    playlists: u64,
) {
    record_on(data, files, mode, playlists, today(), |p| {
        std::fs::metadata(p).map(|m| m.len()).unwrap_or(0)
    });
    let _ = save(dir, data);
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
                ..Default::default()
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
    fn bad_field_keeps_the_rest() {
        let t = r#"{"theme":null,"chime":"bell","opts":{"parallel":"x","dedupe":false},"history":[{"title":"a","size":"big"},5,{"title":"b"}],"stats":{"files":4}}"#;
        let d = parse_lenient(t).unwrap();
        assert_eq!((d.theme.as_str(), d.chime.as_str()), ("dark", "bell"));
        assert_eq!(d.opts.parallel, Opts::default().parallel);
        assert!(!d.opts.dedupe);
        assert_eq!(d.history.len(), 2);
        assert_eq!(d.history[0].title, "a");
        assert_eq!(d.stats.files, 4);
        assert!(parse_lenient("not json").is_none());
    }
    #[test]
    fn bad_file_is_kept_and_save_is_atomic() {
        let d = tmp("bad");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("data.json"), "{oops").unwrap();
        assert_eq!(load(&d), Data::default());
        assert_eq!(std::fs::read_to_string(d.join("data.json.bad")).unwrap(), "{oops");
        save(&d, &Data::default()).unwrap();
        assert!(!d.join("data.json.tmp").exists());
        assert!(parse_lenient(&std::fs::read_to_string(d.join("data.json")).unwrap()).is_some());
    }
    #[test]
    fn record_counts() {
        let mut d = Data::default();
        let sz = |_: &str| 1u64;
        record_on(&mut d, &f(1), "mp3", 0, 100, sz);
        record_on(&mut d, &f(2), "mp3", 1, 101, sz);
        assert_eq!((d.stats.files, d.stats.bytes, d.stats.playlists), (3, 3, 1));
        assert_eq!(d.history[0].fmt, "MP3");
    }
    #[test]
    fn history_keeps_all_in_order() {
        let mut d = Data::default();
        record_on(&mut d, &f(150), "mp4", 0, 5, |_| 0);
        record_on(&mut d, &f(100), "mp4", 0, 5, |_| 0);
        assert_eq!(d.history.len(), 250);
        assert_eq!(d.history[0].title, "t99");
        assert_eq!(d.history[249].title, "t0");
        assert_eq!(d.stats.files, 250);
    }
}
