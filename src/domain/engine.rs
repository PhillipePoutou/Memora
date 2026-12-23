//! Moteur des J : quel palier viser et quand, après un résultat.
//!
//! Calcul pur, sans horloge ni base. Le palier est l'objectif en cours ; le jour
//! réel est la date de la séance. Un J3 rattrapé au jour 6 reste un J3.
use super::{
    capacity::DayLoad,
    cycle::{Cycle, CycleState},
    profile::Invalid,
};
use chrono::{Datelike, Days, NaiveDate};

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
/// Seule définition des paliers des règles 1 et 2.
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

/// EXPÉRIMENTAL : paliers d'entretien d'un J fini réactivé. Aucun J0, l'acquisition
/// est celle du cycle d'origine.
const STAGES_MAINTENANCE_V1: &[Stage] = &[
    stage(1, 80),
    stage(3, 85),
    stage(7, 90),
    stage(15, 92),
    stage(30, 95),
    stage(60, 97),
    stage(100, 97),
];

/// Paramètres de l'adaptation des intervalles.
struct Adaptation {
    /// Nombre d'essais antérieurs retenus, les plus récents.
    recent: usize,
    /// Nombre d'essais sans lequel le profil reste neutre.
    required: usize,
    /// Nombre d'essais sous leur seuil qui raccourcit l'intervalle.
    failures: usize,
    /// Coefficient de l'intervalle raccourci, en pour cent.
    shortened: u8,
    /// Points au-dessus de leur seuil que tous les essais doivent atteindre pour
    /// allonger l'intervalle.
    margin: u8,
    /// Coefficient de l'intervalle allongé, en pour cent.
    lengthened: u8,
    /// Points au-dessus du seuil qui ouvrent la fenêtre supplémentaire.
    bonus: u8,
    /// La fenêtre est cette fraction du délai nominal, arrondie au supérieur.
    window_divisor: u16,
}

/// EXPÉRIMENTAL : coefficients à calibrer, sans valeur scientifique. Seule
/// définition des paramètres ajoutés par la règle 2.
const ADAPTATION_V2: Adaptation = Adaptation {
    recent: 5,
    required: 3,
    failures: 2,
    shortened: 80,
    margin: 3,
    lengthened: 110,
    bonus: 20,
    window_divisor: 4,
};

/// Version des règles, fixée à l'ouverture d'un cycle et gardée jusqu'à sa fin.
/// Changer un seuil, un palier ou `next_step` demande une nouvelle version, en
/// gardant le calcul et la table des précédentes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleVersion {
    /// Intervalles nominaux.
    V1,
    /// Mêmes paliers, intervalles adaptés à l'élève et à la charge.
    V2,
    /// Cycle d'entretien : ses paliers, l'adaptation de la règle 2. La prochaine
    /// version, d'apprentissage ou d'entretien, prendra le numéro 4.
    MaintenanceV1,
}

impl RuleVersion {
    /// Celle des nouveaux cycles d'apprentissage.
    pub const CURRENT: Self = Self::V2;
    /// Celle des nouveaux cycles d'entretien.
    pub const MAINTENANCE: Self = Self::MaintenanceV1;

    /// Un J fini réactivé, et non une acquisition.
    pub fn is_maintenance(self) -> bool {
        self == Self::MaintenanceV1
    }

    pub fn number(self) -> i64 {
        match self {
            Self::V1 => 1,
            Self::V2 => 2,
            Self::MaintenanceV1 => 3,
        }
    }

    pub fn from_number(number: i64) -> Option<Self> {
        match number {
            1 => Some(Self::V1),
            2 => Some(Self::V2),
            3 => Some(Self::MaintenanceV1),
            _ => None,
        }
    }

    fn stages(self) -> &'static [Stage] {
        match self {
            Self::V1 | Self::V2 => STAGES_V1,
            Self::MaintenanceV1 => STAGES_MAINTENANCE_V1,
        }
    }

    fn adaptation(self) -> Option<&'static Adaptation> {
        match self {
            Self::V1 => None,
            Self::V2 | Self::MaintenanceV1 => Some(&ADAPTATION_V2),
        }
    }

    /// Premier palier : J0, l'apprentissage initial, ou J1 d'un entretien.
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

    /// J0, qui n'est pas une restitution.
    pub fn is_learning(self) -> bool {
        self.day() == 0
    }

    pub fn threshold(self) -> Score {
        self.stage().threshold
    }

    pub fn next(self) -> Option<Self> {
        let index = self.index + 1;
        (index < self.rules.stages().len()).then_some(Self { index, ..self })
    }
}

/// Profil d'apprentissage dans une matière : les essais réels de l'élève, tous
/// cycles confondus. Ni simulation, ni essai d'une autre matière. L'entretien et
/// l'apprentissage, aux seuils différents, ne se jugent pas l'un l'autre.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LearnerProfile {
    /// Du plus ancien au plus récent.
    attempts: Vec<Attempt>,
}

