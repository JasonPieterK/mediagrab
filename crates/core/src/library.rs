//! Library helpers: history filter, duplicate check, subfolder sort and file name templates. No I/O.
use crate::cmd::Mode;
use crate::store::{day_string, Entry};

/// Indexes into `h` that match. `fmt`: "" all, "OTHER" not MP3/MP4/FLAC, else the upper case format. `days` 0 = all.
pub fn filter_history(h: &[Entry], q: &str, fmt: &str, days: u32, today: i64) -> Vec<usize> {
    let q = q.trim().to_lowercase();
    let cutoff = day_string(today - i64::from(days.max(1)) + 1); // today counts as day 1
    (0..h.len())
        .filter(|&i| {
            let e = &h[i];
            let f = e.fmt.to_uppercase();
            let fmt_ok = match fmt {
                "" => true,
                "OTHER" => !["MP3", "MP4", "FLAC"].contains(&f.as_str()),
                _ => f == fmt,
            };
            fmt_ok
                && (days == 0 || e.date.as_str() >= cutoff.as_str())
                && (q.is_empty() || e.title.to_lowercase().contains(&q))
        })
        .collect()
}

/// YouTube video id, or the trimmed url when it has none.
fn key(url: &str) -> String {
    let u = url.trim();
    let id = |s: &str| s.split(['&', '?', '/', '#']).next().unwrap_or("").to_string();
    if u.contains("youtu") {
        for p in ["youtu.be/", "/shorts/", "/embed/"] {
            if let Some(r) = u.split(p).nth(1).map(id).filter(|i| !i.is_empty()) {
                return r;
            }
        }
        if let Some(r) = u.split(['?', '&']).find_map(|kv| kv.strip_prefix("v=")).map(id).filter(|i| !i.is_empty()) {
            return r;
        }
    }
    u.trim_end_matches('/').to_string()
}

/// Index of the history entry for the same link or video id.
pub fn find_dup(h: &[Entry], url: &str) -> Option<usize> {
    let k = key(url);
    if k.is_empty() {
        return None;
    }
    h.iter().position(|e| key(&e.url) == k)
}

pub fn mode_from_str(s: &str) -> Option<Mode> {
    let s = s.to_lowercase();
    [Mode::Mp3, Mode::M4a, Mode::Flac, Mode::Wav, Mode::Opus, Mode::Mp4, Mode::Gif]
        .into_iter()
        .find(|m| m.as_str() == s)
}

/// yt-dlp subfolder prefix for the "Sort into subfolders" choice. Month is the download month.
pub fn sort_prefix(sort: &str, mode: Mode) -> String {
    match sort {
        "channel" => "%(channel,uploader|Unknown)s/".into(),
        "format" => format!("{}/", mode.as_str().to_uppercase()),
        "month" => "%(epoch>%Y-%m)s/".into(),
        _ => String::new(),
    }
}

// (token, yt-dlp field, preview sample)
const TOKENS: [(&str, &str, &str); 5] = [
    ("channel", "%(channel,uploader|Unknown)s", "Sample Channel"),
    ("title", "%(title)s", "Song Title"),
    ("date", "%(upload_date>%Y-%m-%d|Unknown)s", "2025-01-31"),
    ("id", "%(id)s", "abc123XYZ"),
    ("ext", "%(ext)s", "mp3"),
];

enum Part {
    Lit(String),
    Tok(usize),
}

fn parse(p: &str) -> Result<Vec<Part>, String> {
    let mut parts = Vec::new();
    let mut lit = String::new();
    let mut chars = p.trim().chars();
    while let Some(c) = chars.next() {
        match c {
            '{' => {
                let mut name = String::new();
                loop {
                    match chars.next() {
                        Some('}') => break,
                        Some(c) => name.push(c),
                        None => return Err("Missing }".into()),
                    }
                }
                let i = TOKENS
                    .iter()
                    .position(|t| t.0 == name)
                    .ok_or_else(|| format!("Unknown token {{{name}}}"))?;
                if !lit.is_empty() {
                    parts.push(Part::Lit(std::mem::take(&mut lit)));
                }
                parts.push(Part::Tok(i));
            }
            '}' => return Err("Unmatched }".into()),
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => {
                return Err(format!("Not allowed in a file name: {c}"))
            }
            c if c.is_control() => return Err("Control characters are not allowed".into()),
            c => lit.push(c),
        }
    }
    if !lit.is_empty() {
        parts.push(Part::Lit(lit));
    }
    // Without {title} or {id}, files would overwrite each other.
    if !parts.iter().any(|x| matches!(x, Part::Tok(1) | Part::Tok(3))) {
        return Err("Use {title} or {id} in the pattern".into());
    }
    Ok(parts)
}

