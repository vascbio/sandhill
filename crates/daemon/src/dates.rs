use chrono::{Datelike, NaiveDate};

pub(crate) const DAY_MS: i64 = 86_400_000;

/// The Gregorian date of a day counted from 1970-01-01.
pub(crate) fn utc_date(days: i64) -> (i64, u32, u32) {
    // The Gregorian calendar repeats every 400 years. Use one cycle so
    // timestamps outside Chrono's date range still have their old dates.
    const DAYS_PER_CYCLE: i64 = 146_097;
    let cycles = days.div_euclid(DAYS_PER_CYCLE);
    let day = days.rem_euclid(DAYS_PER_CYCLE) as i32;
    let date = NaiveDate::from_epoch_days(day).expect("a day in one cycle is in range");
    (
        i64::from(date.year()) + cycles * 400,
        date.month(),
        date.day(),
    )
}
