//! Moteur des J : quel palier viser et quand, après un résultat.
//!
//! Calcul pur, sans horloge ni base. Le palier est l'objectif en cours ; le jour
//! réel est la date de la séance. Un J3 rattrapé au jour 6 reste un J3.
use super::{
    capacity::DayLoad,
    cycle::{Cycle, CycleState},
    profile::Invalid,
};
use chrono::{Days, NaiveDate};

/// Part restituée avant de relire le cours, en pourcentage entier de 0 à 100.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Score(u8);

impl Score {
    pub fn new(percent: i64) -> Result<Self, Invalid> {
        match u8::try_from(percent) {
            Ok(percent @ 0..=100) => Ok(Self(percent)),
            _ => Err(Invalid::RecallScore),
        }
    }
    pub fn percent(self) -> u8 {
        self.0
    }
}

struct Stage {
    /// Jour nominal depuis J0. L'écart avec le palier suivant donne l'intervalle.
    day: u16,
    /// Score minimal pour le valider.
    threshold: Score,
}

const fn stage(day: u16, threshold: u8) -> Stage {
    Stage {
        day,
        threshold: Score(threshold),
    }
}

/// EXPÉRIMENTAL : seuils et intervalles à calibrer, sans valeur scientifique.
/// Seule définition des paramètres de la règle 1.
const STAGES_V1: &[Stage] = &[
    stage(0, 0),
    stage(1, 50),
    stage(3, 60),
    stage(7, 70),
    stage(15, 80),
    stage(30, 90),
    stage(60, 95),
    stage(100, 97),
];

/// Version des règles, fixée à l'ouverture d'un cycle et gardée jusqu'à sa fin.
/// Changer un seuil, un palier ou `next_step` demande une nouvelle version, en
/// gardant le calcul et la table des précédentes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleVersion {
    V1,
}

impl RuleVersion {
    /// Celle des nouveaux cycles.
    pub const CURRENT: Self = Self::V1;

    pub fn number(self) -> i64 {
        match self {
            Self::V1 => 1,
        }
    }

    pub fn from_number(number: i64) -> Option<Self> {
        match number {
            1 => Some(Self::V1),
            _ => None,
        }
    }

    fn stages(self) -> &'static [Stage] {
        match self {
            Self::V1 => STAGES_V1,
        }
    }

    /// J0, l'apprentissage initial.
    pub fn first(self) -> Step {
        Step {
            rules: self,
            index: 0,
        }
    }

    /// Palier de ce jour nominal, s'il existe dans cette version.
    pub fn step(self, day: i64) -> Option<Step> {
        let index = self.stages().iter().position(|s| i64::from(s.day) == day)?;
        Some(Step { rules: self, index })
    }
}

/// Palier d'une version des règles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    rules: RuleVersion,
    index: usize,
}

impl Step {
    pub fn rules(self) -> RuleVersion {
        self.rules
    }

    fn stage(self) -> &'static Stage {
        &self.rules.stages()[self.index]
    }

    /// 3 pour J3. Ce n'est pas le nombre de jours réellement écoulés.
    pub fn day(self) -> u16 {
        self.stage().day
    }

    pub fn threshold(self) -> Score {
        self.stage().threshold
    }

    pub fn next(self) -> Option<Self> {
        let index = self.index + 1;
        (index < self.rules.stages().len()).then_some(Self { index, ..self })
    }
}

/// Profil d'apprentissage dans la matière. Seul le profil neutre existe : il ne
/// change aucun intervalle. L'adaptation relève de #12.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LearnerProfile {
    #[default]
    Neutral,
}

/// Résultat d'une séance, avec le palier visé alors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Attempt {
    /// Date civile réelle.
    pub date: NaiveDate,
    /// Porte aussi le seuil appliqué et la version des règles.
    pub step: Step,
    pub score: Score,
}