impl LearnerProfile {
    /// Aucun essai connu : les intervalles restent nominaux.
    pub const NEUTRAL: Self = Self {
        attempts: Vec::new(),
    };

    /// `attempts` va du plus ancien au plus récent.
    pub fn new(attempts: Vec<Attempt>) -> Self {
        Self { attempts }
    }

    /// Nombre d'essais retenus et coefficient, en pour cent, de l'intervalle qui
    /// va de `step` à `next` après une séance faite à `date`.
    fn pace(&self, rules: &Adaptation, step: Step, next: Step, date: NaiveDate) -> (usize, u8) {
        // Aucun intervalle ne part du dernier palier : ses échecs jugent celui qui
        // y mène.
        let counts = |a: &Attempt| {
            a.step.rules().is_maintenance() == step.rules().is_maintenance()
                && (a.step.day() == step.day()
                    || (next.next().is_none() && a.step.day() == next.day() && !a.passed()))
        };
        let attempts = self.attempts.iter().rev();
        let recent: Vec<_> = attempts
            .filter(|a| a.date <= date && counts(a))
            .take(rules.recent)
            .collect();
        let failures = recent.iter().filter(|a| !a.passed()).count();
        let above = |a: &&Attempt| {
            a.score.percent() >= a.step.threshold().percent().saturating_add(rules.margin)
        };
        let percent = if recent.len() < rules.required {
            100
        } else if failures >= rules.failures {
            rules.shortened
        } else if recent.iter().all(above) {
            rules.lengthened
        } else {
            100
        };
        (recent.len(), percent)
    }
}

/// Ce dont dépend la date d'un palier validé, en plus du cycle lui-même.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Context {
    /// Dans la matière du cycle.
    pub profile: LearnerProfile,
    /// Révisions des autres cycles du profil, et préparations à faire.
    pub load: Vec<DayLoad>,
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

impl Attempt {
    /// Score au moins égal au seuil appliqué ce jour-là.
    pub fn passed(&self) -> bool {
        self.score >= self.step.threshold()
    }
}

/// Pourquoi l'intervalle d'un palier validé a cette longueur. La version des
/// règles est celle du palier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Adjustment {
    /// Essais antérieurs retenus. Trop peu nombreux, le profil est neutre.
    pub observed: u8,
    /// Coefficient appliqué au délai nominal, en pour cent.
    pub percent: u8,
    /// Jours possibles après l'intervalle ajusté. Zéro sans très bon score.
    pub window: u16,
    /// Jours retenus entre la séance et la suite.
    pub days: u16,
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
    /// Seulement pour un palier validé par des règles qui adaptent l'intervalle.
    pub adjustment: Option<Adjustment>,
}

/// Suite d'un cycle après une séance faite à `date` avec `score`.
///
/// Les intervalles partent de la séance effective, jamais de la date prévue.
/// `profile` et `load` ne changent que l'intervalle d'un palier validé, à partir
/// des règles 2. Un jour absent de `load` est libre. Les plafonds n'ont aucun effet
/// ici : ils relèvent de #17.
pub fn next_step(
    cycle: &Cycle,
    date: NaiveDate,
    score: Score,
    profile: &LearnerProfile,
    load: &[DayLoad],
) -> Result<Transition, Invalid> {
    let (CycleState::Active, Some(due)) = (cycle.state, cycle.due) else {
        return Err(Invalid::FinishedCycle);
    };
    if date < due {
        return Err(Invalid::EarlyReview);
    }
    let step = cycle.step;
    let then = |reason, step, days, lost| {
        let due = date.checked_add_days(Days::new(days));
        let due = due.ok_or(Invalid::Date)?;
        Ok((reason, Some(NextReview { step, due, lost })))
    };
    let mut adjustment = None;
    let (reason, next) = match step.next() {
        Some(j1) if step.is_learning() => then(Reason::Learned, j1, 1, None),
        _ if score == Score(0) => {
            let j1 = step.rules.step(1).unwrap_or(step);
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
            let nominal = next.day() - step.day();
            adjustment = step
                .rules
                .adaptation()
                .map(|rules| adjust(rules, step, next, date, score, profile, load));
            let interval = adjustment.map_or(nominal, |a| a.days);
            then(Reason::Passed, next, interval.into(), None)
        }
    }?;
    Ok(Transition {
        attempt: Attempt { date, step, score },
        reason,
        next,
        adjustment,
    })
}

