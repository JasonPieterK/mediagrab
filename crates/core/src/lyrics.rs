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

/// A search result fits when the track name matches either way, or the length is within 3 s.
pub fn fits(query: &str, track: &str, secs: Option<f64>, want: Option<f64>) -> bool {
    let (q, t) = (query.to_lowercase(), track.trim().to_lowercase());
    let named = !t.is_empty() && (q.contains(&t) || t.contains(&q));
    let timed = matches!((secs, want), (Some(a), Some(b)) if (a - b).abs() <= 3.0);
    named || timed
}

/// Save lyrics next to the file as .lrc. True on success.
pub fn fetch_lyrics(title: &str, path: &Path) -> bool {
    let q = clean_title(title);
    if q.is_empty() {
        return false;
    }
    let get = || -> Option<String> {
        let mut res = crate::update::agent(std::time::Duration::from_secs(30))
            .get("https://lrclib.net/api/search")
            .header("User-Agent", "mediagrab")
            .query("q", &q)
            .call()
            .ok()?;
        let text = res.body_mut().read_to_string().ok()?;
        let list: serde_json::Value = serde_json::from_str(&text).ok()?;
        list.as_array()?
            .iter()
            .filter(|r| fits(&q, r["trackName"].as_str().unwrap_or(""), r["duration"].as_f64(), None))
            .find_map(|r| {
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
        assert!(!fetch_lyrics("(only) [tags]", Path::new("x.mp3")));
    }

    #[test]
    fn result_fits() {
        assert!(fits("Artist - Song", "song", None, None));
        assert!(fits("song", "Song (Live)", None, None));
        assert!(!fits("song", "Other", Some(200.0), None));
        assert!(fits("song", "Other", Some(200.0), Some(202.5)));
        assert!(!fits("song", "", Some(200.0), Some(210.0)));
    }
}
