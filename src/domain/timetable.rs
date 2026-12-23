//! Emploi du temps scolaire : créneaux hebdomadaires, semaines A et B, exceptions
//! datées et vues par jour. Rien ici ne touche aux cours à réviser ni aux J.
//!
//! Les heures sont celles de l'horloge du profil et les dates sont civiles :
//! aucune conversion en UTC, donc un changement d'heure ne déplace rien.
//!
//! Alternance A/B : un repère dit quelle lettre porte une semaine (du lundi au
//! dimanche). On compte ensuite les semaines civiles depuis ce repère, sans les
//! numéros de semaine, qui cassent l'alternance après une année à 53 semaines.
use super::{
    color::Color,
    exam::{Exam, ExamId, ExamKind, ExamState},
    profile::Invalid,
    program::text,
    subject::{Subject, SubjectId},
};
use chrono::{Datelike, Days, NaiveDate};
use std::{collections::BTreeMap, fmt, str::FromStr};

pub use chrono::Weekday;

/// Identifiant stable d'un créneau.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SlotId(String);

impl SlotId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Heure d'horloge, à la minute, de 00:00 à 23:59.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ClockTime(u16);

impl ClockTime {
    pub fn from_minutes(minutes: u16) -> Result<Self, Invalid> {
        if minutes < 24 * 60 {
            Ok(Self(minutes))
        } else {
            Err(Invalid::Time)
        }
    }
    /// Minutes écoulées depuis minuit sur l'horloge.
    pub fn minutes(self) -> u16 {
        self.0
    }
}

/// Lit la forme `HH:MM`, celle du port scolaire.
impl FromStr for ClockTime {
    type Err = Invalid;
    fn from_str(text: &str) -> Result<Self, Invalid> {
        let two = |part: &str| {
            (part.len() == 2 && part.bytes().all(|b| b.is_ascii_digit()))
                .then(|| part.parse::<u16>().ok())
                .flatten()
                .ok_or(Invalid::Time)
        };
        let (hours, minutes) = text.split_once(':').ok_or(Invalid::Time)?;
        match (two(hours)?, two(minutes)?) {
            (hours @ 0..24, minutes @ 0..60) => Ok(Self(hours * 60 + minutes)),
            _ => Err(Invalid::Time),
        }
    }
}

impl fmt::Display for ClockTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:02}:{:02}", self.0 / 60, self.0 % 60)
    }
}

/// Début et fin le même jour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hours {
    start: ClockTime,
    end: ClockTime,
}

