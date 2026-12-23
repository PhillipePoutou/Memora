//! Réglages des sons d'un profil (#37). Le cœur ne joue rien : il dit seulement ce que
//! l'élève a choisi.

/// Volume des sons, en pour cent. Jamais nul : couper passe par `enabled`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Volume(u8);

impl Volume {
    /// Volumes proposés, du plus faible au plus fort.
    pub const STEPS: [Self; 5] = [Self(20), Self(40), Self(60), Self(80), Self(100)];

    /// `None` hors de 1 à 100.
    pub fn new(percent: u8) -> Option<Self> {
        (1..=100).contains(&percent).then_some(Self(percent))
    }

    pub fn percent(self) -> u8 {
        self.0
    }
}

impl Default for Volume {
    fn default() -> Self {
        Self(40)
    }
}

/// Coupés au départ : un son ne surprend personne en classe ou en bibliothèque.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SoundSettings {
    pub enabled: bool,
    pub volume: Volume,
}
