//! yt-dlp command building. Port of `engine.py:build_cmd`.
use crate::subs::{sort_key, sub_args};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub const PROGRESS: &str = "download:P|%(progress._percent_str)s|%(progress._speed_str)s|%(progress._eta_str)s|%(progress.speed)s";
pub const CLEAN_TITLE: &str = r"(?i)\s*[\(\[][^\)\]]*(?:official|lyric|audio|video|visuali[sz]er|\bmv\b|\bhd\b|\bhq\b|4k)[^\)\]]*[\)\]]";
pub const SPLIT_TITLE: &str = r"title:(?P<artist>.+?)\s+[-–—]\s+(?P<song>.+)";
const ARTIST: &str = "%(artist,channel,uploader|Unknown)s";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Mp3,
    M4a,
    Flac,
    Wav,
    Opus,
    Mp4,
    Gif,
}

impl Mode {
    pub const AUDIO: [Mode; 5] = [Mode::Mp3, Mode::M4a, Mode::Flac, Mode::Wav, Mode::Opus];
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Mp3 => "mp3",
            Mode::M4a => "m4a",
            Mode::Flac => "flac",
            Mode::Wav => "wav",
            Mode::Opus => "opus",
            Mode::Mp4 => "mp4",
            Mode::Gif => "gif",
        }
    }
    pub fn is_audio(self) -> bool {
        Self::AUDIO.contains(&self)
    }
}

/// User options. Field names match `data.json` `opts`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Opts {
    pub playlist: bool,
    pub extras: bool,
    /// Embed the thumbnail as cover art (not for GIF or WAV).
    pub cover: bool,
    pub dedupe: bool,
    pub clean: bool,
    pub sponsor: bool,
    pub chapters: bool,
    pub lyrics: bool,
    pub normalize: bool,
    pub sort: String,
    pub cookies: String,
    pub dest: String,
    pub parallel: u32,
    pub limit: String,
    pub naming: String,
    pub preview: bool,
    pub trim: String,
    pub shutdown: bool,
    /// File name pattern like `{channel} - {title}`. Empty = use `naming`.
    pub template: String,
    pub edit_tags: bool,
    pub subs: crate::subs::SubOpts,
}

