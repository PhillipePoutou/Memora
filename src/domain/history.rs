//! Historique des séances d'une matière (MJ-STAT-001) : scores déclarés avant
//! révision, premiers essais, retards et rattrapages. Calcul pur.
//!
//! Seules les séances enregistrées comptent : une simulation n'écrit rien. Les
//! notes scolaires n'entrent pas ici, et l'avancement des listes reste à part des
//! scores. Une valeur sans mesure est absente, jamais nulle.
use super::{
    course::{ChapterId, CourseId},
    cycle::{CycleId, Target},
    engine::Attempt,
    subject::SubjectId,
};
use chrono::NaiveDate;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Une séance validée d'un cycle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub subject: SubjectId,
    pub chapter: ChapterId,
    /// Absent pour un cycle sur un chapitre.
    pub course: Option<CourseId>,
    pub target: Target,
    pub cycle: CycleId,
    /// Version du cycle à la séance : l'ordre des séances d'un même cycle.
    pub cycle_version: i64,
    /// Date réelle, palier, seuil, version des règles et score déclaré.
    pub attempt: Attempt,
    /// Date à laquelle la révision était prévue, si elle a été enregistrée.
    pub due: Option<NaiveDate>,
    /// Cases cochées de la séance. Absent sans notion ou sans checklist.
    pub checklist: Option<Ratio>,
}

impl Entry {
    /// L'apprentissage initial, qui n'est pas une restitution.
    pub fn is_learning(&self) -> bool {
        self.attempt.step == self.attempt.step.rules().first()
    }

    /// Score au moins égal au seuil appliqué ce jour-là.
    pub fn passed(&self) -> bool {
        self.attempt.score >= self.attempt.step.threshold()
    }

    /// Jours écoulés après la date prévue. Absent si elle n'est pas connue.
    pub fn days_late(&self) -> Option<i64> {
        self.due
            .map(|due| (self.attempt.date - due).num_days().max(0))
    }
}

/// `count` sur `total`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Ratio {
    pub count: u32,
    pub total: u32,
}

impl Ratio {
    /// Pourcentage entier arrondi par défaut, absent sans rien à mesurer.
    pub fn percent(self) -> Option<u8> {
        let percent = (u64::from(self.count) * 100).checked_div(self.total.into())?;
        u8::try_from(percent).ok()
    }

    fn add(&mut self, counted: bool) {
        self.total += 1;
        self.count += u32::from(counted);
    }
}

/// Agrégats d'un ensemble de séances. Hors `learnings` et `lists`, l'apprentissage
/// initial (J0) n'y compte pas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Summary {
    /// Séances J0.
    pub learnings: u32,
    /// Restitutions réussies sur toutes les restitutions.
    pub passed: Ratio,
    /// Taux de réussite initiale : réussites sur les premiers essais de chaque
    /// palier de chaque cycle.
    pub first: Ratio,
    /// Rattrapages réussis sur tous les rattrapages, c'est-à-dire les essais d'un
    /// palier déjà tenté dans le cycle.
    pub retries: Ratio,
    /// Restitutions faites après la date prévue, sur celles dont elle est connue.
    pub late: Ratio,
    /// Somme des jours de retard.
    pub days_late: i64,
    /// Score moyen des restitutions, arrondi par défaut.
    pub mean_score: Option<u8>,
    /// Cases cochées à la dernière checklist de chaque cycle.
    pub lists: Ratio,
}

/// Séances d'une matière ou d'un de ses chapitres, par date.
///
/// Les agrégats supposent toutes les séances de chaque palier couvert : retirer
/// les plus anciennes, par période par exemple, ferait passer des rattrapages
/// pour des premiers essais.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct History {
    pub entries: Vec<Entry>,
}

impl History {
    pub fn summary(&self) -> Summary {
        summarize(self.entries.iter())
    }

    /// Agrégats par palier, désigné par son jour nominal (3 pour J3). J0 est à part
    /// dans `Summary::learnings`. `lists` y reste vide : la dernière checklist
    /// d'un cycle ne se découpe pas par palier.
    pub fn by_step(&self) -> BTreeMap<u16, Summary> {
        let recalls = self.entries.iter().filter(|e| !e.is_learning());
        let days: BTreeSet<u16> = recalls.map(|e| e.attempt.step.day()).collect();
        days.into_iter()
            .map(|day| {
                let of_step = self.entries.iter().filter(|e| e.attempt.step.day() == day);
                let lists = Ratio::default();
                (
                    day,
                    Summary {
                        lists,
                        ..summarize(of_step)
                    },
                )
            })
            .collect()
    }
}

fn summarize<'a>(entries: impl Iterator<Item = &'a Entry> + Clone) -> Summary {
    // Version du premier essai de chaque palier, et de la dernière checklist.
    let mut firsts: HashMap<(&CycleId, u16), i64> = HashMap::new();
    let mut lists: HashMap<&CycleId, (i64, Ratio)> = HashMap::new();
    for entry in entries.clone() {
        let version = entry.cycle_version;
        let first = firsts
            .entry((&entry.cycle, entry.attempt.step.day()))
            .or_insert(version);
        *first = version.min(*first);
        if let Some(list) = entry.checklist {
            let last = lists.entry(&entry.cycle).or_insert((version, list));
            if version > last.0 {
                *last = (version, list);
            }
        }
    }

    let mut summary = Summary::default();
    let mut scores = 0_u64;
    for entry in entries {
        if entry.is_learning() {
            summary.learnings += 1;
            continue;
        }
        let passed = entry.passed();
        summary.passed.add(passed);
        scores += u64::from(entry.attempt.score.percent());
        if firsts[&(&entry.cycle, entry.attempt.step.day())] == entry.cycle_version {
            summary.first.add(passed);
        } else {
            summary.retries.add(passed);
        }
        if let Some(days) = entry.days_late() {
            summary.late.add(days > 0);
            summary.days_late += days;
        }
    }
    let mean = scores.checked_div(summary.passed.total.into());
    summary.mean_score = mean.and_then(|mean| u8::try_from(mean).ok());
    for (_, list) in lists.into_values() {
        summary.lists.count += list.count;
        summary.lists.total += list.total;
    }
    summary
}
