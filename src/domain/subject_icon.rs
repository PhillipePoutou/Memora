//! Pictogrammes des matières : catalogue et façon de les montrer.
//!
//! Les icônes de navigation (MJ-DESIGN-003) n'en font pas partie.
use super::{color::Color, preferences::Theme, subject::IconId};

/// Pictogramme du catalogue.
#[derive(Debug, PartialEq, Eq)]
pub struct SubjectIcon {
    /// Valeur enregistrée dans la matière. Une fois livrée, elle ne change plus.
    pub id: &'static str,
    /// Nom montré au choix de l'icône.
    pub label: &'static str,
    /// Texte de remplacement du pictogramme.
    pub alt: &'static str,
    /// Dessin de `assets/matieres`, au trait et en `currentColor`.
    pub svg: &'static str,
}

macro_rules! icon {
    ($id:literal, $label:literal, $alt:literal) => {
        SubjectIcon {
            id: $id,
            label: $label,
            alt: $alt,
            svg: include_str!(concat!("../../assets/matieres/", $id, ".svg")),
        }
    };
}

/// Celui d'une matière sans pictogramme, ou avec un identifiant inconnu.
const GENERIC: SubjectIcon = icon!("generic", "Générique", "Pictogramme de matière");

/// Dans l'ordre proposé au choix.
pub static CATALOG: [SubjectIcon; 18] = [
    GENERIC,
    icon!("french", "Français", "Pictogramme de français"),
    icon!(
        "mathematics",
        "Mathématiques",
        "Pictogramme de mathématiques"
    ),
    icon!(
        "history-geography",
        "Histoire-géographie",
        "Pictogramme d’histoire-géographie"
    ),
    icon!(
        "civics",
        "Enseignement moral et civique",
        "Pictogramme d’enseignement moral et civique"
    ),
    icon!(
        "languages",
        "Langues vivantes",
        "Pictogramme de langues vivantes"
    ),
    icon!(
        "ancient-languages",
        "Langues anciennes",
        "Pictogramme de langues anciennes"
    ),
    icon!("philosophy", "Philosophie", "Pictogramme de philosophie"),
    icon!(
        "economics",
        "Sciences économiques et sociales",
        "Pictogramme de sciences économiques et sociales"
    ),
    icon!("science", "Sciences", "Pictogramme de sciences"),
    icon!(
        "physics-chemistry",
        "Physique-chimie",
        "Pictogramme de physique-chimie"
    ),
    icon!(
        "life-earth-science",
        "Sciences de la vie et de la Terre",
        "Pictogramme de sciences de la vie et de la Terre"
    ),
    icon!("technology", "Technologie", "Pictogramme de technologie"),
    icon!("computing", "Informatique", "Pictogramme d’informatique"),
    icon!("health", "Santé", "Pictogramme de santé"),
    icon!("arts", "Arts", "Pictogramme d’arts"),
    icon!("music", "Musique", "Pictogramme de musique"),
    icon!(
        "sport",
        "Éducation physique et sportive",
        "Pictogramme d’éducation physique et sportive"
    ),
];

/// Ce qu'un écran montre d'une matière.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SubjectMark {
    pub icon: &'static SubjectIcon,
    /// Teinte du pictogramme sur le fond du thème.
    pub tint: Color,
}

/// Pictogramme d'une matière, pour tous les écrans. Un identifiant inconnu donne
/// le pictogramme générique à l'affichage seulement : la matière garde le sien.
/// La teinte se lit sur le fond du thème, quelle que soit la couleur choisie.
pub fn subject_mark(icon: &IconId, color: Color, theme: Theme) -> SubjectMark {
    SubjectMark {
        icon: CATALOG
            .iter()
            .find(|entry| entry.id == icon.as_str())
            .unwrap_or(&CATALOG[0]),
        tint: color.readable_on(theme),
    }
}