/// Intervalle de `step`, validé, à `next`.
fn adjust(
    rules: &Adaptation,
    step: Step,
    next: Step,
    date: NaiveDate,
    score: Score,
    profile: &LearnerProfile,
    load: &[DayLoad],
) -> Adjustment {
    let nominal = next.day() - step.day();
    let (observed, percent) = profile.pace(rules, step, next, date);
    // Au jour le plus proche, une moitié comptant pour un jour.
    let base = ((u32::from(nominal) * u32::from(percent) + 50) / 100).max(1);
    let base = u16::try_from(base).unwrap_or(u16::MAX);

    let excellent = step.threshold().percent().saturating_add(rules.bonus);
    let window = if score.percent() >= excellent.min(100) {
        nominal.div_ceil(rules.window_divisor)
    } else {
        0
    };
    // Une date hors du calendrier enregistrable ne concourt pas.
    let tasks = |days: u16| {
        let day = date.checked_add_days(Days::new(days.into()))?;
        let load = load.iter().find(|load| load.date == day);
        (day.year() <= 9999).then(|| load.map_or(0, |load| load.tasks.len()))
    };
    // `min_by_key` garde le premier à égalité : on part du plus tardif.
    let days = (base..=base.saturating_add(window))
        .rev()
        .filter_map(|days| Some((days, tasks(days)?)))
        .min_by_key(|(_, tasks)| *tasks)
        .map_or(base, |(days, _)| days);
    Adjustment {
        observed: u8::try_from(observed).unwrap_or(u8::MAX),
        percent,
        window,
        days,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Table de docs/moteur.md. La modifier demande une nouvelle version.
    #[test]
    fn delivered_rules_are_frozen() {
        for rules in [RuleVersion::V1, RuleVersion::V2] {
            stages_are_frozen(rules);
        }
        assert!(RuleVersion::V1.adaptation().is_none());
        let Adaptation {
            recent,
            required,
            failures,
            shortened,
            margin,
            lengthened,
            bonus,
            window_divisor,
        } = RuleVersion::V2.adaptation().unwrap();
        assert_eq!((recent, required, failures), (&5, &3, &2));
        assert_eq!((shortened, margin, lengthened), (&80, &3, &110));
        assert_eq!((bonus, window_divisor), (&20, &4));
    }

    #[test]
    fn maintenance_rules_are_frozen() {
        let rules = RuleVersion::MAINTENANCE;
        let steps = std::iter::successors(Some(rules.first()), |s| s.next());
        let table: Vec<_> = steps.map(|s| (s.day(), s.threshold().percent())).collect();
        assert_eq!(
            table,
            [
                (1, 80),
                (3, 85),
                (7, 90),
                (15, 92),
                (30, 95),
                (60, 97),
                (100, 97)
            ]
        );
        // Les paramètres de la règle 2, figés par `delivered_rules_are_frozen`.
        let parameters = rules.adaptation().unwrap();
        assert_eq!(
            (
                parameters.recent,
                parameters.shortened,
                parameters.lengthened
            ),
            (5, 80, 110)
        );
    }

    fn stages_are_frozen(rules: RuleVersion) {
        let steps: Vec<_> = std::iter::successors(Some(rules.first()), |s| s.next()).collect();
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
            assert_eq!(rules.step(step.day().into()), Some(step));
        }
    }

    /// Le calcul ne connaît que les paramètres reçus : une version suivante n'aura
    /// que sa table à fournir.
    #[test]
    fn the_calculation_follows_the_parameters_of_its_version() {
        let date = NaiveDate::from_ymd_opt(2026, 12, 21).unwrap();
        let j1 = RuleVersion::V2.step(1).unwrap();
        let j3 = j1.next().unwrap();
        let failed = Attempt {
            date,
            step: j1,
            score: Score(10),
        };
        let profile = LearnerProfile::new(vec![failed]);
        let rules = Adaptation {
            required: 1,
            failures: 1,
            shortened: 10,
            bonus: 0,
            window_divisor: 1,
            ..ADAPTATION_V2
        };
        let adjusted = |rules| adjust(rules, j1, j3, date, Score(50), &profile, &[]);
        // 10 % de deux jours : jamais moins d'un jour.
        let shortest = Adaptation { bonus: 1, ..rules };
        assert_eq!(adjusted(&shortest).days, 1);
        assert_eq!((adjusted(&rules).window, adjusted(&rules).days), (2, 3));
        assert_eq!(adjusted(&ADAPTATION_V2).percent, 100);
    }

    #[test]
    fn unknown_steps_and_versions_are_refused() {
        for day in [-1, 2, 101, 160] {
            assert_eq!(RuleVersion::V1.step(day), None);
            assert_eq!(RuleVersion::MAINTENANCE.step(day), None);
        }
        assert_eq!(RuleVersion::MAINTENANCE.step(0), None);
        for rules in [RuleVersion::V1, RuleVersion::V2, RuleVersion::MAINTENANCE] {
            assert_eq!(RuleVersion::from_number(rules.number()), Some(rules));
        }
        assert_eq!(RuleVersion::from_number(0), None);
        assert_eq!(RuleVersion::from_number(4), None);
    }
}
