//! Tri des J dus (MJ-ALGO-002). Calcul pur, qui ordonne sans rien modifier :
//! ni palier, ni échéance, ni score.
//!
//! Quatre composantes sur 100, arrondies par défaut (normalisations PROVISOIRES,
//! voir docs/moteur.md) : contrôle (E), difficulté du cours (D), retard (R) et
//! difficulté historique de la matière (H). D ou H sans mesure est absente, jamais
//! nulle. E vaut 0 sans contrôle connu.
//!
//! Les poids sont calculables mais inactifs : voir `Ranking::ACTIVE`.
use super::{
    course::ChapterId,
    engine::Step,
    history::Ratio,
    planning::{Card, french},
};
use chrono::NaiveDate;
use std::{cmp::Reverse, fmt};

/// Un contrôle à ce nombre de jours ou plus n'est pas imminent : E vaut 0.
pub const EXAM_HORIZON_DAYS: i64 = 14;
/// À partir de ce nombre de jours de retard, R vaut 100.
pub const LATE_SATURATION_DAYS: i64 = 14;
/// Restitutions de la matière nécessaires pour mesurer H.
pub const MIN_RECALLS: u32 = 3;

/// Part entière de `count` sur `total`, sur 100. `total` n'est pas nul.
fn on_hundred(count: i64, total: i64) -> u8 {
    let value = count.clamp(0, total) * 100 / total;
    u8::try_from(value).unwrap_or(100)
}

/// Ce qui est mesuré pour un J dû.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Measures {
    /// Jours jusqu'au prochain contrôle prévu du chapitre, zéro le jour même.
    pub exam_in: Option<i64>,
    /// Notions signalées difficiles sur les notions de ce que suit le cycle.
    pub difficult: Ratio,
    /// Jours écoulés depuis la date prévue.
    pub days_late: i64,
    /// Restitutions réussies sur toutes celles de la matière, J0 exclu. Le retard
    /// d'une séance n'y change rien.
    pub recalls: Ratio,
}

impl Measures {
    /// Le prochain contrôle, s'il est dans l'horizon.
    pub fn imminent_exam(&self) -> Option<i64> {
        self.exam_in
            .filter(|days| (0..EXAM_HORIZON_DAYS).contains(days))
    }

    pub fn components(&self) -> Components {
        let exam = self.imminent_exam().map_or(0, |days| {
            on_hundred(EXAM_HORIZON_DAYS - days, EXAM_HORIZON_DAYS)
        });
        let difficulty = self.difficult.percent();
        let failed = self.recalls.total.saturating_sub(self.recalls.count);
        let history = (self.recalls.total >= MIN_RECALLS)
            .then(|| on_hundred(failed.into(), self.recalls.total.into()));
        Components {
            exam,
            difficulty,
            lateness: on_hundred(self.days_late, LATE_SATURATION_DAYS),
            history,
        }
    }
}

/// E, D, R et H, chacune de 0 à 100.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Components {
    /// E : proximité du contrôle. Zéro sans contrôle imminent connu.
    pub exam: u8,
    /// D : absente sans notion.
    pub difficulty: Option<u8>,
    /// R : retard.
    pub lateness: u8,
    /// H : absente avant `MIN_RECALLS` restitutions dans la matière.
    pub history: Option<u8>,
}

impl Components {
    /// Absente dès qu'une composante manque.
    pub fn priority(self) -> Option<Priority> {
        Priority::weighted(self.exam, self.difficulty?, self.lateness, self.history?)
    }
}

/// P = 0,35 E + 0,30 D + 0,20 R + 0,15 H, gardée au centième pour ne pas créer
/// d'ex æquo en arrondissant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Priority(u16);

impl Priority {
    /// `None` si une entrée dépasse 100.
    pub fn weighted(exam: u8, difficulty: u8, lateness: u8, history: u8) -> Option<Self> {
        let inputs = [exam, difficulty, lateness, history];
        let weights = [35, 30, 20, 15];
        inputs.iter().all(|&value| value <= 100).then(|| {
            let terms = inputs.iter().zip(weights);
            Self(
                terms
                    .map(|(&value, weight)| u16::from(value) * weight)
                    .sum(),
            )
        })
    }

    /// De 0 à 10 000.
    pub fn hundredths(self) -> u16 {
        self.0
    }
}

