//! The Vietnamese lunar calendar, reckoned at UTC+7, by Hồ Ngọc Đức's published algorithm. It
//! can differ from the Chinese calendar by a day or a month. Before 1968 the calendars printed
//! in Vietnam were reckoned at UTC+8, so an old date can be off by a day.

use std::f64::consts::PI;

use chrono::{Datelike, NaiveDate};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LunarDate {
    pub day: u32,
    pub month: u32,
    /// The second month of that number in its year.
    pub leap: bool,
    pub year: i32,
}

/// Mean length of a lunar month, and the day of the new moon counted as number 0.
const MONTH: f64 = 29.530588853;
const EPOCH: f64 = 2415021.076998695;
const HOURS_FROM_UTC: f64 = 7.0;

pub fn from_solar(date: NaiveDate) -> LunarDate {
    let day_number = julian_day(date);
    // The mean length only estimates which month it is; near a new moon it can be one off.
    let mut k = ((day_number as f64 - EPOCH) / MONTH).floor() as i64 + 2;
    let mut month_start = new_moon(k);
    while month_start > day_number {
        k -= 1;
        month_start = new_moon(k);
    }
    let mut year = date.year();
    let mut start = month_eleven(year);
    let mut end = start;
    if start >= month_start {
        start = month_eleven(year - 1);
    } else {
        year += 1;
        end = month_eleven(year);
    }
    let months_in = (month_start - start) / 29;
    let mut month = months_in + 11;
    let mut leap = false;
    if end - start > 365 {
        let leap_at = leap_offset(start);
        if months_in >= leap_at {
            month = months_in + 10;
            leap = months_in == leap_at;
        }
    }
    if month > 12 {
        month -= 12;
    }
    if month >= 11 && months_in < 4 {
        year -= 1;
    }
    LunarDate {
        day: (day_number - month_start + 1) as u32,
        month: month as u32,
        leap,
        year,
    }
}

/// `None` when the lunar year has no such day or leap month.
pub fn to_solar(lunar: LunarDate) -> Option<NaiveDate> {
    let LunarDate {
        day,
        month,
        leap,
        year,
    } = lunar;
    if !(1..=30).contains(&day) || !(1..=12).contains(&month) || !(1800..=2199).contains(&year) {
        return None;
    }
    let first = if month < 11 { year - 1 } else { year };
    let (start, end) = (month_eleven(first), month_eleven(first + 1));
    let k = (0.5 + (start as f64 - EPOCH) / MONTH).floor() as i64;
    let mut offset = (i64::from(month) + 1) % 12;
    if end - start > 365 {
        let leap_at = leap_offset(start);
        if leap && i64::from(month) != (leap_at + 9) % 12 + 1 {
            return None;
        }
        if leap || offset >= leap_at {
            offset += 1;
        }
    } else if leap {
        return None;
    }
    let date = from_julian_day(new_moon(k + offset) + i64::from(day) - 1)?;
    // Day 30 of a 29-day month lands in the next one.
    (from_solar(date) == lunar).then_some(date)
}

/// The next day on or after `from` that is `day`/`month` of a lunar year. A month without a day
/// 30 keeps the anniversary on its last day.
pub fn next_anniversary(day: u32, month: u32, from: NaiveDate) -> Option<NaiveDate> {
    let year = from_solar(from).year;
    (year..=year + 1)
        .filter_map(|year| {
            let on = |day| {
                to_solar(LunarDate {
                    day,
                    month,
                    leap: false,
                    year,
                })
            };
            on(day).or_else(|| if day == 30 { on(29) } else { None })
        })
        .find(|date| *date >= from)
}

fn julian_day(date: NaiveDate) -> i64 {
    i64::from(date.num_days_from_ce()) + 1_721_425
}

fn from_julian_day(day: i64) -> Option<NaiveDate> {
    NaiveDate::from_num_days_from_ce_opt(i32::try_from(day - 1_721_425).ok()?)
}

/// The day of the `k`-th new moon since 1900.
fn new_moon(k: i64) -> i64 {
    let k = k as f64;
    let t = k / 1236.85;
    let (t2, t3) = (t * t, t * t * t);
    let sin = |degrees: f64| (degrees * PI / 180.0).sin();
    let mean = 2415020.75933 + 29.53058868 * k + 0.0001178 * t2 - 0.000000155 * t3
        + 0.00033 * sin(166.56 + 132.87 * t - 0.009173 * t2);
    let m = 359.2242 + 29.10535608 * k - 0.0000333 * t2 - 0.00000347 * t3;
    let mpr = 306.0253 + 385.81691806 * k + 0.0107306 * t2 + 0.00001236 * t3;
    let f = 21.2964 + 390.67050646 * k - 0.0016528 * t2 - 0.00000239 * t3;
    let correction = (0.1734 - 0.000393 * t) * sin(m) + 0.0021 * sin(2.0 * m) - 0.4068 * sin(mpr)
        + 0.0161 * sin(2.0 * mpr)
        - 0.0004 * sin(3.0 * mpr)
        + 0.0104 * sin(2.0 * f)
        - 0.0051 * sin(m + mpr)
        - 0.0074 * sin(m - mpr)
        + 0.0004 * sin(2.0 * f + m)
        - 0.0004 * sin(2.0 * f - m)
        - 0.0006 * sin(2.0 * f + mpr)
        + 0.0010 * sin(2.0 * f - mpr)
        + 0.0005 * sin(2.0 * mpr + m);
    let delta_t = if t < -11.0 {
        0.001 + 0.000839 * t + 0.0002261 * t2 - 0.00000845 * t3 - 0.000000081 * t * t3
    } else {
        -0.000278 + 0.000265 * t + 0.000262 * t2
    };
    (mean + correction - delta_t + 0.5 + HOURS_FROM_UTC / 24.0).floor() as i64
}

