//! App self-update from GitHub releases. The installer runs only after a SHA256 match.
//! The checksum comes from the same release, so it detects a damaged download. It is not a
//! signature and does not prove who built the file; trust rests on GitHub and TLS.
use sha2::{Digest, Sha256};
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const API: &str = "https://api.github.com/repos/JasonPieterK/mediagrab/releases/latest";
const UA: &str = "MediaGrab-updater";
const EXE: &str = "MediaGrab-Setup.exe";
const SLIM: &str = "MediaGrab-App-Update.exe";

/// A release that is newer than the running app.
#[derive(Clone)]
pub struct Release {
    pub version: String,
    pub exe_url: String,
    pub sha_url: String,
    /// Small app-only installer (url, sha url). Older releases have none.
    pub slim: Option<(String, String)>,
}

impl Release {
    /// The same release, pointing at the small installer when there is one. Use for in-app updates.
    pub fn slim(mut self) -> Self {
        if let Some((e, s)) = self.slim.take() {
            (self.exe_url, self.sha_url) = (e, s);
        }
        self
    }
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
        ureq::Error::StatusCode(404) => "Not found (404).".into(),
        ureq::Error::StatusCode(c) => format!("The server refused the request (HTTP {c})."),
        ureq::Error::Timeout(_) => "The server did not answer in time.".into(),
        e => e.to_string(),
    }
}

fn get_text(url: &str) -> Result<String, ureq::Error> {
    agent(Duration::from_secs(30))
        .get(url)
        .header("User-Agent", UA)
        .call()?
        .body_mut()
        .read_to_string()
}

/// (major, minor, patch), then "is a final release", then the pre-release tag.
/// A final release sorts above its own pre-releases: 0.3.0-rc1 < 0.3.0.
/// shortcut: pre-release tags compare as plain text (rc10 < rc2), upgrade if tags reach 10.
fn key(v: &str) -> ((u64, u64, u64), bool, String) {
    let v = v.trim().trim_start_matches('v');
    let v = v.split('+').next().unwrap_or("");
    let (core, pre) = v.split_once('-').unwrap_or((v, ""));
    let mut p = core.split('.').map(|x| x.parse().unwrap_or(0));
    let t = (p.next().unwrap_or(0), p.next().unwrap_or(0), p.next().unwrap_or(0));
    (t, pre.is_empty(), pre.to_string())
}

/// True when `latest` is a higher version than `current`.
pub fn is_newer(latest: &str, current: &str) -> bool {
    key(latest) > key(current)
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
    let text = get_text(API).map_err(|e| match e {
        ureq::Error::StatusCode(403 | 429) => "GitHub rate limit reached. Try again in an hour.".into(),
        e => err_text(e),
    })?;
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
        slim: url(SLIM).zip(url(&format!("{SLIM}.sha256"))),
    })
}

/// Download the installer to %TEMP% and verify it. `progress` gets percent 0..=100.
/// Returns the path only when the SHA256 matches.
pub fn download(r: &Release, progress: impl Fn(u32)) -> Result<PathBuf, String> {
    let want = get_text(&r.sha_url).map_err(err_text)?;
    let want = want.split_whitespace().next().unwrap_or("").to_lowercase();
    if want.len() != 64 || !want.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Release checksum is not valid. Update stopped.".into());
    }
    let tmp = std::env::temp_dir();
    // The part file is named by the checksum, so a Retry resumes the same bytes.
    let part_name = format!("MediaGrab-Setup-{}.part", &want[..16]);
    let part = tmp.join(&part_name);
    // Old installers and other part files from earlier runs. One still open fails to delete; that is fine.
    for e in std::fs::read_dir(&tmp).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if n.starts_with("MediaGrab-Setup-") && (n.ends_with(".exe") || (n.ends_with(".part") && n != part_name)) {
            let _ = std::fs::remove_file(e.path());
        }
    }
    // Unknown length (chunked) plus an early EOF looks complete. Only the checksum can tell, so retry once from scratch.
    for attempt in 0..2 {
        let (got, known) = fetch(&r.exe_url, &part, &progress)?;
        if got == want {
            let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
            let p = tmp.join(format!("MediaGrab-Setup-{}-{nanos}.exe", std::process::id()));
            std::fs::rename(&part, &p).map_err(|e| e.to_string())?;
            return Ok(p);
        }
        let _ = std::fs::remove_file(&part);
        if known || attempt == 1 {
            break;
        }
    }
    Err("Checksum does not match. Update stopped.".into())
}

