//! Déplacement volontaire d'un J (MJ-PLAN-001). Calcul pur : il signale les
//! conflits de la date choisie, l'élève décide s'il passe outre.
use super::{
    capacity::{Capacity, DayLoad, Limit, TaskKind},
    cycle::{Cycle, CycleId, CycleState},
    planning::french,
    profile::Invalid,
    redistribution::{Origin, WINDOW_DAYS, counted},
};
use chrono::{Datelike, NaiveDate};
use std::fmt;

/// Ce dont dépend l'aperçu d'un déplacement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub today: NaiveDate,
    pub cycle: Cycle,
    /// Date choisie.
    pub to: NaiveDate,
    /// Date décidée par le moteur, avant tout déplacement.
    pub engine: NaiveDate,
    pub capacity: Capacity,
    pub capacity_version: i64,
    /// Révisions prévues des autres cycles du profil et préparations à faire, retards
    /// comptés aujourd'hui.
    pub load: Vec<DayLoad>,
    /// Prochain contrôle prévu du chapitre à partir de la date prévue, ou
    /// d'aujourd'hui pour un J en retard. Un contrôle antérieur ne change rien.
    pub exam: Option<NaiveDate>,
    /// Prochaine échéance saisie du cours, à partir du même jour.
    pub deadline: Option<NaiveDate>,
    /// Jour de la dernière séance du cycle.
    pub last_review: Option<NaiveDate>,
    /// Le score de la séance attendue est confirmé.
    pub started: bool,
}

/// Ce que la date choisie contredit. Rien de tout cela n'interdit le déplacement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Conflict {
    /// Plafond à zéro ou date indisponible.
    Unavailable,
    /// `planned` compte le J déplacé et les préparations (#19).
    OverLimit {
        planned: usize,
        /// Préparations comprises dans `planned`.
        preparations: usize,
        limit: usize,
    },
    /// La révision n'aurait plus lieu avant ce contrôle.
    Exam(NaiveDate),
    /// La révision n'aurait plus lieu avant l'échéance du cours.
    Deadline(NaiveDate),
}

/// Aperçu d'un déplacement. Deux aperçus égaux reposent sur les mêmes données :
/// la confirmation le recalcule et le compare.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    pub cycle_id: CycleId,
    /// Version du cycle.
    pub version: i64,
    /// Jour du calcul.
    pub today: NaiveDate,
    /// Date actuellement prévue.
    pub from: NaiveDate,
    pub to: NaiveDate,
    /// Date décidée par le moteur, avant tout déplacement.
    pub engine: NaiveDate,
    pub capacity_version: i64,
    /// Plafond de la date choisie. `None` : aucun.
    pub limit: Option<Limit>,
    /// J et préparations déjà prévus à la date choisie, sans ce J.
    pub planned: usize,
    pub conflicts: Vec<Conflict>,
    /// Si la date choisie n'a pas de place : le premier jour suivant qui en a,
    /// avant le contrôle et l'échéance. Proposé, jamais imposé.
    pub first_free: Option<NaiveDate>,
}

/// Refuse une date passée, inchangée ou déjà occupée par la dernière séance du
/// cycle, un cycle fini et une séance commencée.
pub fn preview(request: Request) -> Result<Preview, Invalid> {
    let Request {
        today,
        cycle,
        to,
        engine,
        capacity,
        capacity_version,
        load,
        exam,
        deadline,
        last_review,
        started,
    } = request;
    let (CycleState::Active, Some(from)) = (cycle.state, cycle.due) else {
        return Err(Invalid::FinishedCycle);
    };
    if to < today || !(1..=9999).contains(&to.year()) {
        return Err(Invalid::Date);
    }
    if to == from {
        return Err(Invalid::SameDate);
    }
    // Avancer la date ne doit pas enchaîner deux paliers le même jour (#7).
    if last_review.is_some_and(|last| to <= last) {
        return Err(Invalid::ReviewedThatDay);
    }
    if started {
        return Err(Invalid::StartedReview);
    }
    let planned = |day| {
        let found = load.iter().find(|l| l.date == day);
        found.map_or(0, |l| l.tasks.len())
    };
    let full = |day| {
        capacity
            .on(day)
            .is_some_and(|limit| planned(day) >= limit.revisions() as usize)
    };
    let limit = capacity.on(to);
    let others = planned(to);
    let mut conflicts = Vec::new();
    let mut first_free = None;
    if full(to) {
        conflicts.push(match limit {
            Some(Limit::UNAVAILABLE) | None => Conflict::Unavailable,
            Some(limit) => Conflict::OverLimit {
                planned: others + 1,
                preparations: load
                    .iter()
                    .filter(|l| l.date == to)
                    .flat_map(|l| &l.tasks)
                    .filter(|task| task.kind == TaskKind::Preparation)
                    .count(),
                limit: limit.revisions() as usize,
            },
        });
        let ends = [exam, deadline].into_iter().flatten().min();
        first_free = to
            .iter_days()
            .skip(1)
            .take(WINDOW_DAYS)
            .take_while(|day| day.year() <= 9999 && ends.is_none_or(|end| *day < end))
            .find(|day| *day != from && !full(*day));
    }
    conflicts.extend(exam.filter(|exam| to >= *exam).map(Conflict::Exam));
    conflicts.extend(deadline.filter(|end| to >= *end).map(Conflict::Deadline));
    Ok(Preview {
        cycle_id: cycle.id,
        version: cycle.version,
        today,
        from,
        to,
        engine,
        capacity_version,
        limit,
        planned: others,
        conflicts,
        first_free,
    })
}

/// Révision attendue qui a été déplacée. Elle peut être revenue à la date du moteur
/// (`date == engine`) : elle reste protégée et annulable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Postponement {
    /// Version du cycle, à rendre pour annuler.
    pub version: i64,
    /// Date décidée par le moteur.
    pub engine: NaiveDate,
    /// Date en vigueur.
    pub date: NaiveDate,
    /// Motif du dernier déplacement : choix de l'élève ou redistribution.
    pub origin: Origin,
    /// Date que rendrait l'annulation.
    pub previous: NaiveDate,
}

impl fmt::Display for Conflict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unavailable => write!(f, "jour indisponible"),
            Self::OverLimit {
                planned,
                preparations,
                limit,
            } => {
                let counted = counted(*planned, *preparations);
                write!(f, "{counted} prévus pour un plafond de {limit}")
            }
            Self::Exam(date) => write!(f, "contrôle le {}", french(*date)),
            Self::Deadline(date) => write!(f, "cours à savoir pour le {}", french(*date)),
        }
    }
}

/// L'avertissement à montrer avant l'accord.
impl fmt::Display for Preview {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (from, to) = (french(self.from), french(self.to));
        writeln!(f, "Déplacement du {from} au {to}.")?;
        for conflict in &self.conflicts {
            writeln!(f, "Attention : {conflict}.")?;
        }
        if let Some(day) = self.first_free {
            writeln!(f, "Premier jour libre ensuite : le {}.", french(day))?;
        }
        Ok(())
    }
}
