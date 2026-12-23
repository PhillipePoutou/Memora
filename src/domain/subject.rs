//! Matières d'un profil, et propositions selon le programme.
use super::{
    color::Color,
    profile::Invalid,
    program::{LyceeGrade, LyceeTrack, MedicineStage, Program, text},
};
use std::str::FromStr;
use unicode_normalization::UnicodeNormalization;

/// Identifiant stable : il ne change ni avec le nom, ni avec la couleur.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SubjectId(String);

impl SubjectId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Référence d'une icône du catalogue (`subject_icon`). Un identifiant hors
/// catalogue est conservé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconId(String);

impl IconId {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Valeur déjà enregistrée, reprise sans contrôle : une icône qu'une autre
    /// version a écrite ne doit pas rendre la matière illisible.
    pub(crate) fn stored(id: String) -> Self {
        Self(id)
    }
}

impl Default for IconId {
    fn default() -> Self {
        Self("generic".to_owned())
    }
}

/// Minuscules ASCII, chiffres et traits d'union, 64 caractères au plus.
impl FromStr for IconId {
    type Err = Invalid;
    fn from_str(id: &str) -> Result<Self, Invalid> {
        let allowed = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-';
        if id.is_empty() || id.len() > 64 || !id.bytes().all(allowed) {
            return Err(Invalid::Icon);
        }
        Ok(Self(id.to_owned()))
    }
}

/// Poids de la matière dans les notes, au centième. Sans lien avec la difficulté.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Coefficient(u16);

impl Coefficient {
    /// 150 vaut un coefficient de 1,5.
    pub fn from_hundredths(value: u32) -> Result<Self, Invalid> {
        match u16::try_from(value) {
            Ok(value @ 1..=10_000) => Ok(Self(value)),
            _ => Err(Invalid::Coefficient),
        }
    }
    pub fn hundredths(self) -> u32 {
        self.0.into()
    }
}

impl Default for Coefficient {
    fn default() -> Self {
        Self(100)
    }
}

/// Difficulté ressentie, de 1 (facile) à 5 (très difficile).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Difficulty(u8);

impl Difficulty {
    pub fn new(level: u8) -> Result<Self, Invalid> {
        match level {
            1..=5 => Ok(Self(level)),
            _ => Err(Invalid::Difficulty),
        }
    }
    pub fn level(self) -> u8 {
        self.0
    }
}

/// Ce que l'élève renseigne et peut corriger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubjectDetails {
    pub name: String,
    pub color: Color,
    pub icon: IconId,
    pub teacher: Option<String>,
    pub coefficient: Coefficient,
    pub difficulty: Option<Difficulty>,
}

impl SubjectDetails {
    /// Matière à compléter : seuls le nom et la couleur sont demandés.
    pub fn new(name: impl Into<String>, color: Color) -> Self {
        Self {
            name: name.into(),
            color,
            icon: IconId::default(),
            teacher: None,
            coefficient: Coefficient::default(),
            difficulty: None,
        }
    }

