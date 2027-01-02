//! Pure civil-time and explicit-offset timezone resolution for schedules.
//!
//! No system timezone database, clock or external datetime dependency is used.
//! A timezone is a fixed base offset plus a bounded ordered list of explicit
//! UTC transitions. Local wall-clock times that fall into a spring-forward gap
//! resolve as `Skipped`; repeated fall-back local times resolve as `Ambiguous`
//! with every real UTC occurrence listed.

use serde::{Deserialize, Serialize};

use super::types::{
    MAX_SCHEDULE_TIMEZONE_OFFSET_MINUTES, MAX_SCHEDULE_TIMEZONE_TRANSITIONS, ScheduleWeekday,
    SnapshotScheduleError,
};

pub(crate) const DAY_MS: i64 = 86_400_000;

/// One explicit UTC offset transition. The `offset_after_minutes` applies at
/// and after `at_utc_ms`; the previous offset applies strictly before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleTimezoneTransition {
    pub at_utc_ms: u64,
    pub offset_before_minutes: i16,
    pub offset_after_minutes: i16,
}

/// Fixed base offset plus bounded explicit DST/offset transitions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotScheduleTimezone {
    pub base_offset_minutes: i16,
    pub transitions: Vec<ScheduleTimezoneTransition>,
}

impl SnapshotScheduleTimezone {
    /// A fixed-offset timezone with no transitions.
    pub fn fixed(base_offset_minutes: i16) -> Result<Self, SnapshotScheduleError> {
        let timezone = Self {
            base_offset_minutes,
            transitions: Vec::new(),
        };
        timezone.validate()?;
        Ok(timezone)
    }

    /// Validate offsets, ordering, continuity and transition count.
    pub fn validate(&self) -> Result<(), SnapshotScheduleError> {
        validate_offset(self.base_offset_minutes)?;
        if self.transitions.len() > MAX_SCHEDULE_TIMEZONE_TRANSITIONS {
            return Err(SnapshotScheduleError::TooManyTimezoneTransitions {
                count: self.transitions.len(),
                max: MAX_SCHEDULE_TIMEZONE_TRANSITIONS,
            });
        }
        let mut expected_before = self.base_offset_minutes;
        let mut previous_at = None;
        for (index, transition) in self.transitions.iter().enumerate() {
            validate_offset(transition.offset_before_minutes)?;
            validate_offset(transition.offset_after_minutes)?;
            if previous_at.is_some_and(|previous| transition.at_utc_ms <= previous) {
                return Err(SnapshotScheduleError::TimezoneTransitionOrder { index });
            }
            if transition.offset_before_minutes != expected_before {
                return Err(SnapshotScheduleError::TimezoneTransitionDiscontinuity { index });
            }
            if transition.offset_after_minutes == transition.offset_before_minutes {
                return Err(SnapshotScheduleError::TimezoneTransitionNoChange { index });
            }
            previous_at = Some(transition.at_utc_ms);
            expected_before = transition.offset_after_minutes;
        }
        Ok(())
    }

    /// Offset in minutes east of UTC at a UTC instant.
    #[must_use]
    pub fn offset_at(&self, utc_ms: u64) -> i16 {
        let reached = self
            .transitions
            .partition_point(|transition| transition.at_utc_ms <= utc_ms);
        reached
            .checked_sub(1)
            .and_then(|index| self.transitions.get(index))
            .map_or(self.base_offset_minutes, |transition| {
                transition.offset_after_minutes
            })
    }

    /// Resolve a local wall-clock millisecond value (civil epoch millis) to
    /// real UTC instants, or a typed skipped/ambiguous outcome.
    #[must_use]
    pub fn resolve_local_wall_time(&self, local_wall_ms: i64) -> LocalWallTimeResolution {
        let mut candidates = Vec::new();
        for offset in self.candidate_offsets() {
            let delta = i128::from(offset) * 60_000;
            let utc = i128::from(local_wall_ms) - delta;
            let Ok(utc) = u64::try_from(utc) else {
                continue;
            };
            if self.offset_at(utc) == offset && !candidates.contains(&utc) {
                candidates.push(utc);
            }
        }
        candidates.sort_unstable();
        if candidates.is_empty() {
            return LocalWallTimeResolution::Skipped {
                next_valid_utc_ms: self.skipped_transition_utc(local_wall_ms),
            };
        }
        if candidates.len() == 1
            && let Some(utc_ms) = candidates.first().copied()
        {
            return LocalWallTimeResolution::Unique { utc_ms };
        }
        LocalWallTimeResolution::Ambiguous {
            occurrences_utc_ms: candidates,
        }
    }

