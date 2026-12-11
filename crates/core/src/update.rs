//! App self-update from GitHub releases. The installer runs only after a SHA256 match.
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const API: &str = "https://api.github.com/repos/JasonPieterK/mediagrab/releases/latest";
const UA: &str = "MediaGrab-updater";
const EXE: &str = "MediaGrab-Setup.exe";

/// A release that is newer than the running app.
pub struct Release {
    pub version: String,
    pub exe_url: String,
    pub sha_url: String,
}

/// HTTP client: `total` caps the whole call; a read that stalls 30 s fails.
pub fn agent(total: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(total))
        .timeout_per_read(Some(Duration::from_secs(30)))
        .build()
        .into()
}

/// Readable text for common HTTP errors.
pub fn err_text(e: ureq::Error) -> String {
    match e {
        ureq::Error::StatusCode(403 | 429) => "GitHub rate limit reached. Try again in an hour.".into(),
        ureq::Error::StatusCode(404) => "Release not found (404).".into(),
        ureq::Error::Timeout(_) => "The server did not answer in time.".into(),
        e => e.to_string(),
    }
}

fn get_text(url: &str) -> Result<String, String> {
    agent(Duration::from_secs(30))
        .get(url)
        .header("User-Agent", UA)
        .call()
        .map_err(err_text)?
        .body_mut()
        .read_to_string()
        .map_err(err_text)
}

fn triple(v: &str) -> (u64, u64, u64) {
    let mut p = v
        .trim()
        .trim_start_matches('v')
        .split(['.', '-', '+'])
        .map(|x| x.parse().unwrap_or(0));
    (
        p.next().unwrap_or(0),
        p.next().unwrap_or(0),
        p.next().unwrap_or(0),
    )
}

/// True when `latest` is a higher semver triple than `current`.
pub fn is_newer(latest: &str, current: &str) -> bool {
    triple(latest) > triple(current)
}

/// One version section of CHANGELOG.md.
#[derive(Debug, PartialEq)]
pub struct Section {
    pub date: Option<String>,
    /// (fixed, text). Bullets before any `### ` subheading count as New.
    pub items: Vec<(bool, String)>,
}

/// The `## {version}` or `## {version} - date` section. `None` when missing or without bullets.
pub fn changelog_section(text: &str, version: &str) -> Option<Section> {
    let mut lines = text.lines();
    let date = lines.find_map(|l| {
        let rest = l.trim().strip_prefix("## ")?.strip_prefix(version)?;
        if rest.is_empty() {
            return Some(None);
        }
        let d = rest.strip_prefix(" - ")?.trim();
        Some((!d.is_empty()).then(|| d.to_string()))
    })?;
    let mut fixed = false;
    let mut items = Vec::new();
    for l in lines.take_while(|l| !l.starts_with("## ")) {
        let l = l.trim();
        if let Some(h) = l.strip_prefix("### ") {
            fixed = h.trim().eq_ignore_ascii_case("fixed");
        } else if let Some(b) = l.strip_prefix("- ") {
            items.push((fixed, b.trim().to_string()));
        }
    }
    (!items.is_empty()).then_some(Section { date, items })
}
/// "2026-12-11" to "Dec 11, 2026". Other text comes back unchanged.
pub fn fmt_date(d: &str) -> String {
    const M: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let p: Vec<&str> = d.split('-').collect();
    match (p.as_slice(), p.get(1).and_then(|m| m.parse::<usize>().ok()), p.get(2).and_then(|x| x.parse::<u32>().ok())) {
        ([y, _, _], Some(m @ 1..=12), Some(day)) => format!("{} {day}, {y}", M[m - 1]),
        _ => d.to_string(),
    }
}

/// Show "What's new" after an upgrade. No seen version and no history means a fresh install.
pub fn should_show_whats_new(seen: Option<&str>, current: &str, has_history: bool) -> bool {
    match seen {
        None => has_history,
        Some(s) => is_newer(current, s),
    }
}

/// Ask GitHub for the latest release. `Ok(None)` when there is no newer one.
pub fn check(current: &str) -> Result<Option<Release>, String> {
    latest().map(|r| is_newer(&r.version, current).then_some(r))
}

/// The latest release, with no version compare.
pub fn latest() -> Result<Release, String> {
    let text = get_text(API)?;
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let tag = v["tag_name"].as_str().ok_or("No tag in release")?;
    let url = |name: &str| {
        v["assets"].as_array().and_then(|a| {
            a.iter()
                .find(|x| x["name"] == name)
                .and_then(|x| x["browser_download_url"].as_str().map(String::from))
        })
    };
    Ok(Release {
        version: tag.trim_start_matches('v').into(),
        exe_url: url(EXE).ok_or("Release has no installer")?,
        sha_url: url(&format!("{EXE}.sha256")).ok_or("Release has no checksum")?,
    })
}

