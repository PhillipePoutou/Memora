use super::timetable::ClockTime;
use chrono::{DateTime, NaiveDate, TimeDelta, TimeZone as _};
use std::{fmt, str::FromStr};

/// Fuseau IANA du profil, vérifié avec une base embarquée identique sur tous les OS.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimeZone(chrono_tz::Tz);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnknownTimeZone;

impl TimeZone {
    pub fn name(&self) -> &'static str {
        self.0.name()
    }

    /// Date civile dans ce fuseau à un instant donné en secondes Unix.
    pub fn date_at(&self, utc_seconds: i64) -> Option<NaiveDate> {
        let instant = DateTime::from_timestamp(utc_seconds, 0)?;
        Some(instant.with_timezone(&self.0).date_naive())
    }

    /// Instant Unix d'une heure de l'horloge de ce fuseau. Une heure sautée au
    /// passage à l'heure d'été vaut une heure plus tard, une heure répétée à l'automne
    /// sa première occurrence. `None` pour un jour que le fuseau a entièrement sauté.
    pub fn instant(&self, date: NaiveDate, time: ClockTime) -> Option<i64> {
        let minutes = u32::from(time.minutes());
        let local = date.and_hms_opt(minutes / 60, minutes % 60, 0)?;
        // Antarctica/Troll saute deux heures.
        [0, 1, 2].into_iter().find_map(|later| {
            let shifted = local.checked_add_signed(TimeDelta::hours(later))?;
            Some(self.0.from_local_datetime(&shifted).earliest()?.timestamp())
        })
    }
}

impl FromStr for TimeZone {
    type Err = UnknownTimeZone;
    fn from_str(name: &str) -> Result<Self, Self::Err> {
        name.parse().map(Self).map_err(|_| UnknownTimeZone)
    }
}

impl fmt::Display for UnknownTimeZone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("fuseau horaire inconnu")
    }
}

impl std::error::Error for UnknownTimeZone {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_times_survive_both_time_changes() {
        let paris: TimeZone = "Europe/Paris".parse().unwrap();
        let utc = |day: &str, time: &str| {
            let instant = paris.instant(day.parse().unwrap(), time.parse().unwrap());
            DateTime::from_timestamp(instant.unwrap(), 0)
                .unwrap()
                .naive_utc()
                .to_string()
        };
        assert_eq!(utc("2026-03-28", "02:30"), "2026-03-28 01:30:00");
        // 02:30 n'existe pas le 29 mars : 03:30, heure d'été.
        assert_eq!(utc("2026-03-29", "02:30"), "2026-03-29 01:30:00");
        assert_eq!(utc("2026-03-30", "02:30"), "2026-03-30 00:30:00");
        // 02:30 a lieu deux fois le 25 octobre : la première.
        assert_eq!(utc("2026-10-25", "02:30"), "2026-10-25 00:30:00");
    }

    #[test]
    fn accepts_only_iana_names() {
        assert_eq!(
            "Indian/Reunion".parse::<TimeZone>().unwrap().name(),
            "Indian/Reunion"
        );
        for unknown in ["", "Paris", "Europe/Atlantide"] {
            assert_eq!(unknown.parse::<TimeZone>(), Err(UnknownTimeZone));
        }
    }
}
