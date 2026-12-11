//! Subtitle and audio-language options as yt-dlp arguments, plus the ffmpeg burn-in step.
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::{Command, Stdio};

/// Subtitle choices: none, auto, then language codes. Index order matches the UI.
pub const SUB_LANGS: [&str; 10] = ["", "auto", "en", "id", "es", "fr", "de", "ja", "ko", "zh"];
/// Audio language choices: default, then language codes.
pub const AUDIO_LANGS: [&str; 9] = ["", "en", "id", "es", "fr", "de", "ja", "ko", "zh"];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SubOpts {
    /// "" none, "auto" auto captions, or a code from `SUB_LANGS`.
    pub lang: String,
    /// Burn into the picture (MP4) instead of saving a .srt.
    pub burn: bool,
    /// Preferred audio language, "" = default.
    pub audio: String,
}

/// Subtitle flags. Only MP4 gets them. Burn-in embeds first; `burn_in` draws it after the download.
pub fn sub_args(s: &SubOpts, mp4: bool) -> Vec<String> {
    if !mp4 || s.lang.is_empty() {
        return vec![];
    }
    let auto = s.lang == "auto";
    let lang = if !auto {
        s.lang.as_str()
    } else if s.audio.is_empty() {
        "en"
    } else {
        s.audio.as_str()
    };
    let mut a: Vec<String> = ["--write-subs", "--sub-langs"].map(String::from).into();
    a.push(format!("{lang}.*"));
    a.extend(["--convert-subs", "srt"].map(String::from));
    if auto {
        a.push("--write-auto-subs".into());
    }
    a.push(
        if s.burn {
            "--embed-subs"
        } else {
            "--no-embed-subs"
        }
        .into(),
    );
    a
}

/// yt-dlp `-S` value: language first when one is set.
pub fn sort_key(audio: &str, base: &str) -> String {
    match (audio.is_empty(), base.is_empty()) {
        (true, _) => base.into(),
        (false, true) => format!("lang:{audio}"),
        (false, false) => format!("lang:{audio},{base}"),
    }
}

fn esc(s: &str, chars: &str) -> String {
    s.chars().fold(String::new(), |mut o, c| {
        if chars.contains(c) {
            o.push('\\');
        }
        o.push(c);
        o
    })
}

/// ffmpeg `subtitles=` filter that reads the first subtitle stream of `path` itself.
pub fn burn_filter(path: &str) -> String {
    let p = esc(&path.replace('\\', "/"), ":'");
    format!("subtitles={}:si=0", esc(&p, "\\'[],;"))
}

pub fn burn_args(input: &str, output: &str) -> Vec<String> {
    let f = burn_filter(input);
    [
        "-y", "-i", input, "-vf", &f, "-map", "0:v:0", "-map", "0:a?", "-c:a", "copy", "-c:v",
        "libx264", "-crf", "20", "-preset", "veryfast", "-sn", output,
    ]
    .map(String::from)
    .into()
}

/// ffmpeg next to yt-dlp, else the one on PATH.
fn ffmpeg(ytdlp: &str) -> String {
    let name = if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };
    Path::new(ytdlp)
        .parent()
        .map(|d| d.join(name))
        .filter(|p| p.is_file())
        .map_or_else(|| name.into(), |p| p.display().to_string())
}

/// Burn the embedded subtitles of `path` into the video. False leaves the file as it was.
pub fn burn_in(ytdlp: &str, path: &str) -> bool {
    let tmp = format!("{path}.burn.mp4");
    let mut c = Command::new(ffmpeg(ytdlp));
    c.args(burn_args(path, &tmp))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
    let ok = c.status().is_ok_and(|s| s.success());
    if ok && std::fs::rename(&tmp, path).is_ok() {
        return true;
    }
    let _ = std::fs::remove_file(&tmp);
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    fn so(lang: &str, burn: bool, audio: &str) -> SubOpts {
        SubOpts {
            lang: lang.into(),
            burn,
            audio: audio.into(),
        }
    }
    #[test]
    fn none_and_audio_only_modes() {
        assert!(sub_args(&so("", false, ""), true).is_empty());
        assert!(sub_args(&so("en", false, ""), false).is_empty());
    }
    #[test]
    fn save_srt() {
        let a = sub_args(&so("id", false, ""), true);
        assert_eq!(
            a,
            [
                "--write-subs",
                "--sub-langs",
                "id.*",
                "--convert-subs",
                "srt",
                "--no-embed-subs"
            ]
        );
    }
    #[test]
    fn burn_and_auto() {
        let a = sub_args(&so("es", true, ""), true);
        assert!(a.contains(&"--embed-subs".to_string()));
        let a = sub_args(&so("auto", false, "ja"), true);
        assert!(a.contains(&"ja.*".to_string()) && a.contains(&"--write-auto-subs".to_string()));
        assert!(sub_args(&so("auto", false, ""), true).contains(&"en.*".to_string()));
    }
    #[test]
    fn sort() {
        assert_eq!(sort_key("", "ext:mp4:m4a"), "ext:mp4:m4a");
        assert_eq!(sort_key("es", "ext:mp4:m4a"), "lang:es,ext:mp4:m4a");
        assert_eq!(sort_key("es", ""), "lang:es");
    }
    #[test]
    fn filter_escapes_drive_colon() {
        assert_eq!(burn_filter(r"C:\a\b.mp4"), r"subtitles=C\\:/a/b.mp4:si=0");
        assert_eq!(burn_filter("a'b.mp4"), r"subtitles=a\\\'b.mp4:si=0");
    }
}
