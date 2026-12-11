//! Daily tip on the Download page. One tip per day, picked by day of year.
use mediagrab_core::store;

const TIPS: [&str; 12] = [
    "Press Ctrl+V to paste a link from the clipboard.",
    "Right-click a row to open its menu.",
    "Type a song or video name to search instead of pasting a link.",
    "Drop a .txt file of links on the link box to queue them all.",
    "Clipboard watch queues each link you copy. Turn it on at the top.",
    "History keeps every file you download.",
    "Pick a theme in Options. Snow and Sakura are seasonal.",
    "Trim keeps only a section, like 1:05-2:30. Set it in Options.",
    "Phone share shows a QR code. Scan it on the same Wi-Fi.",
    "Sort files by channel or format in Options.",
    "An update banner appears when a new version is ready.",
    "Press Esc to close any dialog.",
];

/// Day of year (1 to 366) for a day number since 1970-01-01.
fn day_of_year(days: i64) -> usize {
    let s = store::day_string(days); // "YYYY-MM-DD"
    let year: i64 = s[..4].parse().unwrap_or(1970);
    let month: usize = s[5..7].parse().unwrap_or(1);
    let day: usize = s[8..10].parse().unwrap_or(1);
    const BEFORE: [usize; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    let leap = usize::from(((year % 4 == 0 && year % 100 != 0) || year % 400 == 0) && month > 2);
    BEFORE[month.clamp(1, 12) - 1] + leap + day
}

pub fn download_tip() -> &'static str {
    TIPS[(day_of_year(store::today()) - 1) % TIPS.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn day_of_year_counts_leap_days() {
        assert_eq!(day_of_year(0), 1); // 1970-01-01
        assert_eq!(day_of_year(59), 60); // 1970-03-01
        assert_eq!(day_of_year(19783), 61); // 2024-03-01, leap year
    }
}
