//! Date civile du profil, sans heure ni fuseau.
use super::profile::Invalid;
use chrono::NaiveDate;
use std::{fmt, str::FromStr};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date(NaiveDate);

/// Seule la forme AAAA-MM-JJ d'un jour du calendrier est acceptée.
impl FromStr for Date {
    type Err = Invalid;
    fn from_str(text: &str) -> Result<Self, Invalid> {
        let shaped = text.len() == 10
            && text.bytes().enumerate().all(|(i, b)| match i {
                4 | 7 => b == b'-',
                _ => b.is_ascii_digit(),
            });
        if !shaped {
            return Err(Invalid::Date);
        }
        NaiveDate::parse_from_str(text, "%Y-%m-%d")
            .map(Self)
            .map_err(|_| Invalid::Date)
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // AAAA-MM-JJ pour les années à quatre chiffres, les seules acceptées.
        fmt::Display::fmt(&self.0, f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_existing_days_written_in_full() {
        for day in ["2026-12-23", "2028-02-29", "0001-01-01", "9999-12-31"] {
            assert_eq!(day.parse::<Date>().unwrap().to_string(), day);
        }
        for refused in [
            "",
            "2026-02-29",
            "2026-13-01",
            "2026-00-10",
            "2026-1-05",
            "23/12/2026",
            "2026-12-23T08:00",
            "+2026-12-2",
            " 2026-12-2",
        ] {
            assert_eq!(refused.parse::<Date>(), Err(Invalid::Date), "{refused}");
        }
    }
}
