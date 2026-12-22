//! Nombre de J affichables autour du cerveau, commun à l'aperçu et à Aujourd'hui.
use super::preferences::CardSize;

/// Surface mesurée par le client, en pixels logiques, zones de commande exclues.
/// Le cerveau en occupe le centre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Surface {
    pub width: u32,
    pub height: u32,
    pub brain_diameter: u32,
}

/// Espace minimal entre deux bulles, et entre une bulle et le cerveau.
pub const GAP: u32 = 16;

impl CardSize {
    /// Largeur et hauteur d'une bulle. Valeurs provisoires, à valider sur maquette.
    pub fn dimensions(self) -> (u32, u32) {
        match self {
            Self::Compact => (120, 64),
            Self::Standard => (160, 88),
            Self::Large => (208, 120),
        }
    }

    /// Plafond d'affichage. Quatre en taille standard est la référence du produit,
    /// les deux autres valeurs sont provisoires.
    fn most(self) -> u32 {
        match self {
            Self::Compact => 6,
            Self::Standard => 4,
            Self::Large => 3,
        }
    }
}

/// Emplacements sans chevauchement ni débordement. Ne dépend pas des J existants :
/// l'aperçu n'a donc rien à créer.
pub fn visible_capacity(surface: Surface, size: CardSize) -> u32 {
    let Surface {
        width,
        height,
        brain_diameter: brain,
    } = surface;
    if brain > width || brain > height {
        return 0;
    }
    let beside = ((width - brain) / 2).saturating_sub(GAP);
    let above = ((height - brain) / 2).saturating_sub(GAP);
    let fit = |w, h| {
        let (card_w, card_h) = size.dimensions();
        let along = |room: u32, card| room.saturating_add(GAP) / (card + GAP);
        along(w, card_w).saturating_mul(along(h, card_h))
    };
    // Deux découpages autour du cerveau : colonnes sur toute la hauteur (écran
    // large) ou bandes sur toute la largeur (écran étroit).
    let columns = fit(beside, height).saturating_add(fit(brain, above));
    let rows = fit(width, above).saturating_add(fit(beside, brain));
    columns.max(rows).saturating_mul(2).min(size.most())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn capacities(width: u32, height: u32, brain_diameter: u32) -> [u32; 3] {
        CardSize::ALL.map(|size| {
            visible_capacity(
                Surface {
                    width,
                    height,
                    brain_diameter,
                },
                size,
            )
        })
    }

    #[test]
    fn size_changes_the_announced_number() {
        assert_eq!(capacities(1280, 720, 420), [6, 4, 3], "ordinateur");
        assert_eq!(capacities(390, 600, 240), [6, 4, 2], "téléphone");
    }

    #[test]
    fn smaller_cards_never_show_fewer() {
        for width in (0..2000).step_by(37) {
            for height in (0..1400).step_by(41) {
                for brain in [0, 120, 240, 420] {
                    let [compact, standard, large] = capacities(width, height, brain);
                    assert!(compact >= standard && standard >= large);
                }
            }
        }
    }

    #[test]
    fn announces_nothing_without_room() {
        assert_eq!(capacities(250, 250, 240), [0, 0, 0]);
        assert_eq!(capacities(100, 100, 240), [0, 0, 0]);
        assert_eq!(capacities(u32::MAX, u32::MAX, 0), [6, 4, 3]);
    }
}
