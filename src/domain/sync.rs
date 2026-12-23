//! Synchronisation facultative d'un profil rattaché (#44) : ce qui part, ce qui reste,
//! et ce que l'appareil échange avec le service.
use super::{account::RemoteProfileId, course::ChapterId, cycle::CycleId, engine::Attempt};
use chrono::NaiveDate;
use serde_json::Value;

/// Version de la forme des objets. Un appareil ne range rien d'une version plus récente.
pub const FORMAT: i64 = 1;

/// Deux accords séparés, chacun donné et retiré à part.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Usage {
    /// Les J et tout ce qui sert à réviser.
    Reviews,
    /// Les copies : pièces, et tout ce qui en dérive.
    Documents,
}

/// Réglages de cet appareil pour un profil. Tout est désactivé au départ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Settings {
    pub reviews: bool,
    pub documents: bool,
}

impl Settings {
    /// Une pièce se rattache à un cours : elle ne part que si les deux sont actifs.
    pub fn sends(self, usage: Usage) -> bool {
        match usage {
            Usage::Reviews => self.reviews,
            Usage::Documents => self.reviews && self.documents,
        }
    }
}

/// Ce que l'accord sur les J envoie, à montrer en entier avant de le demander.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sent {
    ProfileName,
    TimeZone,
    Programs,
    Preferences,
    Subjects,
    Capacity,
    Courses,
    Supports,
    SheetPictures,
    Reviews,
    Exams,
    Preparations,
}

impl Sent {
    pub const ALL: [Self; 12] = [
        Self::ProfileName,
        Self::TimeZone,
        Self::Programs,
        Self::Preferences,
        Self::Subjects,
        Self::Capacity,
        Self::Courses,
        Self::Supports,
        Self::SheetPictures,
        Self::Reviews,
        Self::Exams,
        Self::Preparations,
    ];
}

/// Ce que l'accord sur les J n'envoie jamais.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Withheld {
    Establishment,
    Teachers,
    Timetable,
    Reminders,
    /// Connexion à l'établissement et correspondances de l'import (#27). Les matières et
    /// les notes importées partent comme celles que l'élève saisit.
    SchoolImport,
    /// Elles ont leur propre accord.
    Documents,
}

impl Withheld {
    pub const ALL: [Self; 6] = [
        Self::Establishment,
        Self::Teachers,
        Self::Timetable,
        Self::Reminders,
        Self::SchoolImport,
        Self::Documents,
    ];
}

/// Genre d'un objet synchronisé, dans l'ordre où l'un peut dépendre du précédent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Profile,
    Capacity,
    Subject,
    Chapter,
    Course,
    Notion,
    Deck,
    Exam,
    Cycle,
    /// Image d'une fiche, ou bloc qu'elle garde à part. Désignée par son empreinte.
    Picture,
    Support,
}

impl Kind {
    pub const ALL: [Self; 11] = [
        Self::Profile,
        Self::Capacity,
        Self::Subject,
        Self::Chapter,
        Self::Course,
        Self::Notion,
        Self::Deck,
        Self::Exam,
        Self::Cycle,
        Self::Picture,
        Self::Support,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Profile => "profile",
            Self::Capacity => "capacity",
            Self::Subject => "subject",
            Self::Chapter => "chapter",
            Self::Course => "course",
            Self::Notion => "notion",
            Self::Deck => "deck",
            Self::Exam => "exam",
            Self::Cycle => "cycle",
            Self::Picture => "picture",
            Self::Support => "support",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// L'accord qui couvre ce genre. Les pièces (#28) apporteront le leur.
    pub fn usage(self) -> Usage {
        Usage::Reviews
    }
}

/// Opération du journal, à envoyer telle quelle jusqu'à la réponse.
#[derive(Clone, PartialEq)]
pub struct Operation {
    pub key: String,
    pub kind: Kind,
    pub id: String,
    /// Révision connue de l'appareil, 0 pour un objet neuf.
    pub base: i64,
    /// Absent : suppression.
    pub content: Option<Value>,
}

/// Le contenu est celui de l'élève : il reste hors des messages de mise au point.
impl std::fmt::Debug for Operation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Operation({}, base {})", self.kind.name(), self.base)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Accepted,
    /// Un autre appareil a écrit avant : relire, fusionner, renvoyer.
    Conflict,
    /// Objet supprimé depuis, à ne pas faire revenir.
    Deleted,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Receipt {
    pub key: String,
    pub verdict: Verdict,
    pub revision: i64,
}

/// Objet lu sur le service.
#[derive(Clone, PartialEq)]
pub struct Received {
    /// Tel que reçu : un genre inconnu vient d'une version plus récente.
    pub kind: String,
    pub id: String,
    pub revision: i64,
    pub content: Option<Value>,
}

impl std::fmt::Debug for Received {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Received({}, révision {})", self.kind, self.revision)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub objects: Vec<Received>,
    /// Curseur à garder une fois la page enregistrée.
    pub next: i64,
    pub more: bool,
}

/// Ce que le service dit d'un profil avant tout échange.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteState {
    /// Nom du profil sur le service.
    pub name: String,
    pub settings: Settings,
    /// Absente tant qu'aucun accord n'a été donné.
    pub epoch: Option<String>,
}