    pub fn normalized(self) -> Result<Self, Invalid> {
        let name = spaced(&self.name);
        if name.is_empty() {
            return Err(Invalid::EmptySubjectName);
        }
        Ok(Self {
            name,
            teacher: self.teacher.as_deref().and_then(text),
            ..self
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subject {
    pub id: SubjectId,
    /// Augmente à chaque modification, pour refuser une écriture périmée.
    pub version: i64,
    pub created_utc: i64,
    pub details: SubjectDetails,
}

/// Forme enregistrée d'un nom : accents composés (NFC), espaces simples, sans
/// caractère de contrôle ni espace de largeur nulle. Vide s'il ne reste que des
/// espaces et des liants. Les autres caractères invisibles sont conservés.
pub(crate) fn spaced(name: &str) -> String {
    // Composer après le retrait : un caractère retiré peut séparer un accent.
    let kept: String = name
        .chars()
        .filter(|c| c.is_whitespace() || !c.is_control())
        .filter(|c| !matches!(c, '\u{200B}' | '\u{2060}' | '\u{FEFF}'))
        .nfc()
        .collect();
    // Sans liste des mots : un texte reçu d'une archive peut en compter des millions.
    let mut spaced = String::with_capacity(kept.len());
    for word in kept.split_whitespace() {
        if !spaced.is_empty() {
            spaced.push(' ');
        }
        spaced.push_str(word);
    }
    // Les liants ne se voient qu'entre d'autres caractères.
    if spaced
        .chars()
        .all(|c| matches!(c, ' ' | '\u{200C}' | '\u{200D}'))
    {
        String::new()
    } else {
        spaced
    }
}

/// Forme comparée pour repérer un doublon : ni la casse, ni les espaces, ni la
/// façon de coder les accents, ni la forme de l'apostrophe ne comptent.
pub fn name_key(name: &str) -> String {
    // La saisie automatique remplace souvent l'apostrophe droite.
    spaced(name)
        .to_lowercase()
        .replace(['\u{2018}', '\u{2019}', '\u{2BC}'], "'")
}

/// Couleurs de départ, attribuées à tour de rôle.
pub const PALETTE: [Color; 8] = [
    Color::rgb(0x43, 0x38, 0xCA),
    Color::rgb(0xD9, 0x46, 0x5F),
    Color::rgb(0x0F, 0x8B, 0x8D),
    Color::rgb(0xE0, 0x8A, 0x1E),
    Color::rgb(0x92, 0x5A, 0xFF),
    Color::rgb(0x2E, 0x8B, 0x57),
    Color::rgb(0x1D, 0x6F, 0xD1),
    Color::rgb(0xB0, 0x3A, 0x8C),
];

/// Noms proposés pour un programme, que l'élève reste libre d'ajouter, de
/// renommer ou d'ignorer. Listes indicatives, pas des programmes officiels.
pub fn suggested_names(program: &Program) -> Vec<String> {
    let mut names: Vec<&str> = Vec::new();
    let mut declared: &[String] = &[];
    match program {
        Program::College(grade) => {
            names.extend([
                "Français",
                "Mathématiques",
                "Histoire-géographie",
                "Enseignement moral et civique",
                "Langue vivante 1",
                "Arts plastiques",
                "Éducation musicale",
                "Éducation physique et sportive",
            ]);
            if *grade == super::program::CollegeGrade::Sixieme {
                names.push("Sciences et technologie");
            } else {
                names.extend([
                    "Langue vivante 2",
                    "Sciences de la vie et de la Terre",
                    "Physique-chimie",
                    "Technologie",
                ]);
            }
        }
        Program::Lycee {
            grade,
            track,
            specialties,
        } => {
            declared = specialties;
            names.extend([
                "Histoire-géographie",
                "Langue vivante A",
                "Enseignement moral et civique",
                "Éducation physique et sportive",
            ]);
            if *track == Some(LyceeTrack::Professionnelle) {
                names.extend([
                    "Français",
                    "Mathématiques",
                    "Prévention santé environnement",
                    "Arts appliqués",
                ]);
            } else {
                names.push("Langue vivante B");
                names.push(if *grade == LyceeGrade::Terminale {
                    "Philosophie"
                } else {
                    "Français"
                });
                match (grade, track) {
                    (LyceeGrade::Seconde, _) => names.extend([
                        "Mathématiques",
                        "Physique-chimie",
                        "Sciences de la vie et de la Terre",
                        "Sciences économiques et sociales",
                        "Sciences numériques et technologie",
                    ]),
                    (_, Some(LyceeTrack::Generale)) => names.push("Enseignement scientifique"),
                    (_, Some(LyceeTrack::Technologique)) => names.push("Mathématiques"),
                    _ => (),
                }
            }
        }
        Program::Medicine(stage) => match stage {
            MedicineStage::Pass | MedicineStage::Las => names.extend([
                "Biochimie",
                "Biologie cellulaire",
                "Biophysique",
                "Biostatistiques",
                "Anatomie",
                "Physiologie",
                "Santé publique",
                "Sciences humaines et sociales",
            ]),
            MedicineStage::Year(_) => names.extend([
                "Anatomie",
                "Physiologie",
                "Sémiologie",
                "Pharmacologie",
                "Santé publique",
            ]),
        },
        Program::Other { modules, .. } => declared = modules,
    }
    let mut kept: Vec<String> = Vec::new();
    for name in names
        .into_iter()
        .chain(declared.iter().map(String::as_str))
        .map(spaced)
    {
        if !name.is_empty() && !kept.iter().any(|k| name_key(k) == name_key(&name)) {
            kept.push(name);
        }
    }
    kept
}
