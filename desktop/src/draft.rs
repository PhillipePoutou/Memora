//! Saisie d'un profil ou d'un cours, avant toute vérification par le cœur.
use chrono::NaiveDate;
use memora::domain::{
    preferences::Preferences,
    profile::{Invalid, ProfileDetails},
    program::{CollegeGrade, LyceeGrade, LyceeTrack, MedicineStage, Program},
    time_zone::UnknownTimeZone,
    timetable::ClockTime,
};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    College,
    Lycee,
    Medicine,
    Other,
}

impl Stage {
    pub const ALL: [Self; 4] = [Self::College, Self::Lycee, Self::Medicine, Self::Other];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Medicine {
    Pass,
    Las,
    Year,
}

impl Medicine {
    pub const ALL: [Self; 3] = [Self::Pass, Self::Las, Self::Year];
}

/// Choix faits dans le formulaire. Passer d'un niveau à l'autre n'en perd aucun.
#[derive(Debug, Clone, Default)]
pub struct Choices {
    pub stage: Option<Stage>,
    pub college: Option<CollegeGrade>,
    pub lycee: Option<LyceeGrade>,
    pub track: Option<LyceeTrack>,
    pub medicine: Option<Medicine>,
}

/// Textes saisis, tels quels.
#[derive(Debug, Clone, Default)]
pub struct Texts {
    pub name: String,
    pub specialties: String,
    pub medicine_year: String,
    pub course: String,
    pub course_year: String,
    pub modules: String,
    pub establishment: String,
    pub time_zone: String,
}

#[derive(Debug, PartialEq)]
pub enum Unusable {
    Invalid(Invalid),
    TimeZone(UnknownTimeZone),
}

/// Le nom vide ou le niveau absent sont laissés au cœur, qui les refuse.
pub fn details(choices: &Choices, texts: Texts) -> Result<ProfileDetails, Unusable> {
    Ok(ProfileDetails {
        program: program(choices, &texts)?,
        time_zone: texts.time_zone.trim().parse().map_err(Unusable::TimeZone)?,
        name: texts.name,
        establishment: Some(texts.establishment),
        preferences: Preferences::default(),
    })
}

fn program(choices: &Choices, texts: &Texts) -> Result<Option<Program>, Unusable> {
    let Some(stage) = choices.stage else {
        return Ok(None);
    };
    Ok(match stage {
        Stage::College => choices.college.map(Program::College),
        Stage::Lycee => choices.lycee.map(|grade| Program::Lycee {
            grade,
            track: choices.track,
            specialties: list(&texts.specialties),
        }),
        Stage::Medicine => match choices.medicine {
            None => None,
            Some(Medicine::Pass) => Some(MedicineStage::Pass),
            Some(Medicine::Las) => Some(MedicineStage::Las),
            Some(Medicine::Year) => {
                let year = texts.medicine_year.trim().parse();
                let year = year.map_err(|_| Unusable::Invalid(Invalid::StudyYear))?;
                Some(MedicineStage::Year(year))
            }
        }
        .map(Program::Medicine),
        Stage::Other => Some(Program::Other {
            course: texts.course.clone(),
            year: Some(texts.course_year.clone()),
            modules: list(&texts.modules),
        }),
    })
}

/// Date saisie en JJ/MM/AAAA. L'année a quatre chiffres : « 26 » serait l'an 26.
pub fn date(text: &str) -> Option<NaiveDate> {
    let mut parts = text.trim().split(['/', '-', '.']);
    let mut number = |digits: std::ops::RangeInclusive<usize>| {
        let part = parts.next()?.trim();
        let plain = digits.contains(&part.len()) && part.bytes().all(|b| b.is_ascii_digit());
        plain.then(|| part.parse::<u32>().ok()).flatten()
    };
    let (day, month, year) = (number(1..=2)?, number(1..=2)?, number(4..=4)?);
    let date = NaiveDate::from_ymd_opt(i32::try_from(year).ok()?, month, day);
    date.filter(|_| parts.next().is_none())
}

/// Nombre positif à deux décimales au plus, en centièmes : « 12,5 » vaut 1250. Le point est
/// accepté comme la virgule.
pub fn hundredths(text: &str) -> Option<u32> {
    let text = text.trim();
    let (units, rest) = text.split_once([',', '.']).unwrap_or((text, "0"));
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    if !digits(units) || !digits(rest) || rest.len() > 2 {
        return None;
    }
    let rest: u32 = format!("{rest:0<2}").parse().ok()?;
    units
        .parse::<u32>()
        .ok()?
        .checked_mul(100)?
        .checked_add(rest)
}

/// Heure saisie : « 8:00 », « 08:00 » ou « 8h30 ». « 8h » vaut 8 h pile.
pub fn clock(text: &str) -> Option<ClockTime> {
    let (hours, minutes) = text.trim().split_once([':', 'h', 'H'])?;
    let hour_only = minutes.is_empty() && text.trim().ends_with(['h', 'H']);
    if hours.is_empty() {
        return None;
    }
    let minutes = if hour_only { "00" } else { minutes };
    format!("{hours:0>2}:{minutes}").parse().ok()
}

/// Notions séparées par des points-virgules : une virgule sert souvent dans un titre.
pub fn notions(text: &str) -> Vec<String> {
    let titles = text.split(';').map(str::trim);
    titles
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
        .collect()
}

fn list(text: &str) -> Vec<String> {
    text.split(',').map(str::to_owned).collect()
}

impl fmt::Display for Unusable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(cause) => cause.fmt(f),
            Self::TimeZone(cause) => cause.fmt(f),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts() -> Texts {
        Texts {
            name: "Alix".into(),
            time_zone: " Europe/Paris ".into(),
            ..Texts::default()
        }
    }