    fn candidate_offsets(&self) -> Vec<i16> {
        let mut offsets = vec![self.base_offset_minutes];
        for transition in &self.transitions {
            for offset in [
                transition.offset_before_minutes,
                transition.offset_after_minutes,
            ] {
                if !offsets.contains(&offset) {
                    offsets.push(offset);
                }
            }
        }
        offsets
    }

    fn skipped_transition_utc(&self, local_wall_ms: i64) -> Option<u64> {
        for transition in &self.transitions {
            if transition.offset_after_minutes <= transition.offset_before_minutes {
                continue;
            }
            let before = i128::from(transition.at_utc_ms)
                + i128::from(transition.offset_before_minutes) * 60_000;
            let after = i128::from(transition.at_utc_ms)
                + i128::from(transition.offset_after_minutes) * 60_000;
            let target = i128::from(local_wall_ms);
            if target >= before && target < after {
                return Some(transition.at_utc_ms);
            }
        }
        None
    }
}

/// Outcome of mapping a local wall-clock time to UTC.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LocalWallTimeResolution {
    Unique {
        utc_ms: u64,
    },
    Skipped {
        /// Transition instant when the local clock jumps forward, if a
        /// spring-forward transition caused the gap.
        next_valid_utc_ms: Option<u64>,
    },
    Ambiguous {
        /// Every real UTC instant in ascending order.
        occurrences_utc_ms: Vec<u64>,
    },
}

fn validate_offset(offset_minutes: i16) -> Result<(), SnapshotScheduleError> {
    if offset_minutes.unsigned_abs() > MAX_SCHEDULE_TIMEZONE_OFFSET_MINUTES.unsigned_abs() {
        return Err(SnapshotScheduleError::InvalidTimezoneOffset { offset_minutes });
    }
    Ok(())
}

/// Build local civil epoch milliseconds for a calendar date and local time.
pub fn schedule_local_wall_ms(
    year: i32,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
) -> Result<i64, SnapshotScheduleError> {
    if !(1900..=9999).contains(&year) || !is_valid_date(year, month, day) {
        return Err(SnapshotScheduleError::InvalidLocalDate { year, month, day });
    }
    if hour > 23 || minute > 59 {
        return Err(SnapshotScheduleError::InvalidLocalTimeComponents { hour, minute });
    }
    let days = days_from_civil(year, month, day);
    let local = i128::from(days) * i128::from(DAY_MS)
        + i128::from(hour) * 3_600_000
        + i128::from(minute) * 60_000;
    i64::try_from(local).map_err(|_| SnapshotScheduleError::TimestampOutOfRange)
}

pub(crate) fn days_from_civil(year: i32, month: u8, day: u8) -> i64 {
    let year = i64::from(year) - i64::from(month <= 2);
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let month_prime = i64::from(month) + if month > 2 { -3 } else { 9 };
    let day_of_year = (153 * month_prime + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn is_leap_year(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

fn is_valid_date(year: i32, month: u8, day: u8) -> bool {
    (1..=12).contains(&month) && day >= 1 && day <= days_in_month(year, month)
}

/// Local civil day serial (days since 1970-01-01) at a UTC instant.
pub(crate) fn local_day_serial_at(
    timezone: &SnapshotScheduleTimezone,
    utc_ms: u64,
) -> Result<i64, SnapshotScheduleError> {
    let offset_ms = i128::from(timezone.offset_at(utc_ms)) * 60_000;
    let local = i128::from(utc_ms) + offset_ms;
    let days = local.div_euclid(i128::from(DAY_MS));
    i64::try_from(days).map_err(|_| SnapshotScheduleError::TimestampOutOfRange)
}

/// Local wall-clock epoch milliseconds for a civil day and local time.
pub(crate) fn local_wall_ms_for_day(
    day_serial: i64,
    hour: u8,
    minute: u8,
) -> Result<i64, SnapshotScheduleError> {
    let local = i128::from(day_serial) * i128::from(DAY_MS)
        + i128::from(hour) * 3_600_000
        + i128::from(minute) * 60_000;
    i64::try_from(local).map_err(|_| SnapshotScheduleError::TimestampOutOfRange)
}

/// Typed weekday helper used by cadence checks.
pub(crate) fn weekday_for_day_serial(day_serial: i64) -> ScheduleWeekday {
    let index = (day_serial.rem_euclid(7) + 3).rem_euclid(7);
    let index = u8::try_from(index).unwrap_or(0);
    ScheduleWeekday::from_index(index).unwrap_or(ScheduleWeekday::Monday)
}
