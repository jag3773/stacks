//! Dates and times written the way a format says (`YYYY-MM-DD dddd`), with the letters of Moment.js, which the daily
//! notes and templates of an Obsidian vault use.

use crate::{
    dates::{DAYS, Date, MONTHS, day_number, day_of},
    lang::tr,
};

/// The French short names, which are not the first letters.
const SHORT_MONTHS: [&str; 12] =
    ["janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."];

/// The letters known, the longest of each kind first.
const TOKENS: [&str; 36] = [
    "YYYY", "GGGG", "gggg", "MMMM", "DDDD", "dddd", "MMM", "DDD", "ddd", "YY", "GG", "gg", "MM", "Mo", "DD", "Do",
    "dd", "WW", "ww", "HH", "hh", "mm", "ss", "M", "D", "d", "E", "W", "w", "Q", "H", "h", "m", "s", "A", "a",
];

/// `date` at `(hour, minute)` as `format` writes it. What is between `[` and `]` is left as it is, and so is a letter
/// that means nothing.
pub fn format(format: &str, date: Date, (hour, minute): (u32, u32)) -> String {
    let mut out = String::new();
    let mut rest = format;
    while let Some(next) = rest.chars().next() {
        if next == '['
            && let Some(end) = rest.find(']')
        {
            out.push_str(&rest[1..end]);
            rest = &rest[end + 1..];
            continue;
        }
        match TOKENS.iter().find(|token| rest.starts_with(**token)) {
            Some(token) => {
                out.push_str(&value(token, date, hour, minute));
                rest = &rest[token.len()..];
            }
            None => {
                out.push(next);
                rest = &rest[next.len_utf8()..];
            }
        }
    }
    out
}

fn value(token: &str, date: Date, hour: u32, minute: u32) -> String {
    let (year, month, day) = date;
    let (days, french) = (day_number(date), tr("en", "fr") == "fr");
    // 0 is Monday: the first of January 1970 was a Thursday.
    let weekday = (days + 3).rem_euclid(7) as usize;
    let (month_en, month_fr) = MONTHS[month as usize - 1];
    let (day_en, day_fr) = DAYS[weekday + 3];
    let capital = |word: &str| word[..1].to_uppercase() + &word[1..];
    let day_name = if french { day_fr.to_string() } else { capital(day_en) };
    let of_year = days - day_number((year, 1, 1)) + 1;
    let (iso_year, iso_week) = week(days, 0, 3);
    // In English a week starts on Sunday and the first one has the first of January.
    let (own_year, own_week) = if french { (iso_year, iso_week) } else { week(days, 6, 6) };
    let half = if hour % 12 == 0 { 12 } else { hour % 12 };
    match token {
        "YYYY" => format!("{year:04}"),
        "GGGG" => format!("{iso_year:04}"),
        "gggg" => format!("{own_year:04}"),
        "YY" => format!("{:02}", year.rem_euclid(100)),
        "GG" => format!("{:02}", iso_year.rem_euclid(100)),
        "gg" => format!("{:02}", own_year.rem_euclid(100)),
        "MMMM" => tr(month_en, month_fr).to_string(),
        "MMM" => tr(&month_en[..3], SHORT_MONTHS[month as usize - 1]).to_string(),
        "MM" => format!("{month:02}"),
        "Mo" => ordinal(month, french),
        "M" => month.to_string(),
        "DDDD" => format!("{of_year:03}"),
        "DDD" => of_year.to_string(),
        "DD" => format!("{day:02}"),
        "Do" => ordinal(day, french),
        "D" => day.to_string(),
        "dddd" => day_name,
        "ddd" if french => format!("{}.", &day_name[..3]),
        "ddd" => day_name[..3].to_string(),
        "dd" => day_name[..2].to_string(),
        "d" => ((weekday + 1) % 7).to_string(),
        "E" => (weekday + 1).to_string(),
        "WW" => format!("{iso_week:02}"),
        "W" => iso_week.to_string(),
        "ww" => format!("{own_week:02}"),
        "w" => own_week.to_string(),
        "Q" => ((month - 1) / 3 + 1).to_string(),
        "HH" => format!("{hour:02}"),
        "H" => hour.to_string(),
        "hh" => format!("{half:02}"),
        "h" => half.to_string(),
        "mm" => format!("{minute:02}"),
        "m" => minute.to_string(),
        // The app counts no seconds.
        "ss" => "00".to_string(),
        "s" => "0".to_string(),
        "A" => (if hour < 12 { "AM" } else { "PM" }).to_string(),
        _ => (if hour < 12 { "am" } else { "pm" }).to_string(),
    }
}