fn render(p: &str, lit: impl Fn(&str) -> String, tok: impl Fn(usize) -> &'static str, ext: &str) -> Result<String, String> {
    let parts = parse(p)?;
    let mut s: String = parts
        .iter()
        .map(|x| match x {
            Part::Lit(l) => lit(l),
            Part::Tok(i) => tok(*i).into(),
        })
        .collect();
    if !parts.iter().any(|x| matches!(x, Part::Tok(4))) {
        s.push_str(ext);
    }
    Ok(s)
}

/// Checked pattern to a yt-dlp output name. Adds `.%(ext)s` unless the pattern has {ext}.
pub fn file_template(p: &str) -> Result<String, String> {
    render(p, |l| l.replace('%', "%%"), |i| TOKENS[i].1, ".%(ext)s")
}

/// File name the pattern gives for a sample download.
pub fn template_preview(p: &str) -> Result<String, String> {
    render(p, str::to_string, |i| TOKENS[i].2, ".mp3")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(url: &str, title: &str, fmt: &str, date: &str) -> Entry {
        Entry {
            url: url.into(),
            title: title.into(),
            fmt: fmt.into(),
            date: date.into(),
            ..Default::default()
        }
    }
    fn hist() -> Vec<Entry> {
        vec![
            e("https://www.youtube.com/watch?v=aaa", "Blue Song", "MP3", "2024-03-10"),
            e("https://youtu.be/bbb", "Red Film", "MP4", "2024-03-01"),
            e("https://x.com/p", "Green Loop", "GIF", "2024-01-01"),
        ]
    }
    // 2024-03-12
    const T: i64 = 19794;

    #[test]
    fn filters() {
        let h = hist();
        assert_eq!(day_string(T), "2024-03-12");
        assert_eq!(filter_history(&h, "", "", 0, T), vec![0, 1, 2]);
        assert_eq!(filter_history(&h, " BLUE ", "", 0, T), vec![0]);
        assert_eq!(filter_history(&h, "", "MP4", 0, T), vec![1]);
        assert_eq!(filter_history(&h, "", "OTHER", 0, T), vec![2]);
        assert_eq!(filter_history(&h, "", "", 7, T), vec![0]);
        // 7 days = today and the 6 days before it: 03-06 stays, 03-05 goes.
        let h2 = vec![e("a", "x", "MP3", "2024-03-06"), e("b", "y", "MP3", "2024-03-05")];
        assert_eq!(filter_history(&h2, "", "", 7, T), vec![0]);
        assert_eq!(filter_history(&h2, "", "", 1, T), Vec::<usize>::new());
        assert_eq!(filter_history(&h, "", "", 30, T), vec![0, 1]);
        assert_eq!(filter_history(&h, "red", "MP3", 0, T), Vec::<usize>::new());
    }
    #[test]
    fn dup_by_id_or_url() {
        let h = hist();
        assert_eq!(find_dup(&h, "https://youtu.be/aaa?t=5"), Some(0));
        assert_eq!(find_dup(&h, "https://www.youtube.com/watch?v=bbb&list=x"), Some(1));
        assert_eq!(find_dup(&h, "https://x.com/p/"), Some(2));
        assert_eq!(find_dup(&h, "https://youtu.be/zzz"), None);
        // An empty id is not a shared key.
        let h = vec![e("https://youtu.be/", "a", "MP3", ""), e("https://youtu.be/?x=1", "b", "MP3", "")];
        assert_eq!(find_dup(&h, "https://youtu.be/"), Some(0));
        assert_eq!(find_dup(&h, "https://www.youtube.com/watch?v="), None);
        assert_eq!(find_dup(&h, ""), None);
    }
    #[test]
    fn prefix() {
        assert_eq!(sort_prefix("", Mode::Mp3), "");
        assert_eq!(sort_prefix("format", Mode::Flac), "FLAC/");
        assert_eq!(sort_prefix("channel", Mode::Mp3), "%(channel,uploader|Unknown)s/");
        assert_eq!(sort_prefix("month", Mode::Mp3), "%(epoch>%Y-%m)s/");
        assert_eq!(sort_prefix("bogus", Mode::Mp3), "");
    }
    #[test]
    fn template_maps_tokens() {
        assert_eq!(
            file_template("{channel} - {title}").unwrap(),
            "%(channel,uploader|Unknown)s - %(title)s.%(ext)s"
        );
        assert_eq!(file_template("{id}.{ext}").unwrap(), "%(id)s.%(ext)s");
        assert_eq!(file_template("100% {title}").unwrap(), "100%% %(title)s.%(ext)s");
    }
    #[test]
    fn template_rejects() {
        for bad in ["", "{title", "title}", "{nope} {title}", "a/{title}", "{title}\\x", "{title}:", "plain"] {
            assert!(file_template(bad).is_err(), "{bad}");
        }
    }
    #[test]
    fn preview_uses_sample() {
        assert_eq!(
            template_preview("{channel} - {title}").unwrap(),
            "Sample Channel - Song Title.mp3"
        );
        assert_eq!(template_preview("{date} {id}.{ext}").unwrap(), "2025-01-31 abc123XYZ.mp3");
    }
}
