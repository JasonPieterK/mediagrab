//! Synced lyrics from lrclib.net, saved as .lrc files.
use std::path::Path;

/// Remove (..) and [..] parts from a title.
pub fn clean_title(title: &str) -> String {
    let (mut out, mut depth) = (String::new(), 0u32);
    for c in title.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Save lyrics next to the file as .lrc. True on success.
pub fn fetch_lyrics(title: &str, path: &Path) -> bool {
    let get = || -> Option<String> {
        let mut res = ureq::get("https://lrclib.net/api/search")
            .header("User-Agent", "mediagrab")
            .query("q", clean_title(title))
            .call()
            .ok()?;
        let text = res.body_mut().read_to_string().ok()?;
        let list: serde_json::Value = serde_json::from_str(&text).ok()?;
        list.as_array()?.iter().find_map(|r| {
            ["syncedLyrics", "plainLyrics"]
                .iter()
                .find_map(|k| r[*k].as_str().filter(|s| !s.is_empty()))
                .map(String::from)
        })
    };
    match get() {
        Some(text) => std::fs::write(path.with_extension("lrc"), text).is_ok(),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_title() {
        assert_eq!(clean_title("Song (Official Video) [HD] x"), "Song x");
        assert_eq!(clean_title("Plain"), "Plain");
    }
}
