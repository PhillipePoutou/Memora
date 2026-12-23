//! Aide pédagogique après plusieurs échecs de suite sur un même cycle. Calcul pur.
//!
//! L'aide se déduit des scores : rien n'est enregistré quand elle est proposée,
//! suivie ou refusée. Ses conseils sont écrits d'avance, sans IA.
use super::{
    engine::{Score, Step},
    review::Item,
    support::Support,
};

/// Échecs de suite qui font proposer l'aide, à ce rang seulement.
pub const FAILURES_BEFORE_HELP: usize = 3;

/// Restitutions sous le seuil depuis la dernière réussite, à partir des séances
/// d'un cycle, **de la plus récente à la plus ancienne**. J0 ne compte pas.
pub fn failure_streak(newest_first: impl IntoIterator<Item = (Step, Score)>) -> usize {
    newest_first
        .into_iter()
        .filter(|(step, _)| !step.is_learning())
        .take_while(|(step, score)| *score < step.threshold())
        .count()
}

/// Vrai pour le troisième échec de suite : ni avant, ni après, jusqu'à la
/// prochaine réussite. `newest_first` commence par la séance jugée.
pub fn is_offered(newest_first: impl IntoIterator<Item = (Step, Score)>) -> bool {
    failure_streak(newest_first) == FAILURES_BEFORE_HELP
}

/// Vrai tant que les échecs d'affilée d'un entretien justifient de proposer une
/// reprise en apprentissage. `newest_first` comme pour [`failure_streak`].
pub fn suggests_relearning(newest_first: impl IntoIterator<Item = (Step, Score)>) -> bool {
    failure_streak(newest_first) >= FAILURES_BEFORE_HELP
}

/// Piste proposée à l'élève.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tip {
    ActiveRecall,
    SplitChapter,
    FragileNotions,
    Cards,
}

impl Tip {
    pub fn title(self) -> &'static str {
        match self {
            Self::ActiveRecall => "Se rappeler avant de relire",
            Self::SplitChapter => "Découper le chapitre",
            Self::FragileNotions => "Revoir les notions fragiles",
            Self::Cards => "S’entraîner avec les cartes",
        }
    }

    pub fn advice(self) -> &'static str {
        match self {
            Self::ActiveRecall => {
                "Ferme ton cours, puis écris ou dis à voix haute ce dont tu te \
                 souviens. Rouvre-le ensuite pour compléter."
            }
            Self::SplitChapter => {
                "Travaille une petite partie à la fois et vérifie ce que tu as \
                 retenu avant de passer à la suivante."
            }
            Self::FragileNotions => {
                "Repère les notions qui te résistent, signale-les et reprends-les \
                 en premier."
            }
            Self::Cards => {
                "Réponds de mémoire avant de retourner chaque carte, puis refais \
                 celles que tu as manquées."
            }
        }
    }
}

/// Aide proposée dans la séance. L'élève la suit ou la ferme, et poursuit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Help {
    /// Notions de la séance signalées difficiles. Peut être vide.
    pub fragile: Vec<Item>,
    /// Cartes proposées pour ce J, recto ou texte troué seuls. Vide sans carte.
    pub cards: Vec<Support>,
}

impl Help {
    /// Pistes à montrer, dans l'ordre. Les cartes seulement s'il y en a.
    pub fn tips(&self) -> Vec<Tip> {
        let mut tips = vec![Tip::ActiveRecall, Tip::SplitChapter, Tip::FragileNotions];
        if !self.cards.is_empty() {
            tips.push(Tip::Cards);
        }
        tips
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::engine::RuleVersion;

    fn attempt(day: i64, score: i64) -> (Step, Score) {
        let step = RuleVersion::V1.step(day).unwrap();
        (step, Score::new(score).unwrap())
    }

    #[test]
    fn only_the_third_failure_in_a_row_offers_help() {
        // Chaque score est jugé au seuil de son palier : 60 à J3, 50 à J1.
        let failed = attempt(3, 59);
        for (count, offered) in [(1, false), (2, false), (3, true), (4, false), (6, false)] {
            assert_eq!(is_offered(vec![failed; count]), offered, "{count}");
        }
        assert_eq!(failure_streak([failed, attempt(3, 60), failed]), 1);
        assert_eq!(failure_streak([attempt(1, 0), failed, attempt(1, 49)]), 3);
        // J0 n'est pas une restitution, quel que soit son score.
        assert_eq!(failure_streak([failed, failed, attempt(0, 0)]), 2);
    }
}
