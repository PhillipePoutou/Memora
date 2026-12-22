/// Taille des bulles de J autour du cerveau (préférence `j_card_size`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CardSize {
    Compact,
    #[default]
    Standard,
    Large,
}

impl CardSize {
    pub const ALL: [Self; 3] = [Self::Compact, Self::Standard, Self::Large];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Theme {
    #[default]
    Dark,
    Light,
}

/// Préférences propres à un profil. Le cerveau est commun à tous : il n'existe
/// aucun choix d'animation.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Preferences {
    pub card_size: CardSize,
    pub theme: Theme,
}
