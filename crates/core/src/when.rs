//! Finding a moment in what someone said: "in 20 minutes", "завтра в 9", "в семь вечера".

use crate::words::number;
use chrono::{DateTime, Duration, Local, NaiveTime, TimeZone, Timelike};
use std::ops::Range;

/// The moment and which words named it.
pub fn find(words: &[&str], now: DateTime<Local>) -> Option<(DateTime<Local>, Range<usize>)> {
    (0..words.len()).find_map(|at| {
        let (moment, taken) = after(&words[at..], now).or_else(|| on_the_clock(&words[at..], now))?;
        Some((moment, at..at + taken))
    })
}

/// A length of time at the start of `words`: "5 минут", "полтора часа", "an hour".
pub fn length(words: &[&str]) -> Option<(Duration, usize)> {
    let unit = |word: &str| -> Option<i64> {
        Some(match word {
            "секунду" | "секунды" | "секунд" | "second" | "seconds" | "sec" | "сек" => 1,
            "минуту" | "минуты" | "минут" | "минутку" | "minute" | "minutes" | "min" | "мин" => 60,
            "час" | "часа" | "часов" | "часик" | "hour" | "hours" => 3600,
            "день" | "дня" | "дней" | "day" | "days" => 86_400,
            "неделю" | "недели" | "недель" | "week" | "weeks" => 604_800,
            _ => return None,
        })
    };
    match words {
        ["полчаса", ..] => return Some((Duration::minutes(30), 1)),
        ["half", "an", "hour", ..] => return Some((Duration::minutes(30), 3)),
        ["полтора", "часа", ..] => return Some((Duration::minutes(90), 2)),
        ["a" | "an", word, ..] => return unit(word).map(|s| (Duration::seconds(s), 2)),
        _ => (),
    }
    let (mut total, mut end) = match words.first().and_then(|w| unit(w)) {
        Some(seconds) => (Duration::seconds(seconds), 1),
        None => {
            let (n, taken) = number(words)?;
            (Duration::seconds(unit(words.get(taken)?)?.checked_mul(n.into())?), taken + 1)
        }
    };
    // "1 hour and 20 minutes", "час 20 минут".
    let joint = usize::from(matches!(words.get(end), Some(&"и" | &"and")));
    if let Some((more, used)) = words.get(end + joint..).filter(|r| r.first().is_some_and(|w| number(&[w]).is_some())).and_then(length)
        && more < total
    {
        total += more;
        end += joint + used;
    }
    Some((total, end))
}

fn after(words: &[&str], now: DateTime<Local>) -> Option<(DateTime<Local>, usize)> {
    if !matches!(words.first()?, &"через" | &"in" | &"after") {
        return None;
    }
    let (length, taken) = length(&words[1..])?;
    Some((now.checked_add_signed(length)?, taken + 1))
}

fn on_the_clock(words: &[&str], now: DateTime<Local>) -> Option<(DateTime<Local>, usize)> {
    let day = |word: &str| match word {
        "сегодня" | "today" => Some(0),
        "завтра" | "tomorrow" => Some(1),
        "послезавтра" => Some(2),
        _ => None,
    };
    let mut at = 0;
    let mut days = words.first().and_then(|w| day(w));
    if days.is_some() {
        at = 1;
    }
    let is_time = matches!(words.get(at), Some(&"в" | &"во" | &"at" | &"к"));
    let clock = is_time.then(|| time(&words[at + 1..])).flatten();
    let Some((hour, minute, is_sure, taken)) = clock else {
        // A day alone means its morning.
        let days = days.filter(|d| *d > 0)?;
        return moment(now, days, 9, 0).map(|m| (m, 1));
    };
    at += 1 + taken;
    if days.is_none()
        && let Some(named) = words.get(at).and_then(|w| day(w))
    {
        (days, at) = (Some(named), at + 1);
    }
    let hours: &[u32] = if is_sure || hour > 12 { &[hour] } else { &[hour % 12, hour % 12 + 12] };
    let found = match days {
        // Seven tomorrow is in the morning; seven today is whichever is still to come.
        Some(days) if days > 0 => moment(now, days, hour, minute),
        _ => (0..=1).flat_map(|d| hours.iter().map(move |h| (d, *h))).filter_map(|(d, h)| moment(now, d, h, minute)).find(|m| *m > now),
    };
    found.map(|m| (m, at))
}