/// Où reprendre un échange.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Position {
    pub epoch: String,
    pub cursor: i64,
    /// Lecture entière en cours, commencée à 0.
    pub whole: bool,
}

/// Accord ou retrait que le service n'a pas encore reçu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    Agree { usage: Usage, text: String },
    Withdraw { usage: Usage, erase: bool },
}

/// Situation d'un profil, pour l'écran.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Situation {
    /// Absent : profil non rattaché, rien ne peut partir.
    pub remote: Option<RemoteProfileId>,
    pub settings: Settings,
    /// Objets changés ici que le service n'a pas confirmés.
    pub waiting: usize,
    /// Cycles dont l'élève doit choisir le résultat.
    pub disputes: usize,
    /// Objets disparus du service pendant une longue absence, à garder ou à retirer.
    pub missing: usize,
}

/// Objet connu de cet appareil et disparu du service pendant une longue absence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Missing {
    pub kind: Kind,
    /// Titre, recto ou date, à montrer.
    pub label: String,
}

/// Une des suites possibles d'un cycle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// À redonner pour choisir cette suite.
    pub id: String,
    /// Suite en vigueur en attendant le choix.
    pub current: bool,
    /// Premier résultat qui diffère des autres suites.
    pub attempt: Attempt,
    /// Séances faites ensuite dans cette suite, écartées avec elle.
    pub later: usize,
    /// Prochaine date prévue, avant le nouveau calcul. Absente d'un cycle fini.
    pub due: Option<NaiveDate>,
}

/// Même J terminé différemment sur deux appareils. Tout est gardé jusqu'au choix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dispute {
    pub cycle: CycleId,
    /// Version du cycle montré, à redonner avec le choix.
    pub version: i64,
    pub subject_name: String,
    pub chapter: ChapterId,
    pub chapter_title: String,
    /// Titre du cours suivi, absent pour un chapitre.
    pub course_title: Option<String>,
    /// La suite en vigueur d'abord.
    pub choices: Vec<Choice>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_document_needs_both_settings() {
        let sends = |reviews, documents| {
            let settings = Settings { reviews, documents };
            (
                settings.sends(Usage::Reviews),
                settings.sends(Usage::Documents),
            )
        };
        assert_eq!(sends(false, false), (false, false));
        assert_eq!(sends(true, false), (true, false));
        assert_eq!(sends(false, true), (false, false));
        assert_eq!(sends(true, true), (true, true));
        assert!(!Settings::default().sends(Usage::Reviews));
    }

    #[test]
    fn content_stays_out_of_debug_messages() {
        let content = Some(serde_json::json!({ "name": "ZZTEXTE" }));
        let sent = Operation {
            key: "k".into(),
            kind: Kind::Subject,
            id: "a".into(),
            base: 0,
            content: content.clone(),
        };
        let received = Received {
            kind: "subject".into(),
            id: "a".into(),
            revision: 1,
            content,
        };
        assert!(!format!("{sent:?} {received:?}").contains("ZZ"));
    }
}
