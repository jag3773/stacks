//! Publication dates as pages and services write them, normalized to ISO.

use logic::dates::day_of;

use crate::js::{re, trim};

const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];

/// The most precise valid form of a date: YYYY-MM-DD, YYYY-MM or YYYY. Zero stands for a part not known.
fn iso(year: i32, month: u32, day: u32) -> Option<String> {
    if !(1000..=2099).contains(&year) {
        return None;
    }
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        1..=12 => [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][month as usize - 1],
        _ => return Some(year.to_string()),
    };
    Some(if (1..=days).contains(&day) { format!("{year}-{month:02}-{day:02}") } else { format!("{year}-{month:02}") })
}

fn month(name: &str) -> u32 {
    let name = name.to_ascii_lowercase();
    MONTHS.iter().position(|m| name.starts_with(m)).map_or(0, |i| i as u32 + 1)
}

/// The name of a month, whole or cut short, with or without its dot.
macro_rules! month_name {
    () => {
        r"(jan|feb|mar|apr|may|jun|jul|aug|sept?|oct|nov|dec)[a-z]*\.?"
    };
}

/// The publication date in a text, as YYYY-MM-DD, YYYY-MM or YYYY. An ISO date keeps the day it is
/// written with, whatever its time zone: "2021-05-04T00:00:00-07:00" stays May 4.
pub fn parse_date(written: &str) -> Option<String> {
    let s = trim(written);
    let numeric = re!(r"\b(\d{4})[-/.](\d{1,2})(?:[-/.](\d{1,2}))?(?:[^\d]|$)");
    let month_first = re!(concat!(r"(?i)\b", month_name!(), r"\s+(\d{1,2})(?:st|nd|rd|th)?,?\s+(\d{4})\b"));
    let day_first = re!(concat!(r"(?i)\b(\d{1,2})(?:st|nd|rd|th)?\s+", month_name!(), r"\s+(\d{4})\b"));
    let no_day = re!(concat!(r"(?i)\b", month_name!(), r"\s+(\d{4})\b"));
    // Every group holds at most four digits.
    let number = |s: &str| s.parse::<u32>().unwrap_or(0);
    if let Some(m) = numeric.captures(s) {
        return iso(number(&m[1]) as i32, number(&m[2]), m.get(3).map_or(0, |day| number(day.as_str())));
    }
    if let Some(m) = month_first.captures(s) {
        return iso(number(&m[3]) as i32, month(&m[1]), number(&m[2]));
    }
    if let Some(m) = day_first.captures(s) {
        return iso(number(&m[3]) as i32, month(&m[2]), number(&m[1]));
    }
    if let Some(m) = no_day.captures(s) {
        return iso(number(&m[2]) as i32, month(&m[1]), 0);
    }
    iso(super::types::year_from(s)?, 0, 0)
}

/// The day of a time in milliseconds since 1970, read as UTC.
pub fn date_from_ms(ms: f64) -> Option<String> {
    let days = (ms / 86_400_000.).floor();
    // Far beyond the years `iso` takes, and safe to count.
    if !days.is_finite() || days.abs() > 1e6 {
        return None;
    }
    let (year, month, day) = day_of(days as i64);
    iso(year, month, day)
}

/// The year of a date `parse_date` gave.
pub fn year_of(date: &str) -> Option<i32> {
    date.get(..4)?.parse().ok().filter(|y| (1000..=2099).contains(y))
}
