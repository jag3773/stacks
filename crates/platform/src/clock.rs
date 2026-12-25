//! Local date and time. The standard library only knows UTC.

/// A date and a time of day: year, month, day, hour, minute.
type Local = (i32, u32, u32, u32, u32);

/// The local date and time now.
#[cfg(unix)]
fn local() -> Local {
    // SAFETY: `time` accepts a null pointer.
    local_at(unsafe { libc::time(std::ptr::null_mut()) })
}

/// The local date and time `seconds` after 1970, as the clocks showed it then.
#[cfg(unix)]
pub fn local_at(seconds: i64) -> Local {
    // SAFETY: `localtime_r` only reads `then` and writes into `tm`, both ours.
    let tm = unsafe {
        let then = seconds as libc::time_t;
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&then, &mut tm);
        tm
    };
    (tm.tm_year + 1900, tm.tm_mon as u32 + 1, tm.tm_mday as u32, tm.tm_hour as u32, tm.tm_min as u32)
}

/// The local date and time `seconds` after 1970.
// ponytail: with the distance to UTC of today, an hour off for a time of the other season. Windows has
// `SystemTimeToTzSpecificLocalTime` for the exact one.
#[cfg(windows)]
pub fn local_at(seconds: i64) -> Local {
    use logic::dates::{day_number, day_of};
    let (year, month, day, hour, minute) = local();
    let here = day_number((year, month, day)) * 1440 + i64::from(hour * 60 + minute);
    let start = day_number((1970, 1, 1)) * 1440;
    let utc = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64 / 60);
    // Zones are a quarter of an hour apart at the closest.
    let apart = (here - start - utc + 7).div_euclid(15) * 15;
    let at = start + seconds.div_euclid(60) + apart;
    let (year, month, day) = day_of(at.div_euclid(1440));
    let minutes = at.rem_euclid(1440) as u32;
    (year, month, day, minutes / 60, minutes % 60)
}

/// The local date and time now.
#[cfg(windows)]
fn local() -> Local {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        /// Fills a `SYSTEMTIME`: eight 16-bit words, year, month, day of the week, day, hour, minute,
        /// second, milliseconds.
        fn GetLocalTime(time: *mut [u16; 8]);
    }
    let mut now = [0u16; 8];
    // SAFETY: `GetLocalTime` fills the structure it is given, and does not fail.
    unsafe { GetLocalTime(&mut now) };
    (now[0] as i32, now[1] as u32, now[3] as u32, now[4] as u32, now[5] as u32)
}

/// Today's date in local time: year, month, day.
pub fn today() -> (i32, u32, u32) {
    let (year, month, day, _, _) = local();
    (year, month, day)
}

/// Local time, `09:05`: hours and minutes.
pub fn clock() -> (u32, u32) {
    let (_, _, _, hour, minute) = local();
    (hour, minute)
}

#[cfg(test)]
mod tests {
    use super::*;
    use logic::lang::date_name;

    #[test]
    fn names_the_day() {
        assert_eq!(date_name((2026, 1, 2)), "2026-01-02");
        let (year, month, day) = today();
        assert!(year >= 2026 && (1..=12).contains(&month) && (1..=31).contains(&day));
        // The local date is the one the system gives (give or take midnight, between the two reads).
        #[cfg(unix)]
        if let Ok(out) = std::process::Command::new("date").arg("+%F").output() {
            let system = String::from_utf8_lossy(&out.stdout).trim().to_string();
            assert!(system == date_name((year, month, day)) || system == date_name(today()));
        }
        // A time of the other season, and one before 1970.
        #[cfg(unix)]
        for seconds in [1_751_364_300, 1_735_725_900, -86_400] {
            if let Ok(out) =
                std::process::Command::new("date").args(["-d", &format!("@{seconds}"), "+%F %H:%M"]).output()
                && out.status.success()
            {
                let (y, m, d, hour, minute) = local_at(seconds);
                let ours = format!("{} {hour:02}:{minute:02}", date_name((y, m, d)));
                assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), ours);
            }
        }
    }
}
