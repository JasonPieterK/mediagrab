//! Read and write music tags with the ffmpeg that ships next to yt-dlp.
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tags {
    pub title: String,
    pub artist: String,
    pub album: String,
}

/// Cover art can be embedded in these containers.
pub fn cover_ok(path: &str) -> bool {
    let ext = path.rsplit('.').next().unwrap_or("").to_lowercase();
    ["mp3", "m4a", "flac"].contains(&ext.as_str())
}

/// Next to yt-dlp first, then PATH.
pub fn find_ffmpeg(ytdlp: &str) -> Option<PathBuf> {
    let name = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
    let beside = Path::new(ytdlp).parent().map(|d| d.join(name));
    let on_path = std::env::var_os("PATH")
        .into_iter()
        .flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
        .map(|d| d.join(name));
    beside.into_iter().chain(on_path).find(|p| p.is_file())
}

fn cmd(prog: &Path) -> Command {
    let mut c = Command::new(prog);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
    c
}

/// ffmetadata text: `key=value` lines, `\` escapes the next character.
pub fn parse_ffmetadata(text: &str) -> Tags {
    let mut t = Tags::default();
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        let mut val = String::new();
        let mut it = v.chars();
        while let Some(c) = it.next() {
            val.push(if c == '\\' { it.next().unwrap_or('\\') } else { c });
        }
        match k.to_lowercase().as_str() {
            "title" => t.title = val,
            "artist" => t.artist = val,
            "album" => t.album = val,
            _ => {}
        }
    }
    t
}

pub fn read_tags(ffmpeg: &Path, file: &Path) -> Tags {
    cmd(ffmpeg)
        .args(["-v", "error", "-i"])
        .arg(file)
        .args(["-f", "ffmetadata", "-"])
        .output()
        .map(|o| parse_ffmetadata(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or_default()
}

/// Copy streams, set the tags, optionally swap in a cover image. An empty value removes the tag.
pub fn write_args(input: &str, out: &str, t: &Tags, cover: Option<&str>) -> Vec<String> {
    let mut a: Vec<String> = ["-y", "-v", "error", "-i", input].map(String::from).into();
    if let Some(c) = cover {
        a.extend(["-i", c, "-map", "0:a", "-map", "1:v", "-disposition:v:0", "attached_pic"].map(String::from));
    } else {
        a.extend(["-map", "0"].map(String::from));
    }
    a.extend(["-c", "copy", "-id3v2_version", "3"].map(String::from));
    for (k, v) in [("title", &t.title), ("artist", &t.artist), ("album", &t.album)] {
        a.extend(["-metadata".into(), format!("{k}={v}")]);
    }
    a.push(out.into());
    a
}

/// Writes to a temp file next to `file`, then replaces `file`.
pub fn write_tags(ffmpeg: &Path, file: &Path, t: &Tags, cover: Option<&str>) -> Result<(), String> {
    let name = file.to_string_lossy();
    let tmp = tmp_path(file);
    let tmp = tmp.to_string_lossy().into_owned();
    let cover = cover.filter(|_| cover_ok(&name));
    let out = cmd(ffmpeg)
        .args(write_args(&name, &tmp, t, cover))
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        let _ = std::fs::remove_file(&tmp);
        return Err(String::from_utf8_lossy(&out.stderr).lines().last().unwrap_or("ffmpeg failed").into());
    }
    std::fs::rename(&tmp, file).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
}

/// "a.tagtmp.mp3" beside "a.mp3". Only the file name changes, so dotted folders are safe.
fn tmp_path(file: &Path) -> PathBuf {
    let stem = file.file_stem().unwrap_or_default().to_string_lossy();
    let ext = file.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    file.with_file_name(format!("{stem}.tagtmp{ext}"))
}

/// Windows picker for a cover image. Blocks until closed. None if cancelled or not Windows.
pub fn pick_image() -> Option<String> {
    #[cfg(windows)]
    {
        let script = "Add-Type -AssemblyName System.Windows.Forms;$d=New-Object System.Windows.Forms.OpenFileDialog;$d.Filter='Images|*.jpg;*.jpeg;*.png';if($d.ShowDialog() -eq 'OK'){$d.FileName}";
        let out = cmd(Path::new("powershell"))
            .args(["-NoProfile", "-STA", "-Command", script])
            .output()
            .ok()?;
        let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!p.is_empty()).then_some(p)
    }
    #[cfg(not(windows))]
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_unescapes() {
        let t = parse_ffmetadata(";FFMETADATA1\nTITLE=A\\=B\nartist=Me\nencoder=x\n");
        assert_eq!((t.title.as_str(), t.artist.as_str(), t.album.as_str()), ("A=B", "Me", ""));
    }
    #[test]
    fn args_cover_and_plain() {
        let t = Tags { title: "T".into(), artist: "A".into(), album: String::new() };
        let a = write_args("in.mp3", "out.mp3", &t, None);
        assert!(a.windows(2).any(|w| w == ["-map", "0"]));
        assert!(a.contains(&"album=".to_string()) && a.last().unwrap() == "out.mp3");
        let c = write_args("in.mp3", "out.mp3", &t, Some("c.jpg"));
        assert!(c.windows(2).any(|w| w == ["-map", "1:v"]) && c.contains(&"attached_pic".to_string()));
    }
    #[test]
    fn temp_name_keeps_folder_and_ext() {
        assert_eq!(tmp_path(Path::new("C:/my.dir/song")), Path::new("C:/my.dir/song.tagtmp"));
        assert_eq!(tmp_path(Path::new("C:/my.dir/a.b.mp3")), Path::new("C:/my.dir/a.b.tagtmp.mp3"));
    }
    #[test]
    fn cover_only_for_supported() {
        assert!(cover_ok("a.MP3") && cover_ok("a.flac") && !cover_ok("a.opus") && !cover_ok("a.wav"));
    }
}
