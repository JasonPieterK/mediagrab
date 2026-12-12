//! Pure logic for the fun features: Wrapped (year stats) and Surprise me (random pick).
use crate::store::Entry;
use std::collections::{BTreeMap, BTreeSet};

/// Stats for one year of history. Each "top" is (name, count).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wrapped {
    pub year: i32,
    pub files: u64,
    pub bytes: u64,
    pub top_channel: Option<(String, u64)>,
    pub busiest_day: Option<(String, u64)>,
    pub top_format: Option<(String, u64)>,
    pub longest_streak: u64,
}

/// Days since 1970-01-01 for "YYYY-MM-DD". Same scale as `store::today`.
pub(crate) fn day_num(s: &str) -> Option<i64> {
    let mut p = s.split('-').map(|x| x.parse::<i64>().ok());
    let (y, m, d) = (p.next()??, p.next()??, p.next()??);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let y = y - i64::from(m <= 2);
    let (era, yoe) = (y.div_euclid(400), y.rem_euclid(400));
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    Some(era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468)
}

/// Highest count. A tie goes to the first key in order, so the result is stable.
fn top(m: BTreeMap<String, u64>) -> Option<(String, u64)> {
    m.into_iter().fold(None, |best, (k, n)| match best {
        Some((_, bn)) if bn >= n => best,
        _ => Some((k, n)),
    })
}

/// Stats for `year`, or for `current_year` when `year` is `None`. Entries with a bad date are skipped.
pub fn wrapped(history: &[Entry], year: Option<i32>, current_year: i32) -> Wrapped {
    let year = year.unwrap_or(current_year);
    let mut w = Wrapped { year, ..Default::default() };
    let (mut chan, mut days, mut fmts) = (BTreeMap::new(), BTreeMap::new(), BTreeMap::new());
    let mut nums = BTreeSet::new();
    for e in history {
        let Some(n) = day_num(&e.date) else { continue };
        if e.date.split('-').next().and_then(|y| y.parse::<i32>().ok()) != Some(year) {
            continue;
        }
        w.files += 1;
        w.bytes += e.size;
        nums.insert(n);
        *days.entry(e.date.clone()).or_insert(0u64) += 1;
        if !e.fmt.is_empty() {
            *fmts.entry(e.fmt.clone()).or_insert(0u64) += 1;
        }
        if !e.channel.is_empty() {
            *chan.entry(e.channel.clone()).or_insert(0u64) += 1;
        }
    }
    let (mut run, mut prev) = (0u64, i64::MIN);
    for n in nums {
        run = if n == prev + 1 { run + 1 } else { 1 };
        prev = n;
        w.longest_streak = w.longest_streak.max(run);
    }
    (w.top_channel, w.busiest_day, w.top_format) = (top(chan), top(days), top(fmts));
    w
}

/// Item at `r % len`. Pure, so tests do not need randomness.
pub fn pick<T>(items: &[T], r: u64) -> Option<&T> {
    (!items.is_empty()).then(|| &items[(r % items.len() as u64) as usize])
}

pub fn random() -> u64 {
    getrandom::u64().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(date: &str, fmt: &str, ch: &str, size: u64) -> Entry {
        Entry { date: date.into(), fmt: fmt.into(), channel: ch.into(), size, ..Default::default() }
    }

    #[test]
    fn year_filter_and_default() {
        let h = [e("2025-12-31", "MP3", "A", 5), e("2026-01-01", "MP4", "B", 7), e("2026-01-02", "MP4", "B", 1)];
        let w = wrapped(&h, None, 2026);
        assert_eq!((w.year, w.files, w.bytes), (2026, 2, 8));
        assert_eq!(wrapped(&h, Some(2025), 2026).files, 1);
        assert_eq!(wrapped(&h, Some(2020), 2026), Wrapped { year: 2020, ..Default::default() });
    }
    #[test]
    fn tops_and_streak() {
        let h = [
            e("2026-03-01", "MP3", "A", 0),
            e("2026-03-02", "MP4", "B", 0),
            e("2026-03-02", "MP4", "B", 0),
            e("2026-03-03", "MP4", "", 0),
            e("2026-03-09", "MP3", "A", 0),
            e("bad", "MP3", "A", 0),
        ];
        let w = wrapped(&h, Some(2026), 2026);
        assert_eq!(w.files, 5);
        assert_eq!(w.top_channel, Some(("A".into(), 2)));
        assert_eq!(w.busiest_day, Some(("2026-03-02".into(), 2)));
        assert_eq!(w.top_format, Some(("MP4".into(), 3)));
        assert_eq!(w.longest_streak, 3);
    }
    #[test]
    fn streak_crosses_leap_day() {
        let h = [e("2024-02-28", "", "", 0), e("2024-02-29", "", "", 0), e("2024-03-01", "", "", 0)];
        assert_eq!(wrapped(&h, Some(2024), 2024).longest_streak, 3);
        assert_eq!(wrapped(&h, Some(2024), 2024).top_format, None);
    }
    #[test]
    fn pick_wraps_and_handles_empty() {
        assert_eq!(pick::<u8>(&[], 3), None);
        assert_eq!(pick(&["a", "b", "c"], 7), Some(&"b"));
    }
}