/// Download the installer to %TEMP% and verify it. `progress` gets percent 0..=100.
/// Returns the path only when the SHA256 matches.
pub fn download(r: &Release, progress: impl Fn(u32)) -> Result<PathBuf, String> {
    let want = get_text(&r.sha_url)?;
    let want = want.split_whitespace().next().unwrap_or("").to_lowercase();
    let (mut buf, mut chunk, mut hash) = (Vec::new(), [0u8; 64 * 1024], Sha256::new());
    let (mut total, mut last, mut tries) = (0u64, 0, 0);
    // A slow CDN link can stall or drop. Resume with a Range request, up to 8 times in a row.
    loop {
        let mut req = agent(Duration::from_secs(30 * 60)).get(&r.exe_url).header("User-Agent", UA);
        if !buf.is_empty() {
            req = req.header("Range", format!("bytes={}-", buf.len()));
        }
        let step = (|| -> Result<bool, String> {
            let mut res = req.call().map_err(err_text)?;
            if !buf.is_empty() && res.status() != 206 {
                return Err("Server cannot resume the download.".into());
            }
            if total == 0 {
                total = res.body().content_length().unwrap_or(0);
            }
            let mut rd = res.body_mut().with_config().limit(500 * 1024 * 1024).reader();
            loop {
                let n = rd.read(&mut chunk).map_err(|e| e.to_string())?;
                if n == 0 {
                    return Ok(true);
                }
                tries = 0;
                hash.update(&chunk[..n]);
                buf.extend_from_slice(&chunk[..n]);
                let pct = (buf.len() as u64 * 100).checked_div(total).unwrap_or(0) as u32;
                if pct != last {
                    last = pct;
                    progress(pct);
                }
            }
        })();
        match step {
            Ok(_) if total == 0 || buf.len() as u64 >= total => break,
            Ok(_) | Err(_) if tries < 8 => {
                tries += 1;
                std::thread::sleep(Duration::from_secs(2));
            }
            Ok(_) => return Err("Download ended early. Try again.".into()),
            Err(e) => return Err(e),
        }
    }
    let got: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if want.len() != 64 || got != want {
        return Err("Checksum does not match. Update stopped.".into());
    }
    let tmp = std::env::temp_dir();
    // Old installers from earlier runs. One still open fails to delete; that is fine.
    for e in std::fs::read_dir(&tmp).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if n.starts_with("MediaGrab-Setup-") && n.ends_with(".exe") {
            let _ = std::fs::remove_file(e.path());
        }
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let p = tmp.join(format!("MediaGrab-Setup-{}-{nanos}.exe", std::process::id()));
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&p)
        .map_err(|e| e.to_string())?;
    std::io::Write::write_all(&mut f, &buf).map_err(|e| e.to_string())?;
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changelog_section_reads_bullets() {
        let t = "# Log\n\n## 0.2.1\n- a\n- b\n\n## 0.2.0\n- c\n";
        let s = changelog_section(t, "0.2.1").unwrap();
        assert_eq!(s.date, None);
        assert_eq!(s.items, vec![(false, "a".into()), (false, "b".into())]);
        assert_eq!(changelog_section(t, "0.2.0").unwrap().items, vec![(false, "c".into())]);
        assert_eq!(changelog_section(t, "0.2"), None);
        assert_eq!(changelog_section("## 0.3.0\n", "0.3.0"), None);
    }

    #[test]
    fn changelog_section_dated_and_grouped() {
        let t = "## 0.2.10 - 2026-12-12\n- x\n## 0.2.1 - 2026-12-11\n- pre\n### New\n- n\n### Fixed\n- f\n\n## 0.2.0\n- c\n";
        let s = changelog_section(t, "0.2.1").unwrap();
        assert_eq!(s.date.as_deref(), Some("2026-12-11"));
        assert_eq!(
            s.items,
            vec![(false, "pre".into()), (false, "n".into()), (true, "f".into())]
        );
        assert_eq!(changelog_section(t, "0.2.10").unwrap().date.as_deref(), Some("2026-12-12"));
        assert_eq!(fmt_date("2026-12-01"), "Dec 1, 2026");
        assert_eq!(fmt_date("soon"), "soon");
    }
    #[test]
    fn whats_new_rules() {
        assert!(!should_show_whats_new(None, "0.2.1", false));
        assert!(should_show_whats_new(None, "0.2.1", true));
        assert!(should_show_whats_new(Some("0.2.0"), "0.2.1", false));
        assert!(!should_show_whats_new(Some("0.2.1"), "0.2.1", true));
        assert!(!should_show_whats_new(Some("0.3.0"), "0.2.1", true));
    }

    #[test]
    fn compares_versions() {
        assert!(is_newer("v0.2.0", "0.1.0"));
        assert!(is_newer("0.1.10", "0.1.9"));
        assert!(is_newer("1.0.0", "0.99.99"));
        assert!(!is_newer("v0.1.0", "0.1.0"));
        assert!(!is_newer("0.0.9", "0.1.0"));
    }
}