/// The week of day number `days` and the year it belongs to. A week starts on the weekday `first` (0: Monday) and
/// belongs to the year of its day number `decides`, counted from its start.
fn week(days: i64, first: i64, decides: i64) -> (i32, i64) {
    let start = days - (days + 3 - first).rem_euclid(7);
    let year = day_of(start + decides).0;
    let deciding = start + decides - day_number((year, 1, 1));
    (year, deciding / 7 + 1)
}

fn ordinal(n: u32, french: bool) -> String {
    let end = match (french, n % 10, n % 100) {
        (true, _, 1) if n == 1 => "er",
        (true, ..) => "",
        (_, _, 11..=13) => "th",
        (_, 1, _) => "st",
        (_, 2, _) => "nd",
        (_, 3, _) => "rd",
        _ => "th",
    };
    format!("{n}{end}")
}

/// The text of a template, its `{{date:FORMAT}}` and `{{time:FORMAT}}` written. `markdown::fill` does the rest.
pub fn dated(template: &str, date: Date, clock: (u32, u32)) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find("{{") {
        out.push_str(&rest[..open]);
        rest = &rest[open..];
        let Some(close) = rest.find("}}") else { break };
        let format_of = |word: &str| {
            let (name, written) = word.split_once(':')?;
            matches!(name.trim().to_lowercase().as_str(), "date" | "time").then(|| written.trim().to_string())
        };
        match format_of(&rest[2..close]) {
            Some(written) => out.push_str(&format(&written, date, clock)),
            None => out.push_str(&rest[..close + 2]),
        }
        rest = &rest[close + 2..];
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(written: &str) -> String {
        format(written, (2026, 1, 4), (14, 5))
    }

    // Tests run in French.
    #[test]
    fn a_date_is_written_as_the_format_says() {
        for (written, wanted) in [
            ("YYYY-MM-DD", "2026-01-04"),
            ("YYYY/MM-MMMM/YYYY-MM-DD-dddd", "2026/01-janvier/2026-01-04-dimanche"),
            ("ddd D MMM YY", "dim. 4 janv. 26"),
            ("[Journal du] Do", "Journal du 4"),
            ("GGGG-[W]WW-E", "2026-W01-7"),
            ("DDDD Q d", "004 1 0"),
            ("HH:mm hh A", "14:05 02 PM"),
            ("é", "é"),
            ("[open", "[open"),
            ("", ""),
        ] {
            assert_eq!(at(written), wanted, "{written}");
        }
        assert_eq!(format("Do", (2026, 2, 1), (0, 0)), "1er");
        assert_eq!(format("h", (2026, 2, 1), (0, 0)), "12");
    }

    #[test]
    fn a_week_belongs_to_the_year_of_its_thursday() {
        let week_of = |date| format("GGGG-WW", date, (0, 0));
        assert_eq!(week_of((2025, 12, 29)), "2026-01");
        assert_eq!(week_of((2027, 1, 3)), "2026-53");
        assert_eq!(week_of((2027, 1, 4)), "2027-01");
        // As in English: from Sunday, the first week has the first of January.
        assert_eq!(week(day_number((2026, 12, 27)), 6, 6), (2027, 1));
        assert_eq!(week(day_number((2026, 1, 3)), 6, 6), (2026, 1));
        assert_eq!(week(day_number((2026, 1, 4)), 6, 6), (2026, 2));
    }

    #[test]
    fn ordinals_in_english() {
        let all: Vec<_> = [1, 2, 3, 4, 11, 12, 13, 21, 22, 23, 31].map(|n| ordinal(n, false)).into();
        assert_eq!(all.join(" "), "1st 2nd 3rd 4th 11th 12th 13th 21st 22nd 23rd 31st");
    }

    #[test]
    fn a_template_with_formats_leaves_the_rest_to_the_fill() {
        let filled =
            dated("{{date:dddd}} {{ Time : HH[h]mm }} {{date}} {{title}} {{x:y}} {{open", (2026, 1, 4), (9, 5));
        assert_eq!(filled, "dimanche 09h05 {{date}} {{title}} {{x:y}} {{open");
    }
}