/// Un J dû et ce qui le classe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub card: Card,
    /// Chapitre de ce que suit le cycle, qui sert au groupement.
    pub chapter: ChapterId,
    pub step: Step,
    /// Date à laquelle la révision est prévue, déplacement compris.
    pub due: NaiveDate,
    /// Date décidée par le moteur, avant tout déplacement. Elle classe le J : un
    /// report accepté ne lui fait pas perdre son tour.
    pub initial: NaiveDate,
    /// Rattrapage, au sens de l'historique (#11) : palier déjà tenté dans le cycle,
    /// ou remontée après un zéro. Un simple retard n'en est pas un.
    pub retry: bool,
    pub measures: Measures,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ranking {
    /// Contrôle imminent, rattrapage, échéance initiale, puis identifiant.
    Fallback,
    /// P décroissante, l'ordre de repli départageant les égalités.
    Weighted,
}

impl Ranking {
    /// Les poids attendent un arbitrage (docs/decisions.md).
    pub const ACTIVE: Self = Self::Fallback;
}

/// Ordonne `items`, le plus prioritaire en tête, et rend le tri réellement
/// appliqué. Une liste dont un J n'a pas toutes ses composantes est triée en
/// repli en entier : une P ne se compare pas à une absence de P.
pub fn rank(items: &mut [Item], ranking: Ranking) -> Ranking {
    rank_by(items, |item| item, ranking)
}

/// Comme `rank`, pour des valeurs qui portent un J.
pub(super) fn rank_by<T>(
    values: &mut [T],
    item: impl Fn(&T) -> &Item,
    ranking: Ranking,
) -> Ranking {
    let priority = |item: &Item| item.measures.components().priority();
    let applied = match ranking {
        Ranking::Weighted if values.iter().all(|v| priority(item(v)).is_some()) => ranking,
        _ => Ranking::Fallback,
    };
    values.sort_by(|a, b| {
        let (a, b) = (item(a), item(b));
        let fallback = |item: &Item| {
            (
                item.measures.imminent_exam().unwrap_or(i64::MAX),
                !item.retry,
                item.initial,
            )
        };
        let weighted = match applied {
            Ranking::Weighted => Reverse(priority(a)).cmp(&Reverse(priority(b))),
            Ranking::Fallback => std::cmp::Ordering::Equal,
        };
        weighted
            .then_with(|| fallback(a).cmp(&fallback(b)))
            .then_with(|| a.card.cycle_id.as_str().cmp(b.card.cycle_id.as_str()))
    });
    applied
}

/// Explication des quatre composantes et des critères de l'ordre de repli.
impl fmt::Display for Item {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let measures = &self.measures;
        let components = measures.components();
        write!(f, "Contrôle : ")?;
        match measures.exam_in {
            Some(0) => write!(f, "aujourd’hui")?,
            Some(days) => write!(f, "dans {days} j")?,
            None => write!(f, "aucun prévu")?,
        }
        writeln!(f, ", {} sur 100.", components.exam)?;
        write!(f, "Difficulté du cours : ")?;
        match components.difficulty {
            Some(value) => writeln!(
                f,
                "{} notion(s) difficile(s) sur {}, {value} sur 100.",
                measures.difficult.count, measures.difficult.total
            )?,
            None => writeln!(f, "non mesurée, aucune notion.")?,
        }
        writeln!(
            f,
            "Retard : {} j, {} sur 100.",
            measures.days_late, components.lateness
        )?;
        write!(f, "Difficulté historique de la matière : ")?;
        match components.history {
            Some(value) => writeln!(
                f,
                "{} restitution(s) sous le seuil sur {}, {value} sur 100.",
                measures
                    .recalls
                    .total
                    .saturating_sub(measures.recalls.count),
                measures.recalls.total
            )?,
            None => writeln!(
                f,
                "non mesurée, moins de {MIN_RECALLS} restitutions enregistrées."
            )?,
        }
        if self.retry {
            writeln!(f, "Rattrapage en cours.")?;
        }
        if self.initial != self.due {
            let initial = french(self.initial);
            return writeln!(f, "Prévu le {initial}, déplacé au {}.", french(self.due));
        }
        writeln!(f, "Prévu le {}.", french(self.due))
    }
}
