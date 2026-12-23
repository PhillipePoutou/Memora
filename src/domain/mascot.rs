//! La mascotte (#34) : quel état montrer, et quand. Calcul pur, commun à tous les clients.
//!
//! Elle accompagne et ne juge jamais : un score, un échec isolé ou un retard ne changent
//! rien à son humeur. Sa contrariété vise un souci de Memora, pas l'élève.

/// Les cinq états.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mood {
    Neutral,
    /// Concentration.
    Focus,
    /// Contrariété douce.
    Concern,
    Help,
    Victory,
}

impl Mood {
    pub const ALL: [Self; 5] = [
        Self::Neutral,
        Self::Focus,
        Self::Concern,
        Self::Help,
        Self::Victory,
    ];

    /// Ce que montre le dessin, pour qui ne le voit pas.
    pub fn description(self) -> &'static str {
        match self {
            Self::Neutral => "La mascotte de Memora sourit.",
            Self::Focus => "La mascotte de Memora se concentre, les yeux fermés.",
            Self::Concern => "La mascotte de Memora réfléchit, un peu embêtée.",
            Self::Help => "La mascotte de Memora tend une étoile pour t’éclairer.",
            Self::Victory => "La mascotte de Memora saute de joie, les bras levés.",
        }
    }
}

/// Ce que vit l'élève, là où la mascotte peut paraître.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Situation {
    /// Rien n'est encore saisi.
    Welcome,
    /// La journée, en nombre de J et de préparations.
    Day {
        done: usize,
        left: usize,
        preparations_left: usize,
    },
    /// Restitution de mémoire, avant le score.
    Recall,
    /// Score confirmé. `help` : l'aide après plusieurs échecs de suite est proposée
    /// (`help::is_offered`) et l'élève ne l'a pas fermée.
    Scored { help: bool },
    /// Memora n'arrive pas à lire ses données.
    Trouble,
}

/// `None` : elle ne paraît pas, et rien ne la remplace.
pub fn mood(situation: Situation) -> Option<Mood> {
    match situation {
        Situation::Welcome => Some(Mood::Neutral),
        // Des J attendent, en retard ou non : ils suffisent.
        Situation::Day { left: 1.., .. } => None,
        Situation::Day {
            done: 1..,
            preparations_left: 0,
            ..
        } => Some(Mood::Victory),
        // Jour sans J, ou préparations encore à faire : rien à fêter, rien à regretter.
        Situation::Day { .. } => Some(Mood::Neutral),
        Situation::Recall => Some(Mood::Focus),
        Situation::Scored { help } => help.then_some(Mood::Help),
        Situation::Trouble => Some(Mood::Concern),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{
        engine::{RuleVersion, Score},
        help::is_offered,
    };

    fn day(done: usize, left: usize, preparations_left: usize) -> Option<Mood> {
        mood(Situation::Day {
            done,
            left,
            preparations_left,
        })
    }

    #[test]
    fn only_a_day_really_finished_is_a_victory() {
        assert_eq!(day(3, 0, 0), Some(Mood::Victory));
        assert_eq!(day(0, 0, 0), Some(Mood::Neutral), "jour vide");
        assert_eq!(day(3, 0, 1), Some(Mood::Neutral), "préparation à faire");
        for (done, left, preparations) in [(0, 1, 0), (5, 1, 0), (2, 9, 3)] {
            assert_eq!(day(done, left, preparations), None);
        }
    }

    /// Un échec isolé ne provoque rien, le troisième de suite propose l'aide de #46.
    #[test]
    fn failures_bring_help_and_never_a_reproach() {
        let step = RuleVersion::V1.step(3).unwrap();
        for percent in [0, 30, 59] {
            let failed = (step, Score::new(percent).unwrap());
            for (count, expected) in [(1, None), (2, None), (3, Some(Mood::Help)), (4, None)] {
                let help = is_offered(vec![failed; count]);
                assert_eq!(mood(Situation::Scored { help }), expected, "{count}");
            }
        }
    }

    /// Quoi que fasse l'élève, la contrariété reste réservée aux soucis de Memora.
    #[test]
    fn concern_is_only_about_memora_itself() {
        let mut all = vec![Situation::Welcome, Situation::Recall];
        all.extend([true, false].map(|help| Situation::Scored { help }));
        for done in 0..3 {
            for left in 0..3 {
                all.extend((0..3).map(|preparations_left| Situation::Day {
                    done,
                    left,
                    preparations_left,
                }));
            }
        }
        for situation in all {
            assert_ne!(mood(situation), Some(Mood::Concern), "{situation:?}");
        }
        assert_eq!(mood(Situation::Trouble), Some(Mood::Concern));
    }

    #[test]
    fn each_mood_is_described_without_blame() {
        for (rank, mood) in Mood::ALL.iter().enumerate() {
            let text = mood.description();
            assert!(text.starts_with("La mascotte de Memora"), "{text}");
            let others = &Mood::ALL[..rank];
            assert!(others.iter().all(|other| other.description() != text));
            for word in [
                "échec", "raté", "faute", "retard", "déçu", "triste", "dommage",
            ] {
                assert!(!text.to_lowercase().contains(word), "{text}");
            }
        }
    }
}