/// Hour, minute, whether the half of the day is certain, and how many words it took.
fn time(words: &[&str]) -> Option<(u32, u32, bool, usize)> {
    let first = words.first()?;
    let (joined, half) = ["am", "pm"].iter().find_map(|h| first.strip_suffix(h).map(|f| (f, Some(*h)))).unwrap_or((first, None));
    let (mut hour, mut minute, mut taken) = match joined.split_once([':', '.']) {
        Some((h, m)) => (h.parse().ok()?, m.parse().ok()?, 1),
        None if half.is_some() => (joined.parse().ok()?, 0, 1),
        None => {
            let (hour, taken) = number(words)?;
            (hour, 0, taken)
        }
    };
    let mut is_sure = joined.contains(':') && hour > 12 || joined.starts_with('0');
    if matches!(words.get(taken), Some(&"час" | &"часа" | &"часов" | &"o'clock")) {
        taken += 1;
    }
    if !joined.contains([':', '.'])
        && let Some((m, used)) = words.get(taken..).and_then(number)
        && m < 60
        && (m >= 10 || matches!(words.get(taken + used), Some(&"минут" | &"минуты")))
    {
        (minute, taken) = (m, taken + used);
        if matches!(words.get(taken), Some(&"минут" | &"минуты")) {
            taken += 1;
        }
    }
    let named = half.or_else(|| {
        let word = *words.get(taken)?;
        let half = match word {
            "утра" | "ночи" | "am" => "am",
            "вечера" | "дня" | "pm" => "pm",
            _ => return None,
        };
        taken += 1;
        Some(half)
    });
    match named {
        Some("am") if hour == 12 => (hour, is_sure) = (0, true),
        Some("pm") if hour < 12 => (hour, is_sure) = (hour + 12, true),
        Some(_) => is_sure = true,
        None => (),
    }
    (hour < 24 && minute < 60).then_some((hour, minute, is_sure, taken))
}

fn moment(now: DateTime<Local>, days: i64, hour: u32, minute: u32) -> Option<DateTime<Local>> {
    let date = now.date_naive().checked_add_signed(Duration::days(days))?;
    // The hour that spring skips doesn't exist: the one after it, then.
    let naive = date.and_time(NaiveTime::from_hms_opt(hour, minute, 0)?);
    Local.from_local_datetime(&naive).earliest().or_else(|| Local.from_local_datetime(&(naive + Duration::hours(1))).earliest())
}

/// "19:05", or with the day when it isn't today.
pub fn say(moment: DateTime<Local>, now: DateTime<Local>, is_russian: bool) -> String {
    let clock = format!("{:02}:{:02}", moment.hour(), moment.minute());
    match ((moment.date_naive() - now.date_naive()).num_days(), is_russian) {
        (0, _) => clock,
        (1, true) => format!("завтра в {clock}"),
        (1, false) => format!("tomorrow at {clock}"),
        (_, true) => format!("{} в {clock}", moment.format("%d.%m")),
        (_, false) => format!("{} at {clock}", moment.format("%d %b")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noon() -> DateTime<Local> {
        Local.with_ymd_and_hms(2026, 6, 10, 12, 0, 0).unwrap()
    }
    fn found(text: &str) -> Option<(String, String)> {
        let words: Vec<&str> = text.split(' ').collect();
        let (moment, range) = find(&words, noon())?;
        let rest: Vec<&str> = words.iter().enumerate().filter(|(i, _)| !range.contains(i)).map(|(_, w)| *w).collect();
        Some((moment.format("%d %H:%M").to_string(), rest.join(" ")))
    }
    fn is(text: &str, moment: &str, rest: &str) {
        assert_eq!(found(text), Some((moment.into(), rest.into())), "{text}");
    }

    #[test]
    fn a_while_from_now() {
        is("через 20 минут проверить духовку", "10 12:20", "проверить духовку");
        is("проверить духовку через полтора часа", "10 13:30", "проверить духовку");
        is("in an hour to call mom", "10 13:00", "to call mom");
        is("in half an hour", "10 12:30", "");
        is("через час и 20 минут", "10 13:20", "");
        is("через двадцать пять минут", "10 12:25", "");
        is("через неделю", "17 12:00", "");
    }

    #[test]
    fn a_time_of_day() {
        is("в 19:30 позвонить", "10 19:30", "позвонить");
        is("позвонить маме в 7 вечера", "10 19:00", "позвонить маме");
        is("call mom at 7pm", "10 19:00", "call mom");
        is("at 7 am", "11 07:00", "");
        is("в семь тридцать", "10 19:30", "");
        is("завтра в 9 встреча", "11 09:00", "встреча");
        is("встреча в 9 завтра", "11 09:00", "встреча");
        is("завтра полить цветы", "11 09:00", "полить цветы");
        is("at 12 am", "11 00:00", "");
    }

    #[test]
    fn without_a_half_of_the_day_the_next_one_counts() {
        is("в 7", "10 19:00", "");
        is("в 11", "10 23:00", "");
        is("в 12", "11 00:00", "");
    }

    #[test]
    fn what_is_not_a_time() {
        assert_eq!(found("в магазин купить молоко"), None);
        assert_eq!(found("at 25"), None);
        assert_eq!(found("в 7:75"), None);
        assert_eq!(found("через дорогу"), None);
        // Nothing overflows on absurd numbers.
        assert_eq!(found("через 4294967295 недель").is_none(), true);
    }
}
