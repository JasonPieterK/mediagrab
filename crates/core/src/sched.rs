//! Queue schedule: start at HH:MM, optionally only when idle or on an unmetered link.
//! The idle and cost probes are best effort. An unavailable probe is ignored.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Schedule {
    pub armed: bool,
    /// "HH:MM", 24 hour, local time.
    pub time: String,
    pub idle_only: bool,
    pub unmetered_only: bool,
}

pub const IDLE_NEEDED: u64 = 300;

/// Minutes after midnight for "H:MM" or "HH:MM".
pub fn parse_hhmm(s: &str) -> Option<u32> {
    let (h, m) = s.trim().split_once(':')?;
    let (h, m): (u32, u32) = (h.trim().parse().ok()?, m.trim().parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

/// Seconds from `now` (seconds after midnight) to the next start. 0 during the start minute.
pub fn secs_until(now: u32, hhmm: &str) -> Option<u32> {
    let t = parse_hhmm(hhmm)? * 60;
    Some(if (t..t + 60).contains(&now) {
        0
    } else if now < t {
        t - now
    } else {
        86_400 - now + t
    })
}

/// "2 h 10 min", "5 min", "under 1 min".
pub fn until_text(secs: u32) -> String {
    let m = secs.div_ceil(60);
    match (m / 60, m % 60) {
        (0, 0) => "under 1 min".into(),
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

/// True when the conditions allow a start. `None` = probe unavailable = ignored.
pub fn conditions_ok(s: &Schedule, idle_secs: Option<u64>, unmetered: Option<bool>) -> bool {
    (!s.idle_only || idle_secs.is_none_or(|i| i >= IDLE_NEEDED))
        && (!s.unmetered_only || unmetered.unwrap_or(true))
}

/// Output of the cost probe: Unrestricted means unmetered.
pub fn parse_cost(out: &str) -> Option<bool> {
    match out.trim() {
        "Unrestricted" => Some(true),
        "Fixed" | "Variable" => Some(false),
        _ => None,
    }
}

#[cfg(windows)]
pub fn local_secs() -> u32 {
    #[repr(C)]
    #[derive(Default)]
    struct St {
        y: u16,
        m: u16,
        dow: u16,
        d: u16,
        h: u16,
        mi: u16,
        s: u16,
        ms: u16,
    }
    extern "system" {
        fn GetLocalTime(t: *mut St);
    }
    let mut t = St::default();
    // SAFETY: t is a valid SYSTEMTIME. The call only writes to it.
    unsafe { GetLocalTime(&mut t) };
    u32::from(t.h) * 3600 + u32::from(t.mi) * 60 + u32::from(t.s)
}

/// UTC outside Windows.
#[cfg(not(windows))]
pub fn local_secs() -> u32 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| (d.as_secs() % 86_400) as u32)
}

/// Seconds since the last key or mouse input. None if the call fails.
#[cfg(windows)]
pub fn idle_secs() -> Option<u64> {
    #[repr(C)]
    struct Lii {
        size: u32,
        time: u32,
    }
    #[link(name = "user32")]
    extern "system" {
        fn GetLastInputInfo(p: *mut Lii) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetTickCount() -> u32;
    }
    let mut l = Lii { size: 8, time: 0 };
    // SAFETY: l is a valid LASTINPUTINFO with its size set.
    let ok = unsafe { GetLastInputInfo(&mut l) } != 0;
    // SAFETY: no arguments, no side effects.
    ok.then(|| u64::from(unsafe { GetTickCount() }.wrapping_sub(l.time)) / 1000)
}
#[cfg(not(windows))]
pub fn idle_secs() -> Option<u64> {
    None
}

/// Windows network cost of the internet connection. Slow (starts PowerShell): call off the UI thread.
#[cfg(windows)]
pub fn unmetered() -> Option<bool> {
    use std::os::windows::process::CommandExt;
    let ps = "[void][Windows.Networking.Connectivity.NetworkInformation,Windows.Networking.Connectivity,ContentType=WindowsRuntime];[Windows.Networking.Connectivity.NetworkInformation]::GetInternetConnectionProfile().GetConnectionCost().NetworkCostType";
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", ps])
        .creation_flags(0x0800_0000)
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    parse_cost(&String::from_utf8_lossy(&out.stdout))
}
#[cfg(not(windows))]
pub fn unmetered() -> Option<bool> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parse() {
        assert_eq!(parse_hhmm("7:05"), Some(425));
        assert_eq!(parse_hhmm("23:59"), Some(1439));
        assert_eq!(parse_hhmm("24:00"), None);
        assert_eq!(parse_hhmm("12:60"), None);
        assert_eq!(parse_hhmm("noon"), None);
    }
    #[test]
    fn next_start() {
        let h = |h: u32, m: u32| h * 3600 + m * 60;
        assert_eq!(secs_until(h(22, 0), "23:30"), Some(5400));
        assert_eq!(secs_until(h(23, 30) + 20, "23:30"), Some(0));
        assert_eq!(secs_until(h(23, 31), "23:30"), Some(86_400 - 60));
        assert_eq!(secs_until(h(23, 0), "01:00"), Some(7200));
        assert_eq!(secs_until(0, "bad"), None);
    }
    #[test]
    fn text() {
        assert_eq!(until_text(5400), "1 h 30 min");
        assert_eq!(until_text(7200), "2 h");
        assert_eq!(until_text(61), "2 min");
        assert_eq!(until_text(0), "under 1 min");
    }
    #[test]
    fn conditions() {
        let s = Schedule {
            idle_only: true,
            unmetered_only: true,
            ..Default::default()
        };
        assert!(conditions_ok(&s, None, None));
        assert!(!conditions_ok(&s, Some(10), Some(true)));
        assert!(!conditions_ok(&s, Some(600), Some(false)));
        assert!(conditions_ok(&s, Some(600), Some(true)));
        assert!(conditions_ok(&Schedule::default(), Some(0), Some(false)));
        assert_eq!(parse_cost("Unrestricted\r\n"), Some(true));
        assert_eq!(parse_cost("Variable"), Some(false));
        assert_eq!(parse_cost(""), None);
    }
}
