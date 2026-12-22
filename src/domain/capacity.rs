//! Plafonds hebdomadaires, indisponibilités datées et charge par jour.
//!
//! La charge se compte en révisions, sans durée. Ces calculs ne déplacent, ne
//! retirent et ne priorisent aucune tâche.
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    str::FromStr,
};

use chrono::Datelike;
pub use chrono::{NaiveDate, Weekday};

/// Nombre de révisions qu'un jour peut recevoir. Zéro le rend indisponible.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Limit(u32);

impl Limit {
    pub const UNAVAILABLE: Self = Self(0);

    pub fn new(revisions: u32) -> Self {
        Self(revisions)
    }
    pub fn revisions(self) -> u32 {
        self.0
    }
}

/// Saisie d'un champ : des chiffres, avec ou sans espaces autour.
impl FromStr for Limit {
    type Err = InvalidCapacity;
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let text = text.trim();
        // `u32` accepterait aussi un « + » en tête.
        if !text.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(InvalidCapacity::Limit);
        }
        text.parse().map(Self).map_err(|_| InvalidCapacity::Limit)
    }
}

/// Valeur d'un contrôle numérique, refusée si négative ou fractionnaire.
impl TryFrom<f64> for Limit {
    type Error = InvalidCapacity;
    fn try_from(number: f64) -> Result<Self, Self::Error> {
        if number.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(&number) {
            Ok(Self(number as u32))
        } else {
            Err(InvalidCapacity::Limit)
        }
    }
}

/// Plus longue période d'indisponibilité saisie en une fois, en jours.
pub const LONGEST_LEAVE: i64 = 366;

/// Réglages d'un profil : un plafond par jour de la semaine, et des dates
/// indisponibles qui l'emportent sur lui.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Capacity {
    /// Du lundi au dimanche. Absent tant que le jour n'est pas réglé.
    weekly: [Option<Limit>; 7],
    leave: BTreeSet<NaiveDate>,
}

impl Capacity {
    pub fn weekly(&self, day: Weekday) -> Option<Limit> {
        self.weekly[day.num_days_from_monday() as usize]
    }

    /// `None` retire le plafond du jour, sans le rendre indisponible.
    pub fn set_weekly(&mut self, day: Weekday, limit: Option<Limit>) {
        self.weekly[day.num_days_from_monday() as usize] = limit;
    }

    /// Dates indisponibles, dans l'ordre.
    pub fn leave(&self) -> impl Iterator<Item = NaiveDate> + '_ {
        self.leave.iter().copied()
    }

    /// Congé ou indisponibilité, bornes comprises.
    pub fn add_leave(&mut self, first: NaiveDate, last: NaiveDate) -> Result<(), InvalidCapacity> {
        self.leave.extend(period(first, last)?);
        Ok(())
    }

    /// Rend les dates à leur plafond hebdomadaire.
    pub fn remove_leave(
        &mut self,
        first: NaiveDate,
        last: NaiveDate,
    ) -> Result<(), InvalidCapacity> {
        for day in period(first, last)? {
            self.leave.remove(&day);
        }
        Ok(())
    }

    /// Plafond applicable à une date. `None` : aucun plafond.
    pub fn on(&self, date: NaiveDate) -> Option<Limit> {
        if self.leave.contains(&date) {
            Some(Limit::UNAVAILABLE)
        } else {
            self.weekly(date.weekday())
        }
    }

    /// Charge des jours qui ont au moins une tâche, dans l'ordre des dates. Une
    /// tâche en retard est due `today`.
    pub fn loads(&self, tasks: &[Task], today: NaiveDate) -> Vec<DayLoad> {
        let mut days: BTreeMap<NaiveDate, Vec<Task>> = BTreeMap::new();
        for task in tasks {
            days.entry(task.due.max(today))
                .or_default()
                .push(task.clone());
        }
        days.into_iter()
            .map(|(date, tasks)| DayLoad {
                date,
                capacity: self.on(date),
                tasks,
            })
            .collect()
    }
}

fn period(
    first: NaiveDate,
    last: NaiveDate,
) -> Result<impl Iterator<Item = NaiveDate>, InvalidCapacity> {
    let length = (last - first).num_days() + 1;
    // Années à quatre chiffres : le format des dates enregistrées.
    if !(1..=LONGEST_LEAVE).contains(&length) || first.year() < 1 || last.year() > 9999 {
        return Err(InvalidCapacity::Period);
    }
    Ok(first.iter_days().take(length as usize))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskKind {
    /// J d'un cycle.
    Review,
    /// Préparation autonome d'un contrôle : elle occupe une place, mais ne
    /// compte ni comme J terminé ni comme mesure de mémoire.
    Preparation,
}

/// Tâche à placer. Une entrée par cycle : des cycles présentés dans une même
/// bulle comptent chacun.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    pub id: String,
    pub due: NaiveDate,
    pub kind: TaskKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DayLoad {
    pub date: NaiveDate,
    /// `None` : aucun plafond.
    pub capacity: Option<Limit>,
    /// Toutes les tâches du jour, dans l'ordre reçu, retards compris.
    pub tasks: Vec<Task>,
}

impl DayLoad {
    /// Jour à capacité zéro : chacune de ses tâches est à signaler.
    pub fn is_unavailable(&self) -> bool {
        self.capacity == Some(Limit::UNAVAILABLE)
    }

    /// Nombre de tâches au-delà du plafond. Lesquelles déplacer n'est pas
    /// décidé ici.
    pub fn excess(&self) -> usize {
        self.capacity.map_or(0, |limit| {
            self.tasks.len().saturating_sub(limit.revisions() as usize)
        })
    }
}

/// Effet d'un ajustement sur un jour chargé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Impact {
    /// Plafond avant l'ajustement.
    pub previous: Option<Limit>,
    /// Le jour tel qu'il serait après.
    pub day: DayLoad,
}

/// Jours chargés dont le plafond changerait. Rien n'est écrit ni redistribué.
pub fn impact(
    current: &Capacity,
    proposed: &Capacity,
    tasks: &[Task],
    today: NaiveDate,
) -> Vec<Impact> {
    proposed
        .loads(tasks, today)
        .into_iter()
        .map(|day| Impact {
            previous: current.on(day.date),
            day,
        })
        .filter(|impact| impact.previous != impact.day.capacity)
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvalidCapacity {
    Limit,
    Period,
}

impl fmt::Display for InvalidCapacity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Limit => "le plafond est un nombre entier, zéro ou plus",
            Self::Period => "la période va d'une date à une autre, sur 366 jours au plus",
        })
    }
}

impl std::error::Error for InvalidCapacity {}