    fn program_of(choices: Choices, texts: Texts) -> Option<Program> {
        details(&choices, texts).unwrap().program
    }

    #[test]
    fn only_the_chosen_stage_is_kept() {
        let mut choices = Choices {
            stage: Some(Stage::Lycee),
            college: Some(CollegeGrade::Troisieme),
            lycee: Some(LyceeGrade::Premiere),
            ..Choices::default()
        };
        let mut texts = texts();
        texts.specialties = "Maths,NSI".into();
        assert_eq!(
            program_of(choices.clone(), texts.clone()),
            Some(Program::Lycee {
                grade: LyceeGrade::Premiere,
                track: None,
                specialties: vec!["Maths".into(), "NSI".into()],
            })
        );
        choices.stage = Some(Stage::College);
        assert_eq!(
            program_of(choices, texts),
            Some(Program::College(CollegeGrade::Troisieme))
        );
    }

    #[test]
    fn an_unfinished_choice_leaves_the_level_missing() {
        for stage in [
            None,
            Some(Stage::College),
            Some(Stage::Lycee),
            Some(Stage::Medicine),
        ] {
            let choices = Choices {
                stage,
                ..Choices::default()
            };
            assert_eq!(program_of(choices, texts()), None);
        }
    }

    #[test]
    fn only_a_complete_french_date_is_read() {
        for text in ["23/12/2026", " 23-12-2026 ", "23.12.2026"] {
            assert_eq!(date(text), NaiveDate::from_ymd_opt(2026, 12, 23), "{text}");
        }
        assert_eq!(date("1/2/2027"), NaiveDate::from_ymd_opt(2027, 2, 1));
        for text in [
            "",
            "demain",
            "23/12",
            "23/12/26",
            "31/02/2027",
            "2026-12-23",
            "23/12/2026/1",
            "+1/2/2027",
        ] {
            assert_eq!(date(text), None, "{text}");
        }
    }

    #[test]
    fn a_decimal_is_read_in_hundredths() {
        for (text, value) in [("20", 2000), (" 12,5 ", 1250), ("0.05", 5), ("0", 0)] {
            assert_eq!(hundredths(text), Some(value), "{text}");
        }
        for text in [
            "", ",5", "5,", "-1", "+1", "1,234", "douze", "1 000", "99999999",
        ] {
            assert_eq!(hundredths(text), None, "{text}");
        }
    }

    #[test]
    fn a_time_is_read_with_a_colon_or_an_h() {
        for (text, read) in [("8:00", "08:00"), (" 08h30 ", "08:30"), ("14H", "14:00")] {
            assert_eq!(clock(text).map(|t| t.to_string()).as_deref(), Some(read));
        }
        for text in ["", "8", "24:00", "8:5", "8:60", ":00", "h", "8:"] {
            assert_eq!(clock(text), None, "{text}");
        }
    }

    #[test]
    fn empty_notions_are_ignored() {
        assert_eq!(
            notions(" Somme ; ; Produit, quotient;"),
            ["Somme", "Produit, quotient"]
        );
        assert!(notions("  ").is_empty());
    }

    #[test]
    fn unreadable_text_is_refused() {
        let choices = Choices {
            stage: Some(Stage::Medicine),
            medicine: Some(Medicine::Year),
            ..Choices::default()
        };
        for year in ["", "deux", "-1", "999"] {
            let mut texts = texts();
            texts.medicine_year = year.into();
            assert_eq!(
                details(&choices, texts),
                Err(Unusable::Invalid(Invalid::StudyYear))
            );
        }
        let mut texts = texts();
        texts.time_zone = "Paris".into();
        assert_eq!(
            details(&Choices::default(), texts),
            Err(Unusable::TimeZone(UnknownTimeZone))
        );
    }
}
