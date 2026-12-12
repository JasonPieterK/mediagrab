//! Settings, history, stats and tips in `data.json`. Port of `store.py`.
use crate::cmd::Opts;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
#[cfg(not(windows))]
use std::time::{SystemTime, UNIX_EPOCH};

/// Newest entries kept in history.
pub const HISTORY_MAX: usize = 5000;
/// Keys that belong to a `Data` field. `extra` must never hold them.
const KNOWN: [&str; 17] = [
    "theme", "chime", "history", "presets", "channels", "badges", "opts", "stats", "sched", "pending",
    "chan_presets", "seen_version", "whats_new_off", "accent", "text_pct", "win", "race_view",
];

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
    field_or(&mut m, "accent", &mut d.accent);
    field_or(&mut m, "text_pct", &mut d.text_pct);
    field_or(&mut m, "race_view", &mut d.race_view);
    if let Some(v) = m.remove("sched") {
        d.sched = lenient_obj(v);
    }
    if let Some(v) = m.remove("win") {
        d.win = lenient_obj(v);
    }
    if let Some(Value::Array(a)) = m.remove("pending") {
        d.pending = a.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect();
    }
    if let Some(Value::Array(a)) = m.remove("chan_presets") {
        d.chan_presets = a.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect();
    }
    if let Some(Value::Array(a)) = m.remove("history") {
        d.history = a.into_iter().filter_map(lenient_entry).collect();
        d.history.truncate(HISTORY_MAX);
    }
    if let Some(v) = m.remove("opts") {
        d.opts = lenient_obj(v);
    }
    if let Some(v) = m.remove("stats") {
        d.stats = lenient_obj(v);
    }
    m.retain(|k, _| !KNOWN.contains(&k.as_str())); // a bad-typed known key must not come back
    d.extra = m;
    Some(d)
}

fn lenient_entry(v: Value) -> Option<Entry> {
    matches!(v, Value::Object(_)).then(|| lenient_obj(v))
}

/// Dirs whose data.json exists but could not be read. `save` refuses them, so defaults never replace real data.
fn blocked() -> std::sync::MutexGuard<'static, Vec<PathBuf>> {
    static B: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());
    B.lock().unwrap_or_else(|e| e.into_inner())
}

/// Missing file gives defaults. A file that does not parse is copied to `data.json.bad` first.
/// A file that exists but cannot be read gives defaults and blocks saves to this dir.
pub fn load(dir: &Path) -> Data {
    let p = dir.join("data.json");
    let mut res = std::fs::read(&p);
    for _ in 0..3 {
        if res.as_ref().err().is_none_or(|e| e.kind() == std::io::ErrorKind::NotFound) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
        res = std::fs::read(&p);
    }
    let bytes = match res {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Data::default(),
        Err(_) => {
            let _ = std::fs::copy(&p, dir.join("data.json.bad"));
            blocked().push(dir.to_path_buf());
            return Data::default();
        }
    };
    blocked().retain(|d| d != dir);
    parse_lenient(&String::from_utf8_lossy(&bytes)).unwrap_or_else(|| {
        let _ = std::fs::copy(&p, dir.join("data.json.bad"));
        Data::default()
    })
}

/// `trim` and `shutdown` are session only. Compact JSON, written beside then renamed.
pub fn save(dir: &Path, data: &Data) -> std::io::Result<()> {
    if blocked().iter().any(|d| d == dir) {
        return Err(std::io::Error::other("data.json could not be read; not overwriting it"));
    }
    let mut copy = data.clone();
    copy.opts.trim.clear();
    copy.opts.shutdown = false;
    copy.extra.retain(|k, _| !KNOWN.contains(&k.as_str()));
    copy.history.truncate(HISTORY_MAX);
    let mut v = serde_json::to_value(&copy).map_err(std::io::Error::other)?;
    if let Some(o) = v.get_mut("opts").and_then(Value::as_object_mut) {
        o.remove("trim");
        o.remove("shutdown");
    }
    let buf = serde_json::to_vec(&v).map_err(std::io::Error::other)?;
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!("data.json.{}.tmp", std::process::id()));
    let r = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        std::io::Write::write_all(&mut f, &buf)?;
        f.sync_all()?;
        std::fs::rename(&tmp, dir.join("data.json"))
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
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
    added.truncate(HISTORY_MAX);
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
    if let Err(e) = save(dir, data) {
        eprintln!("mediagrab: could not save data.json: {e}");
    }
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
        assert!(!text.contains('\n'));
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
    #[test]
    fn every_field_round_trips() {
        let d = tmp("all");
        let mut x = Data::default();
        x.theme = "light".into();
        x.chime = "bell".into();
        x.history = vec![Entry { url: "u".into(), title: "t".into(), size: 7, ..Default::default() }];
        x.presets = vec![Value::from("p")];
        x.channels = vec![Value::from("c")];
        x.badges = vec!["first".into()];
        x.opts.parallel = 6;
        x.stats = Stats { files: 3, bytes: 9, playlists: 2 };
        x.sched = crate::sched::Schedule { armed: true, time: "01:30".into(), idle_only: true, unmetered_only: true };
        x.pending = vec![crate::engine::Pending { url: "a".into(), mode: "mp3".into(), quality: "q".into(), items: "1".into() }];
        x.chan_presets = vec![crate::engine::ChanPreset { id: "i".into(), name: "n".into(), mode: "mp4".into(), quality: "q".into(), dest: "d".into() }];
        x.seen_version = "1.2.3".into();
        x.whats_new_off = true;
        x.accent = 4;
        x.text_pct = 120;
        x.win = Win { set: true, x: 5, y: 6, w: 700, h: 500, page: 2 };
        x.race_view = true;
        x.extra.insert("future".into(), Value::from(1));
        // A stale copy of a known key must not beat the real field.
        x.extra.insert("accent".into(), Value::from(99));
        save(&d, &x).unwrap();
        let mut want = x.clone();
        want.extra.remove("accent");
        assert_eq!(load(&d), want);
        let _ = std::fs::remove_dir_all(d);
    }
    #[test]
    fn old_stats_keys_are_ignored() {
        let t = parse_lenient(r#"{"stats":{"files":2,"streak":3,"last_day":"x"},"accent":"bad"}"#).unwrap();
        assert_eq!(t.stats.files, 2);
        assert_eq!((t.accent, t.extra.len()), (0, 0));
    }
    #[test]
    fn history_is_capped() {
        let mut d = Data::default();
        record_on(&mut d, &f(HISTORY_MAX), "mp3", 0, 1, |_| 0);
        record_on(&mut d, &f(3), "mp3", 0, 1, |_| 0);
        assert_eq!(d.history.len(), HISTORY_MAX);
        assert_eq!(d.history[0].title, "t2");
    }
    #[test]
    fn unreadable_file_is_not_overwritten() {
        let d = tmp("unread");
        std::fs::create_dir_all(d.join("data.json")).unwrap(); // a dir cannot be read as a file
        assert_eq!(load(&d), Data::default());
        assert!(save(&d, &Data::default()).is_err());
        let _ = std::fs::remove_dir_all(d);
    }
}