impl Default for Opts {
    fn default() -> Self {
        Opts {
            playlist: false,
            extras: false,
            cover: true,
            dedupe: true,
            clean: false,
            sponsor: false,
            chapters: false,
            lyrics: false,
            normalize: false,
            sort: String::new(),
            cookies: String::new(),
            dest: String::new(),
            parallel: 4,
            limit: String::new(),
            naming: "youtube".into(),
            preview: false,
            trim: String::new(),
            shutdown: false,
            template: String::new(),
            edit_tags: false,
            subs: Default::default(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Config {
    pub opts: Opts,
    pub mode: Mode,
    pub out_dir: String,
    pub quality: String,
    pub archive: String,
    /// Playlist items per URL, for example "1,3-5".
    pub items: HashMap<String, String>,
}

/// (key, label, output template, splits "Artist - Song" titles, extra flags)
pub fn naming(key: &str) -> (&'static str, String, bool, &'static [&'static str]) {
    let song = "%(song,title)s";
    match key {
        "song" => ("Song only", song.into(), true, &[]),
        "artist_song" => ("Artist - Song", format!("{ARTIST} - {song}"), true, &[]),
        "song_artist" => ("Song - Artist", format!("{song} - {ARTIST}"), true, &[]),
        "channel_title" => (
            "Channel - Title",
            "%(channel,uploader|Unknown)s - %(title)s".into(),
            false,
            &[],
        ),
        "numbered" => (
            "01 - Title",
            "%(playlist_index&{} - |)s%(title)s".into(),
            false,
            &[],
        ),
        "date_title" => (
            "Date - Title",
            "%(upload_date>%Y-%m-%d)s - %(title)s".into(),
            false,
            &[],
        ),
        "title_id" => ("Title [id]", "%(title)s [%(id)s]".into(), false, &[]),
        "safe" => (
            "Safe filenames",
            "%(title)s".into(),
            false,
            &["--restrict-filenames"],
        ),
        _ => ("Like YouTube", "%(title)s".into(), false, &[]),
    }
}

/// A watch link with `list=RD` is a YouTube Mix (auto radio): it counts as one video.
pub fn is_playlist(url: &str) -> bool {
    if url.contains("/playlist") {
        return true;
    }
    let mix_video = url.contains("v=") && url.contains("list=RD");
    url.contains("list=") && !mix_video
}

/// Fragment threads per job. Total stays near 12 connections whatever the job count.
fn frag_threads(parallel: u32) -> u32 {
    (12 / parallel.max(1)).clamp(2, 8)
}

/// "1:05-2:30", "90-inf": two times with an optional hour and minute part, end may be "inf".
pub fn trim_ok(s: &str) -> bool {
    let t = |x: &str, inf: bool| {
        (inf && x == "inf")
            || (x.split(':').count() <= 3
                && x.split(':').all(|p| {
                    let (w, f) = p.split_once('.').unwrap_or((p, "0"));
                    !w.is_empty() && w.bytes().all(|b| b.is_ascii_digit()) && f.bytes().all(|b| b.is_ascii_digit())
                }))
    };
    s.split_once('-').is_some_and(|(a, b)| t(a, false) && t(b, true))
}

/// Same key for every spelling of one YouTube video. Other links keep their text.
pub fn dup_key(url: &str) -> String {
    let u = url.trim();
    let rest = u.split("//").nth(1).unwrap_or(u);
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = host.trim_start_matches("www.").trim_start_matches("m.").to_lowercase();
    let (path, query) = path.split_once('?').unwrap_or((path, ""));
    let id = if host == "youtu.be" {
        path.split('/').next().unwrap_or("").to_string()
    } else if host == "youtube.com" || host == "music.youtube.com" {
        let v = query.split('&').find_map(|q| q.strip_prefix("v="));
        match (path, v) {
            ("watch", Some(v)) => v.split('#').next().unwrap_or("").to_string(),
            _ => path
                .strip_prefix("shorts/")
                .or_else(|| path.strip_prefix("embed/"))
                .or_else(|| path.strip_prefix("live/"))
                .map(|x| x.to_string())
                .unwrap_or_default(),
        }
    } else {
        String::new()
    };
    // A list= link may mean the whole list, so it keeps its own key.
    if id.is_empty() || query.contains("list=") {
        u.into()
    } else {
        format!("yt:{id}")
    }
}

pub fn build_cmd(exe: &str, url: &str, cfg: &Config, force: bool) -> Vec<String> {
    let o = &cfg.opts;
    let mode = cfg.mode;
    let folder = crate::library::sort_prefix(&o.sort, mode);
    let (_, name, mut splits, mut name_flags) = naming(&o.naming);
    // A valid template replaces the naming choice. A bad one is ignored.
    let tpl = crate::library::file_template(&o.template).ok();
    if tpl.is_some() {
        splits = false;
        name_flags = &[];
    }
    let out_name = tpl.unwrap_or_else(|| format!("{name}.%(ext)s"));
    let mut c: Vec<String> = Vec::new();
    let mut add = |xs: &[&str]| c.extend(xs.iter().map(|s| s.to_string()));
    add(&[
        exe,
        "--newline",
        "--progress",
        "--color",
        "never",
        "--no-warnings",
        "--encoding",
        "utf-8",
        "-N",
        &frag_threads(o.parallel).to_string(),
        "--http-chunk-size",
        "10M",
        "--continue",
        "--retries",
        "10",
        "--fragment-retries",
        "10",
        "--extractor-retries",
        "3",
        // Playlist links download the whole list; a single video link stays single.
        if is_playlist(url) {
            "--yes-playlist"
        } else {
            "--no-playlist"
        },
        "-P",
        &cfg.out_dir,
        "-o",
        &format!("{folder}{out_name}"),
    ]);
    add(name_flags);
    add(&[
        "--print",
        "before_dl:T|%(playlist_index|)s|%(n_entries|)s|%(title)s",
        "--print",
        "after_move:F|%(webpage_url)s|%(filepath)s|%(title)s\t%(channel,uploader|)s",
        "--progress-template",
        PROGRESS,
    ]);
    if mode.is_audio() {
        add(&["-x", "--audio-format", mode.as_str()]);
        if !o.subs.audio.is_empty() {
            add(&["-S", &sort_key(&o.subs.audio, "")]);
        }
        if mode == Mode::Mp3 {
            add(&[
                "--audio-quality",
                if cfg.quality.is_empty() {
                    "0"
                } else {
                    &cfg.quality
                },
            ]);
        }
        if o.normalize {
            add(&[
                "--postprocessor-args",
                "ExtractAudio:-af loudnorm=I=-16:TP=-1.5:LRA=11",
            ]);
        }
        if o.extras && mode != Mode::Wav {
            add(&["--embed-metadata"]);
        }
    } else if mode == Mode::Gif {
        add(&[
            "-f",
            "bv*[height<=360]/b[height<=360]/b",
            "--recode-video",
            "gif",
            "--postprocessor-args",
            "VideoConvertor:-vf fps=12,scale=320:-1:flags=lanczos",
        ]);
    } else {
        let q = &cfg.quality;
        let f = if q.is_empty() {
            "bv*+ba/b".to_string()
        } else {
            format!("bv*[height<={q}]+ba/b[height<={q}]")
        };
        add(&[
            "-f",
            &f,
            "-S",
            &sort_key(&o.subs.audio, "ext:mp4:m4a"),
            "--merge-output-format",
            "mp4",
        ]);
        if o.extras {
            add(&[
                "--write-subs",
                "--sub-langs",
                "en.*",
                "--embed-subs",
            ]);
        }
    }
    if o.cover && mode != Mode::Gif && mode != Mode::Wav {
        add(&["--embed-thumbnail", "--convert-thumbnails", "jpg"]);
    }
    // After `extras`, so its default subtitle flags do not win.
    let subs = sub_args(&o.subs, mode == Mode::Mp4);
    add(&subs.iter().map(String::as_str).collect::<Vec<_>>());
    if trim_ok(&o.trim) {
        add(&[
            "--download-sections",
            &format!("*{}", o.trim),
            "--force-keyframes-at-cuts",
        ]);
    }
    if !o.limit.is_empty() {
        add(&["--limit-rate", &o.limit]);
    }
    if !o.cookies.is_empty() {
        add(&["--cookies-from-browser", &o.cookies]);
    }
    if o.sponsor {
        add(&["--sponsorblock-remove", "sponsor,selfpromo,intro,outro"]);
    }
    if o.chapters {
        add(&[
            "--split-chapters",
            "-o",
            &format!("chapter:{folder}%(title)s - %(section_number)02d %(section_title)s.%(ext)s"),
        ]);
    }
    if o.clean || splits {
        add(&["--replace-in-metadata", "title", CLEAN_TITLE, ""]);
    }
    if splits {
        add(&["--parse-metadata", SPLIT_TITLE]);
    }
    if o.dedupe && !force {
        add(&["--download-archive", &cfg.archive]);
    }
    if let Some(items) = cfg.items.get(url).filter(|s| !s.is_empty()) {
        add(&["--playlist-items", items]);
    }
    // "--" ends options, so a URL that starts with "-" stays a URL.
    c.push("--".into());
    c.push(url.to_string());
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(mode: Mode) -> Config {
        Config {
            opts: Opts::default(),
            mode,
            out_dir: "D".into(),
            quality: String::new(),
            archive: "A.txt".into(),
            items: HashMap::new(),
        }
    }
    fn has(c: &[String], pair: &[&str]) -> bool {
        c.windows(pair.len())
            .any(|w| w.iter().zip(pair).all(|(a, b)| a == b))
    }

    #[test]
    fn template_and_month_sort() {
        let mut c = cfg(Mode::Mp3);
        c.opts.sort = "month".into();
        c.opts.template = "{channel} - {title}".into();
        let cmd = build_cmd("yt", "U", &c, false);
        assert!(has(&cmd, &["-o", "%(epoch>%Y-%m)s/%(channel,uploader|Unknown)s - %(title)s.%(ext)s"]));
        c.opts.template = "a/{title}".into(); // bad pattern falls back to naming
        assert!(has(&build_cmd("yt", "U", &c, false), &["-o", "%(epoch>%Y-%m)s/%(title)s.%(ext)s"]));
    }

    #[test]
    fn mp3_default() {
        let c = build_cmd("yt", "U", &cfg(Mode::Mp3), false);
        assert_eq!(c[0], "yt");
        assert_eq!(c.last().unwrap(), "U");
        assert!(has(
            &c,
            &["-x", "--audio-format", "mp3", "--audio-quality", "0"]
        ));
        assert!(has(&c, &["-o", "%(title)s.%(ext)s"]));
        assert!(has(&c, &["--no-playlist"]));
        assert!(has(&c, &["--download-archive", "A.txt"]));
    }
    #[test]
    fn cover_art_flag() {
        let count = |c: &[String]| c.iter().filter(|x| *x == "--embed-thumbnail").count();
        let mut g = cfg(Mode::Mp3);
        assert_eq!(count(&build_cmd("yt", "U", &g, false)), 1);
        assert_eq!(count(&build_cmd("yt", "U", &cfg(Mode::Mp4), false)), 1);
        g.opts.extras = true;
        g.opts.cover = false;
        assert_eq!(count(&build_cmd("yt", "U", &g, false)), 0);
    }
    #[test]
    fn mp4_quality() {
        let mut g = cfg(Mode::Mp4);
        g.quality = "720".into();
        let c = build_cmd("yt", "U", &g, false);
        assert!(has(
            &c,
            &[
                "-f",
                "bv*[height<=720]+ba/b[height<=720]",
                "-S",
                "ext:mp4:m4a"
            ]
        ));
        g.quality.clear();
        assert!(has(&build_cmd("yt", "U", &g, false), &["-f", "bv*+ba/b"]));
    }
    #[test]
    fn gif_trim_chapters_sort() {
        let mut g = cfg(Mode::Gif);
        g.opts.trim = "1:05-2:30".into();
        g.opts.chapters = true;
        g.opts.sort = "format".into();
        let c = build_cmd("yt", "U", &g, false);
        assert!(has(&c, &["--recode-video", "gif"]));
        assert!(has(
            &c,
            &[
                "--download-sections",
                "*1:05-2:30",
                "--force-keyframes-at-cuts"
            ]
        ));
        assert!(has(
            &c,
            &[
                "-o",
                "chapter:GIF/%(title)s - %(section_number)02d %(section_title)s.%(ext)s"
            ]
        ));
        assert!(has(&c, &["-o", "GIF/%(title)s.%(ext)s"]));
    }
    #[test]
    fn naming_split_and_safe() {
        let mut g = cfg(Mode::Mp3);
        g.opts.naming = "artist_song".into();
        let c = build_cmd("yt", "U", &g, false);
        assert!(has(
            &c,
            &[
                "--replace-in-metadata",
                "title",
                CLEAN_TITLE,
                "",
                "--parse-metadata",
                SPLIT_TITLE
            ]
        ));
        g.opts.naming = "safe".into();
        let c = build_cmd("yt", "U", &g, false);
        assert!(has(&c, &["--restrict-filenames"]));
        assert!(!has(&c, &["--parse-metadata"]));
    }
    #[test]
    fn dedupe_force_and_items() {
        let mut g = cfg(Mode::Mp3);
        g.items.insert("U".into(), "1,3".into());
        assert!(!has(
            &build_cmd("yt", "U", &g, true),
            &["--download-archive"]
        ));
        assert!(has(
            &build_cmd("yt", "U", &g, true),
            &["--playlist-items", "1,3"]
        ));
    }
    #[test]
    fn subs_audio_lang_and_continue() {
        let mut g = cfg(Mode::Mp4);
        g.opts.extras = true;
        g.opts.subs.lang = "id".into();
        g.opts.subs.audio = "es".into();
        let c = build_cmd("yt", "U", &g, false);
        assert!(has(&c, &["--continue"]));
        assert!(has(&c, &["-S", "lang:es,ext:mp4:m4a"]));
        let last = c.iter().rposition(|x| x == "--sub-langs").unwrap();
        assert_eq!(c[last + 1], "id.*");
        let mut a = cfg(Mode::Mp3);
        a.opts.subs = g.opts.subs.clone();
        let c = build_cmd("yt", "U", &a, false);
        assert!(has(&c, &["-S", "lang:es"]) && !has(&c, &["--write-subs"]));
    }
    #[test]
    fn fragment_threads_follow_parallel() {
        for (p, n) in [(0, "8"), (1, "8"), (2, "6"), (3, "4"), (6, "2"), (20, "2")] {
            let mut k = cfg(Mode::Mp3);
            k.opts.parallel = p;
            let c = build_cmd("yt-dlp", "u", &k, false);
            assert!(has(&c, &["-N", n]), "parallel {p}");
            assert!(has(&c, &["--http-chunk-size", "10M"]));
            assert!(!c.iter().any(|a| a == "--no-part"));
        }
    }

    #[test]
    fn utf8_flag_and_bad_trim_dropped() {
        let mut g = cfg(Mode::Mp3);
        g.opts.trim = "oops".into();
        let c = build_cmd("yt", "U", &g, false);
        assert!(has(&c, &["--encoding", "utf-8"]) && !has(&c, &["--download-sections"]));
    }
    #[test]
    fn trim_check() {
        for ok in ["1:05-2:30", "10-inf", "0:00:05.5-1:00"] {
            assert!(trim_ok(ok), "{ok}");
        }
        for bad in ["", "5", "-5", "a-b", "1:2:3:4-5", "inf-5", "1-2-3"] {
            assert!(!trim_ok(bad), "{bad}");
        }
    }
    #[test]
    fn dup_keys() {
        let k = dup_key("https://youtu.be/abc123");
        assert_eq!(k, "yt:abc123");
        assert_eq!(dup_key("https://www.youtube.com/watch?v=abc123&t=5s"), k);
        assert_eq!(dup_key("https://m.youtube.com/shorts/abc123"), k);
        assert_eq!(dup_key("https://x.com/a"), "https://x.com/a");
        assert_ne!(dup_key("https://youtube.com/watch?v=abc123&list=PL1"), k);
    }
    #[test]
    fn playlist_detect() {
        assert!(is_playlist("https://x/watch?v=1&list=2"));
        assert!(is_playlist("https://x/playlist?x"));
        assert!(!is_playlist("https://x/watch?v=1"));
        assert!(!is_playlist("https://www.youtube.com/watch?v=cGqZB0vT-Fk&list=RDcGqZB0vT-Fk&start_radio=1"));
        assert!(is_playlist("https://x/playlist?list=RD1"));
    }
}
