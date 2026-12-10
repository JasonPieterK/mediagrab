//! App self-update from GitHub releases. The installer runs only after a SHA256 match.
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::PathBuf;

const API: &str = "https://api.github.com/repos/JasonPieterK/mediagrab/releases/latest";
const UA: &str = "MediaGrab-updater";
const EXE: &str = "MediaGrab-Setup.exe";

/// A release that is newer than the running app.
pub struct Release {
    pub version: String,
    pub exe_url: String,
    pub sha_url: String,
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

/// Bullet texts of the `## {version}` section. `None` when the section is missing or empty.
pub fn changelog_section(text: &str, version: &str) -> Option<Vec<String>> {
    let head = format!("## {version}");
    let body = text.lines().skip_while(|l| l.trim() != head).skip(1);
    let items: Vec<String> = body
        .take_while(|l| !l.starts_with("## "))
        .filter_map(|l| l.trim().strip_prefix("- ").map(|b| b.trim().to_string()))
        .collect();
    (!items.is_empty()).then_some(items)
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
    let text = ureq::get(API)
        .header("User-Agent", UA)
        .call()
        .map_err(|e| e.to_string())?
        .body_mut()
        .read_to_string()
        .map_err(|e| e.to_string())?;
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
    let want = ureq::get(&r.sha_url)
        .header("User-Agent", UA)
        .call()
        .map_err(|e| e.to_string())?
        .body_mut()
        .read_to_string()
        .map_err(|e| e.to_string())?;
    let want = want.split_whitespace().next().unwrap_or("").to_lowercase();
    let mut res = ureq::get(&r.exe_url)
        .header("User-Agent", UA)
        .call()
        .map_err(|e| e.to_string())?;
    let total = res.body().content_length().unwrap_or(0);
    let mut rd = res.body_mut().with_config().limit(500 * 1024 * 1024).reader();
    let (mut buf, mut chunk, mut hash) = (Vec::new(), [0u8; 64 * 1024], Sha256::new());
    let mut last = 0;
    loop {
        let n = rd.read(&mut chunk).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hash.update(&chunk[..n]);
        buf.extend_from_slice(&chunk[..n]);
        let pct = (buf.len() as u64 * 100).checked_div(total).unwrap_or(0) as u32;
        if pct != last {
            last = pct;
            progress(pct);
        }
    }
    let got: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if want.len() != 64 || got != want {
        return Err("Checksum does not match. Update stopped.".into());
    }
    let p = std::env::temp_dir().join(EXE);
    std::fs::write(&p, buf).map_err(|e| e.to_string())?;
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changelog_section_reads_bullets() {
        let t = "# Log

## 0.2.1
- a
- b

## 0.2.0
- c
";
        assert_eq!(changelog_section(t, "0.2.1"), Some(vec!["a".into(), "b".into()]));
        assert_eq!(changelog_section(t, "0.2.0"), Some(vec!["c".into()]));
        assert_eq!(changelog_section(t, "0.2"), None);
        assert_eq!(changelog_section("## 0.3.0
", "0.3.0"), None);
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