/// Motif de la suite proposée.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// J0 fait, quel que soit son score.
    Learned,
    /// Zéro : tout est à reprendre depuis J1.
    Forgotten,
    /// Sous le seuil : même palier demain.
    BelowThreshold,
    /// Réussite pendant une reprise, avant le palier perdu : le suivant demain.
    Recovering,
    /// Palier validé : le suivant à son intervalle.
    Passed,
    /// Dernier palier validé.
    Finished,
}

/// Prochaine révision d'un cycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NextReview {
    pub step: Step,
    pub due: NaiveDate,
    /// Palier perdu à reconquérir, pendant une reprise.
    pub lost: Option<Step>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Transition {
    pub attempt: Attempt,
    pub reason: Reason,
    /// Absente quand le cycle est fini.
    pub next: Option<NextReview>,
}

/// Suite d'un cycle après une séance faite à `date` avec `score`.
///
/// Les intervalles partent de la séance effective, jamais de la date prévue.
/// `_profile` et `_load` n'ont encore aucun effet : l'adaptation des intervalles
/// (#12) et la répartition de la charge (#17) les emploieront.
pub fn next_step(
    cycle: &Cycle,
    date: NaiveDate,
    score: Score,
    _profile: LearnerProfile,
    _load: &[DayLoad],
) -> Result<Transition, Invalid> {
    let (CycleState::Active, Some(due)) = (cycle.state, cycle.due) else {
        return Err(Invalid::FinishedCycle);
    };
    if date < due {
        return Err(Invalid::EarlyReview);
    }
    let step = cycle.step;
    let first = step.rules.first();
    let then = |reason, step, days, lost| {
        let due = date.checked_add_days(Days::new(days));
        let due = due.ok_or(Invalid::Date)?;
        Ok((reason, Some(NextReview { step, due, lost })))
    };
    let (reason, next) = match step.next() {
        Some(j1) if step == first => then(Reason::Learned, j1, 1, None),
        _ if score == Score(0) => {
            let j1 = first.next().unwrap_or(first);
            // Un second zéro garde le palier perdu la première fois.
            let lost = cycle.lost.or(Some(step));
            then(Reason::Forgotten, j1, 1, lost)
        }
        _ if score < step.threshold() => then(Reason::BelowThreshold, step, 1, cycle.lost),
        None => Ok((Reason::Finished, None)),
        Some(next) if cycle.lost.is_some_and(|lost| step.index < lost.index) => {
            then(Reason::Recovering, next, 1, cycle.lost)
        }
        Some(next) => {
            let interval = u64::from(next.day() - step.day());
            then(Reason::Passed, next, interval, None)
        }
    }?;
    Ok(Transition {
        attempt: Attempt { date, step, score },
        reason,
        next,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Table de docs/moteur.md. La modifier demande une nouvelle version.
    #[test]
    fn the_first_rules_are_frozen() {
        let steps: Vec<_> =
            std::iter::successors(Some(RuleVersion::V1.first()), |s| s.next()).collect();
        let table: Vec<_> = steps
            .iter()
            .map(|s| {
                let interval = s.next().map(|next| next.day() - s.day());
                (s.day(), s.threshold().percent(), interval)
            })
            .collect();
        assert_eq!(
            table,
            [
                (0, 0, Some(1)),
                (1, 50, Some(2)),
                (3, 60, Some(4)),
                (7, 70, Some(8)),
                (15, 80, Some(15)),
                (30, 90, Some(30)),
                (60, 95, Some(40)),
                (100, 97, None),
            ]
        );
        for step in steps {
            assert_eq!(RuleVersion::V1.step(step.day().into()), Some(step));
        }
    }

    #[test]
    fn unknown_steps_and_versions_are_refused() {
        for day in [-1, 2, 101, 160] {
            assert_eq!(RuleVersion::V1.step(day), None);
        }
        let current = RuleVersion::CURRENT;
        assert_eq!(RuleVersion::from_number(current.number()), Some(current));
        assert_eq!(RuleVersion::from_number(0), None);
        assert_eq!(RuleVersion::from_number(2), None);
    }
}