/// Append the installer to `part` (resuming from its length) while hashing it.
/// Returns the SHA256 of the whole file and whether the server sent a length.
fn fetch(url: &str, part: &Path, progress: &impl Fn(u32)) -> Result<(String, bool), String> {
    const CAP: u64 = 300 * 1024 * 1024;
    let mut f = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(part)
        .map_err(|e| e.to_string())?;
    let (mut chunk, mut hash, mut done) = (vec![0u8; 64 * 1024], Sha256::new(), 0u64);
    // Bytes from an earlier call count too: hash them first.
    loop {
        let n = f.read(&mut chunk).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hash.update(&chunk[..n]);
        done += n as u64;
    }
    let (mut total, mut last, mut tries, mut started) = (0u64, 0, 0, false);
    // A slow CDN link can stall or drop. Resume with a Range request, up to 8 times in a row.
    loop {
        let mut req = agent(Duration::from_secs(30 * 60)).get(url).header("User-Agent", UA);
        if done > 0 {
            req = req.header("Range", format!("bytes={done}-"));
        }
        // Err = (message, worth a retry).
        let step = (|| -> Result<(), (String, bool)> {
            let mut res = match req.call() {
                Ok(r) => r,
                // The file on disk is already whole; the checksum decides.
                Err(ureq::Error::StatusCode(416)) if done > 0 => return Ok(()),
                Err(e) => {
                    let retry = !matches!(e, ureq::Error::StatusCode(c) if c < 500);
                    return Err((err_text(e), retry));
                }
            };
            if done > 0 && res.status() != 206 {
                if started {
                    return Err(("Server cannot resume the download.".into(), false));
                }
                // A stale part file and a server without Range: start over.
                f.set_len(0).and_then(|_| f.rewind()).map_err(|e| (e.to_string(), false))?;
                (hash, done) = (Sha256::new(), 0);
            }
            started = true;
            if total == 0 {
                total = res.body().content_length().map_or(0, |c| c + done);
                if total > CAP {
                    return Err(("The installer is larger than expected. Update stopped.".into(), false));
                }
            }
            let mut rd = res.body_mut().with_config().limit(CAP).reader();
            loop {
                let n = rd.read(&mut chunk).map_err(|e| (e.to_string(), true))?;
                if n == 0 {
                    return Ok(());
                }
                f.write_all(&chunk[..n]).map_err(|e| (e.to_string(), false))?;
                hash.update(&chunk[..n]);
                (done, tries) = (done + n as u64, 0);
                if done > CAP {
                    return Err(("The installer is larger than expected. Update stopped.".into(), false));
                }
                let pct = (done * 100).checked_div(total).unwrap_or(0) as u32;
                if pct != last {
                    last = pct;
                    progress(pct);
                }
            }
        })();
        match step {
            Ok(()) if total == 0 || done >= total => return Ok((format!("{:x}", hash.finalize()), total != 0)),
            // Not worth a retry (4xx, write error, too big): the part file is useless, remove it.
            Err((e, false)) => {
                drop(f);
                let _ = std::fs::remove_file(part);
                return Err(e);
            }
            Ok(()) | Err(_) if tries < 8 => {
                tries += 1;
                std::thread::sleep(Duration::from_secs(2));
            }
            Ok(()) => return Err("Download ended early. Try again.".into()),
            Err((e, _)) => return Err(e),
        }
    }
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

    #[test]
    fn prerelease_sorts_below_release() {
        assert!(is_newer("0.3.0", "0.3.0-rc1"));
        assert!(!is_newer("0.3.0-rc1", "0.3.0"));
        assert!(is_newer("0.3.0-rc2", "0.3.0-rc1"));
        assert!(is_newer("0.3.0-rc1", "0.2.9"));
        assert!(!is_newer("0.3.0-rc1", "0.3.0-rc1"));
        assert!(!is_newer("0.3.0+build5", "0.3.0"));
    }
}
