//! Conversion between console timer ticks, nanoseconds, and calendar dates.

const BUS_CLOCK_SPEED: u64 = 248_625_000;
const TIMER_CLOCK_SPEED: u64 = BUS_CLOCK_SPEED / 4;
const NANOSECONDS_PER_SECOND: u64 = 1_000_000_000;
const LONGEST_WAIT: u64 = 1 << 62;
const SECONDS_PER_DAY: i64 = 86_400;
const MONTH_LENGTHS: [i32; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CalendarTime {
    pub second: i32,
    pub minute: i32,
    pub hour: i32,
    pub day_of_month: i32,
    pub month: i32,
    pub year: i32,
    pub day_of_week: i32,
    pub day_of_year: i32,
    pub millisecond: i32,
    pub microsecond: i32,
}

/// Rounds down and stays well below the range of a tick count.
pub const fn nanoseconds_to_ticks(nanoseconds: u64) -> u64 {
    let seconds = nanoseconds / NANOSECONDS_PER_SECOND;
    if seconds >= LONGEST_WAIT / TIMER_CLOCK_SPEED {
        return LONGEST_WAIT;
    }
    seconds * TIMER_CLOCK_SPEED
        + (nanoseconds % NANOSECONDS_PER_SECOND) * TIMER_CLOCK_SPEED / NANOSECONDS_PER_SECOND
}

const fn is_leap_year(year: i64) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

/// Ticks count from 2000-01-01 00:00:00, which was a Saturday.
pub fn ticks_to_calendar(ticks: i64) -> CalendarTime {
    let clock = TIMER_CLOCK_SPEED as i64;
    let seconds = ticks.div_euclid(clock);
    let sub_second_ticks = ticks - seconds * clock;
    let total_days = seconds.div_euclid(SECONDS_PER_DAY);
    let second_of_day = seconds - total_days * SECONDS_PER_DAY;

    let mut time = CalendarTime {
        microsecond: (sub_second_ticks * 1_000_000 / clock % 1_000) as i32,
        millisecond: (sub_second_ticks * 1_000 / clock) as i32,
        second: (second_of_day % 60) as i32,
        minute: (second_of_day / 60 % 60) as i32,
        hour: (second_of_day / 3_600) as i32,
        day_of_week: ((total_days % 7 + 13) % 7) as i32,
        ..Default::default()
    };

    let mut year = 2000i64;
    let mut days = total_days;
    while days < 0 {
        year -= 1;
        days += if is_leap_year(year) { 366 } else { 365 };
    }
    loop {
        let length = if is_leap_year(year) { 366 } else { 365 };
        if days < length {
            break;
        }
        days -= length;
        year += 1;
    }
    time.year = year as i32;
    time.day_of_year = days as i32;

    let mut month = 0usize;
    while month < 11 {
        let length = i64::from(MONTH_LENGTHS[month] + i32::from(month == 1 && is_leap_year(year)));
        if days < length {
            break;
        }
        days -= length;
        month += 1;
    }
    time.month = month as i32;
    time.day_of_month = days as i32 + 1;
    time
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_and_leap_day_match_calendar() {
        let epoch = ticks_to_calendar(0);
        assert_eq!(
            (
                epoch.year,
                epoch.month,
                epoch.day_of_month,
                epoch.day_of_week
            ),
            (2000, 0, 1, 6)
        );
        let leap = ticks_to_calendar(59 * SECONDS_PER_DAY * TIMER_CLOCK_SPEED as i64);
        assert_eq!((leap.year, leap.month, leap.day_of_month), (2000, 1, 29));
        let before = ticks_to_calendar(-(SECONDS_PER_DAY * TIMER_CLOCK_SPEED as i64));
        assert_eq!(
            (
                before.year,
                before.month,
                before.day_of_month,
                before.day_of_week
            ),
            (1999, 11, 31, 5)
        );
    }

    #[test]
    fn nanoseconds_round_down_and_clamp() {
        assert_eq!(
            nanoseconds_to_ticks(NANOSECONDS_PER_SECOND),
            TIMER_CLOCK_SPEED
        );
        assert_eq!(
            nanoseconds_to_ticks(NANOSECONDS_PER_SECOND - 1),
            TIMER_CLOCK_SPEED - 1
        );
        assert!(nanoseconds_to_ticks(u64::MAX) < LONGEST_WAIT);
    }
}
