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