impl Hours {
    pub fn new(start: ClockTime, end: ClockTime) -> Result<Self, Invalid> {
        if start < end {
            Ok(Self { start, end })
        } else {
            Err(Invalid::Hours)
        }
    }
    pub fn start(self) -> ClockTime {
        self.start
    }
    pub fn end(self) -> ClockTime {
        self.end
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeekLetter {
    A,
    B,
}

impl WeekLetter {
    fn other(self) -> Self {
        match self {
            Self::A => Self::B,
            Self::B => Self::A,
        }
    }
}

/// Lundi de la semaine d'une date.
pub fn monday_of(date: NaiveDate) -> NaiveDate {
    // Le premier jour représentable en AAAA-MM-JJ, 0001-01-01, est un lundi.
    date - Days::new(date.weekday().num_days_from_monday().into())
}

/// « La semaine de ce lundi est une semaine A (ou B). »
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WeekReference {
    pub monday: NaiveDate,
    pub letter: WeekLetter,
}

/// Repères d'un profil. Chacun vaut jusqu'au suivant et le premier vaut aussi pour
/// les semaines qui le précèdent. Un repère ajouté après le premier recale
/// l'alternance, après des vacances, sans réécrire les semaines qui précèdent la
/// sienne.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WeekCalendar(BTreeMap<NaiveDate, WeekLetter>);

impl WeekCalendar {
    pub fn new(references: impl IntoIterator<Item = WeekReference>) -> Self {
        Self(
            references
                .into_iter()
                .map(|r| (monday_of(r.monday), r.letter))
                .collect(),
        )
    }

    pub fn references(&self) -> impl Iterator<Item = WeekReference> + '_ {
        self.0
            .iter()
            .map(|(&monday, &letter)| WeekReference { monday, letter })
    }

    /// Pose, remplace ou retire le repère de la semaine d'une date.
    pub fn set(&mut self, date: NaiveDate, letter: Option<WeekLetter>) {
        match letter {
            Some(letter) => self.0.insert(monday_of(date), letter),
            None => self.0.remove(&monday_of(date)),
        };
    }

    /// Absente tant qu'aucun repère n'est posé : aucune lettre n'est supposée.
    pub fn letter(&self, date: NaiveDate) -> Option<WeekLetter> {
        let monday = monday_of(date);
        let (anchor, &letter) = self
            .0
            .range(..=monday)
            .next_back()
            .or_else(|| self.0.first_key_value())?;
        let weeks = (monday - *anchor).num_days() / 7;
        Some(if weeks.rem_euclid(2) == 0 {
            letter
        } else {
            letter.other()
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rhythm {
    Weekly,
    /// Une semaine sur deux.
    Alternate(WeekLetter),
}

/// D'où vient le créneau.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotSource {
    Manual,
    /// Lu dans le logiciel de vie scolaire.
    School,
}

/// Ce que l'élève renseigne et peut corriger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotDetails {
    pub subject: SubjectId,
    pub weekday: Weekday,
    pub hours: Hours,
    pub rhythm: Rhythm,
    /// Premier jour où le créneau a cours.
    pub first: NaiveDate,
    /// Dernier jour, inclus. Absent : sans fin connue.
    pub last: Option<NaiveDate>,
    pub place: Option<String>,
}

impl SlotDetails {
    /// Créneau de chaque semaine, sans fin ni lieu.
    pub fn new(subject: SubjectId, weekday: Weekday, hours: Hours, first: NaiveDate) -> Self {
        Self {
            subject,
            weekday,
            hours,
            rhythm: Rhythm::Weekly,
            first,
            last: None,
            place: None,
        }
    }

    pub fn normalized(mut self) -> Result<Self, Invalid> {
        if self.last.is_some_and(|last| last < self.first) {
            return Err(Invalid::Period);
        }
        self.place = self.place.as_deref().and_then(text);
        Ok(self)
    }

    /// La récurrence prévoit-elle un cours ce jour-là, avant toute exception ?
    pub fn occurs_on(&self, date: NaiveDate, weeks: &WeekCalendar) -> bool {
        date.weekday() == self.weekday
            && date >= self.first
            && self.last.is_none_or(|last| date <= last)
            && match self.rhythm {
                Rhythm::Weekly => true,
                Rhythm::Alternate(letter) => weeks.letter(date) == Some(letter),
            }
    }
}

/// Exception sur une seule date de la récurrence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Cancelled,
    /// Autre jour, autres heures ou autre lieu. Sans lieu, celui du créneau.
    Moved {
        date: NaiveDate,
        hours: Hours,
        place: Option<String>,
    },
}

impl Change {
    pub fn normalized(self) -> Self {
        match self {
            Self::Cancelled => Self::Cancelled,
            Self::Moved { date, hours, place } => Self::Moved {
                date,
                hours,
                place: place.as_deref().and_then(text),
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slot {
    pub id: SlotId,
    /// Augmente à chaque modification du créneau ou de ses exceptions.
    pub version: i64,
    pub created_utc: i64,
    pub source: SlotSource,
    pub details: SlotDetails,
    /// Au plus une par date prévue par la récurrence.
    pub exceptions: BTreeMap<NaiveDate, Change>,
}

impl Slot {
    /// Chaque exception porte-t-elle encore sur une date de la récurrence ?
    pub fn keeps_exceptions(&self, details: &SlotDetails, weeks: &WeekCalendar) -> bool {
        self.exceptions
            .keys()
            .all(|&date| details.occurs_on(date, weeks))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Planned,
    Cancelled,
    /// Le cours a lieu ici, au lieu de ce que prévoyait la récurrence.
    Moved {
        from: NaiveDate,
        hours: Hours,
    },
    /// Il n'a pas lieu ici : il est reporté à un autre jour.
    MovedAway {
        to: NaiveDate,
        hours: Hours,
    },
}

/// Cours scolaire d'un jour, avec la matière et sa couleur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub slot: SlotId,
    /// Date prévue par la récurrence, qui désigne l'exception à poser ou retirer.
    pub occurrence: NaiveDate,
    pub hours: Hours,
    pub place: Option<String>,
    pub subject: SubjectId,
    pub subject_name: String,
    pub color: Color,
    pub status: Status,
}

/// Pictogramme d'une évaluation, qui renvoie à son détail par son identifiant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExamMarker {
    pub exam: ExamId,
    pub kind: ExamKind,
    pub subject: SubjectId,
    pub subject_name: String,
    pub color: Color,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Day {
    pub date: NaiveDate,
    /// Lettre de la semaine, si un repère est posé.
    pub week: Option<WeekLetter>,
    /// Par heure de début puis de fin.
    pub entries: Vec<Entry>,
    /// Évaluations prévues ce jour, annulées exclues.
    pub exams: Vec<ExamMarker>,
}

/// Tout ce qu'il faut pour composer des jours, lu d'un seul tenant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Timetable {
    pub weeks: WeekCalendar,
    pub slots: Vec<Slot>,
    pub subjects: Vec<Subject>,
    pub exams: Vec<Exam>,
}

impl Timetable {
    /// Seule composition des vues : la semaine montre exactement ses jours.
    pub fn day(&self, date: NaiveDate) -> Day {
        let mut entries: Vec<Entry> = Vec::new();
        for slot in &self.slots {
            let Some(subject) = self.subject(&slot.details.subject) else {
                continue;
            };
            let entry = |occurrence, hours, place: &Option<String>, status| Entry {
                slot: slot.id.clone(),
                occurrence,
                hours,
                place: place.clone(),
                subject: subject.id.clone(),
                subject_name: subject.details.name.clone(),
                color: subject.details.color,
                status,
            };
            let usual = &slot.details;
            if usual.occurs_on(date, &self.weeks) {
                let status = match slot.exceptions.get(&date) {
                    None => Some(Status::Planned),
                    Some(Change::Cancelled) => Some(Status::Cancelled),
                    Some(&Change::Moved {
                        date: to, hours, ..
                    }) => (to != date).then_some(Status::MovedAway { to, hours }),
                };
                if let Some(status) = status {
                    entries.push(entry(date, usual.hours, &usual.place, status));
                }
            }
            for (&from, change) in &slot.exceptions {
                if let Change::Moved {
                    date: to,
                    hours,
                    place,
                } = change
                    && *to == date
                {
                    let status = Status::Moved {
                        from,
                        hours: usual.hours,
                    };
                    let place = if place.is_some() { place } else { &usual.place };
                    entries.push(entry(from, *hours, place, status));
                }
            }
        }
        // Tri stable : à heures égales, l'ordre de saisie des créneaux reste.
        entries.sort_by_key(|e| (e.hours.start, e.hours.end));
        let exams = self
            .exams
            .iter()
            .filter(|e| e.details.date == date && e.details.state == ExamState::Planned)
            .filter_map(|e| {
                let subject = self.subject(&e.details.subject)?;
                Some(ExamMarker {
                    exam: e.id.clone(),
                    kind: e.details.kind,
                    subject: subject.id.clone(),
                    subject_name: subject.details.name.clone(),
                    color: subject.details.color,
                })
            })
            .collect();
        Day {
            date,
            week: self.weeks.letter(date),
            entries,
            exams,
        }
    }

    fn subject(&self, id: &SubjectId) -> Option<&Subject> {
        self.subjects.iter().find(|s| s.id == *id)
    }
}
