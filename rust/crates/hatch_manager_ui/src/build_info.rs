//! Which build this is, for the title bar, in the same words as Spatial Drawing Board's.

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Clock {
    year: u16,
    month: u16,
    weekday: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    milliseconds: u16,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn FileTimeToSystemTime(file_time: *const u64, clock: *mut Clock) -> i32;
    fn SystemTimeToTzSpecificLocalTime(zone: *const u8, from: *const Clock, to: *mut Clock) -> i32;
}

/// Such as `main@abc1234 · built 12/26/2026 5:46 PM`, in the time of this PC.
pub fn line() -> String {
    let built = env!("HATCH_BUILT").parse().ok().and_then(local_time);
    let build = concat!(env!("HATCH_BRANCH"), "@", env!("HATCH_COMMIT"));
    match built {
        Some(time) => format!("{build} \u{b7} built {}", words(time)),
        None => build.to_owned(),
    }
}

/// The time here at `seconds` after the start of 1970.
fn local_time(seconds: u64) -> Option<Clock> {
    // Windows counts tenths of a microsecond from the year 1601.
    let ticks = seconds
        .checked_add(11_644_473_600)?
        .checked_mul(10_000_000)?;
    let (mut world, mut here) = (Clock::default(), Clock::default());
    // SAFETY: every pointer is to a value of the size Windows asks for. No zone means this PC's.
    let known = unsafe {
        FileTimeToSystemTime(&ticks, &mut world) != 0
            && SystemTimeToTzSpecificLocalTime(std::ptr::null(), &world, &mut here) != 0
    };
    known.then_some(here)
}

fn words(time: Clock) -> String {
    let half = if time.hour < 12 { "AM" } else { "PM" };
    let hour = match time.hour % 12 {
        0 => 12,
        hour => hour,
    };
    format!(
        "{}/{}/{} {hour}:{:02} {half}",
        time.month, time.day, time.year, time.minute
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_has_twelve_hours() {
        let at = |hour, minute| {
            words(Clock {
                year: 2026,
                month: 12,
                day: 6,
                hour,
                minute,
                ..Default::default()
            })
        };
        assert_eq!(at(0, 5), "12/6/2026 12:05 AM");
        assert_eq!(at(12, 0), "12/6/2026 12:00 PM");
        assert_eq!(at(17, 46), "12/6/2026 5:46 PM");
    }

    #[test]
    fn windows_knows_the_day() {
        // Noon in London, so the same day from Hawaii to Japan.
        let time = local_time(1_798_286_400).unwrap();
        assert_eq!((time.year, time.month, time.day), (2026, 12, 26));
        assert!(line().contains(" built "), "{}", line());
    }
}
