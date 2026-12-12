//! Achievement badges, computed from history. Pure apart from `local_hour`.
use crate::store::{Data, Entry};
use std::collections::HashSet;

/// id, name, how to earn it.
pub const ALL: [(&str, &str, &str); 7] = [
    ("first", "First download", "Save your first file"),
    ("files10", "10 files", "Save 10 files"),
    ("files100", "100 files", "Save 100 files"),
    ("files500", "500 files", "Save 500 files"),
    ("streak7", "7-day streak", "Download 7 days in a row"),
    ("night", "Night owl", "Finish a download from 00:00 to 04:00"),
    ("formats5", "Format collector", "Save 5 different formats"),
];

use crate::fun::day_num;

fn longest_streak(history: &[Entry]) -> usize {
    let mut days: Vec<i64> = history.iter().filter_map(|e| day_num(&e.date)).collect();
    days.sort_unstable();
    days.dedup();
    let (mut best, mut run) = (0, 0);
    for (i, d) in days.iter().enumerate() {
        run = if i > 0 && days[i - 1] + 1 == *d { run + 1 } else { 1 };
        best = best.max(run);
    }
    best
}

/// Ids earned now that `data.badges` does not hold yet. `hour` is the local hour of this finish.
pub fn newly(data: &Data, hour: u8) -> Vec<&'static str> {
    let files = data.stats.files;
    let formats = data
        .history
        .iter()
        .filter(|e| !e.fmt.trim().is_empty())
        .map(|e| e.fmt.trim().to_lowercase())
        .collect::<HashSet<_>>()
        .len();
    let streak = longest_streak(&data.history);
    let met = |id: &str| match id {
        "first" => files >= 1,
        "files10" => files >= 10,
        "files100" => files >= 100,
        "files500" => files >= 500,
        "streak7" => streak >= 7,
        "night" => hour < 4,
        "formats5" => formats >= 5,
        _ => false,
    };
    ALL.iter()
        .map(|b| b.0)
        .filter(|id| !data.badges.iter().any(|b| b == id) && met(id))
        .collect()
}

/// Store new badges in `data` and return their names. Call after a file is saved.
pub fn award(data: &mut Data, hour: u8) -> Vec<&'static str> {
    let ids = newly(data, hour);
    data.badges.extend(ids.iter().map(|s| s.to_string()));
    ids.iter()
        .filter_map(|id| ALL.iter().find(|b| b.0 == *id))
        .map(|b| b.1)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(date: &str, fmt: &str) -> Entry {
        Entry {
            date: date.into(),
            fmt: fmt.into(),
            ..Default::default()
        }
    }

    #[test]
    fn counts_and_award_once() {
        let mut d = Data::default();
        assert!(newly(&d, 12).is_empty());
        d.stats.files = 10;
        assert_eq!(award(&mut d, 12), ["First download", "10 files"]);
        assert!(award(&mut d, 12).is_empty());
        d.stats.files = 500;
        assert_eq!(award(&mut d, 12), ["100 files", "500 files"]);
    }
    #[test]
    fn night_owl_hours() {
        let d = Data::default();
        assert_eq!(newly(&d, 0), ["night"]);
        assert_eq!(newly(&d, 3), ["night"]);
        assert!(newly(&d, 4).is_empty());
    }
    #[test]
    fn streak_needs_consecutive_days() {
        let mut d = Data::default();
        // 23 to 29 Feb 2024 crosses the leap day.
        d.history = (23..=29).map(|n| entry(&format!("2024-02-{n}"), "MP3")).collect();
        assert!(newly(&d, 12).contains(&"streak7"));
        d.history[3].date = "2024-03-20".into();
        assert!(!newly(&d, 12).contains(&"streak7"));
    }
    #[test]
    fn five_formats() {
        let mut d = Data::default();
        d.history = ["MP3", "MP4", "FLAC", "M4A", "MP3"]
            .iter()
            .map(|f| entry("2024-01-01", f))
            .collect();
        assert!(!newly(&d, 12).contains(&"formats5"));
        d.history.push(entry("2024-01-01", "WAV"));
        assert!(newly(&d, 12).contains(&"formats5"));
    }
    #[test]
    fn formats_ignore_empty_and_case() {
        let mut d = Data::default();
        d.history = ["mp3", "MP3", "Mp4", "", " ", "flac", "m4a"].iter().map(|f| entry("2024-01-01", f)).collect();
        assert!(!newly(&d, 12).contains(&"formats5"));
    }
    #[test]
    fn bad_dates_are_not_days() {
        let mut d = Data::default();
        d.history = (1..=7).map(|n| entry(&format!("2024-13-{n}"), "MP3")).collect();
        assert!(!newly(&d, 12).contains(&"streak7"));
    }
}