/// Which twelfth of the ecliptic the sun is in at midnight of `day`, from 0 at the March equinox.
fn sun_sector(day: i64) -> i64 {
    let t = (day as f64 - 2451545.5 - HOURS_FROM_UTC / 24.0) / 36525.0;
    let t2 = t * t;
    let sin = |degrees: f64| (degrees * PI / 180.0).sin();
    let m = 357.52910 + 35999.05030 * t - 0.0001559 * t2 - 0.00000048 * t * t2;
    let longitude = 280.46645
        + 36000.76983 * t
        + 0.0003032 * t2
        + (1.914600 - 0.004817 * t - 0.000014 * t2) * sin(m)
        + (0.019993 - 0.000101 * t) * sin(2.0 * m)
        + 0.000290 * sin(3.0 * m);
    (longitude.rem_euclid(360.0) / 30.0).floor() as i64
}

/// The first day of the lunar month holding the winter solstice of `year`.
fn month_eleven(year: i32) -> i64 {
    let year_end = NaiveDate::from_ymd_opt(year, 12, 31).map_or(0, julian_day);
    let k = ((year_end - 2415021) as f64 / MONTH).floor() as i64;
    let start = new_moon(k);
    if sun_sector(start) >= 9 {
        new_moon(k - 1)
    } else {
        start
    }
}

/// How many months after month eleven the leap month comes.
fn leap_offset(start: i64) -> i64 {
    let k = ((start as f64 - EPOCH) / MONTH + 0.5).floor() as i64;
    let mut last = sun_sector(new_moon(k + 1));
    for i in 2..14 {
        let sector = sun_sector(new_moon(k + i));
        if sector == last {
            return i - 1;
        }
        last = sector;
    }
    13
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn new_year_falls_where_vietnamese_calendars_print_it() {
        // 1985, 2007 and 2030 differ from the Chinese calendar.
        for (y, m, day) in [
            (1968, 1, 29),
            (1975, 2, 11),
            (1985, 1, 21),
            (2000, 2, 5),
            (2007, 2, 17),
            (2021, 2, 12),
            (2025, 1, 29),
            (2026, 2, 17),
            (2027, 2, 6),
            (2030, 2, 2),
        ] {
            let new_year = LunarDate {
                day: 1,
                month: 1,
                leap: false,
                year: y,
            };
            assert_eq!(from_solar(d(y, m, day)), new_year);
            assert_eq!(to_solar(new_year), Some(d(y, m, day)));
        }
    }

    #[test]
    fn leap_months_are_told_apart() {
        let leap = |year, month| {
            to_solar(LunarDate {
                day: 1,
                month,
                leap: true,
                year,
            })
        };
        assert_eq!(leap(2023, 2), Some(d(2023, 3, 22)));
        assert_eq!(leap(2025, 6), Some(d(2025, 7, 25)));
        assert_eq!(leap(2025, 5), None);
        assert_eq!(leap(2026, 6), None);
    }

    #[test]
    fn every_day_of_two_centuries_converts_there_and_back() {
        let mut day = d(1901, 1, 1);
        while day < d(2100, 1, 1) {
            assert_eq!(to_solar(from_solar(day)), Some(day), "{day}");
            day = day.succ_opt().unwrap();
        }
    }

    #[test]
    fn a_death_anniversary_comes_round_every_lunar_year() {
        // Died on 12/3/2021, the 29th of the first month.
        let died = from_solar(d(2021, 3, 12));
        assert_eq!((died.day, died.month), (29, 1));
        let next = |from| next_anniversary(29, 1, from);
        assert_eq!(next(d(2026, 12, 23)), Some(d(2027, 3, 6)));
        assert_eq!(next(d(2027, 3, 6)), Some(d(2027, 3, 6)));
        assert!(next(d(2027, 3, 7)).unwrap() > d(2028, 1, 1));
        // The last month has 29 days in some years.
        for year in 2020..2040 {
            assert!(next_anniversary(30, 12, d(year, 6, 1)).is_some());
        }
    }
}
