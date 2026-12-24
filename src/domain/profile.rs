use super::{
    preferences::Preferences,
    program::{Program, text},
    time_zone::TimeZone,
};
use std::fmt;

/// Identifiant stable, propriétaire de tous les objets de l'élève. Il ne change
/// ni avec le nom, ni avec le niveau.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ProfileId(String);

impl ProfileId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub id: ProfileId,
    /// Augmente à chaque modification, pour refuser une écriture périmée.
    pub version: i64,
    pub created_utc: i64,
    pub details: ProfileDetails,
}

/// De quoi choisir un profil, lisible même si le reste du profil ne l'est pas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileSummary {
    pub id: ProfileId,
    pub name: String,
}

/// Ce que l'élève renseigne et peut corriger. Aucun identifiant de connexion n'y
/// figure : un compte distant reste facultatif et séparé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileDetails {
    pub name: String,
    /// Absent seulement pour un profil créé avant l'ajout du niveau.
    pub program: Option<Program>,
    pub establishment: Option<String>,
    pub time_zone: TimeZone,
    pub preferences: Preferences,
}

/// Programme suivi à partir d'un instant. Les précédents restent consultables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramPeriod {
    pub program: Program,
    pub since_utc: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Invalid {
    EmptyName,
    MissingProgram,
    EmptyCourse,
    StudyYear,
    EmptySubjectName,
    /// Une autre matière du profil porte déjà ce nom.
    DuplicateSubject,
    Color,
    Icon,
    Coefficient,
    Difficulty,
    /// Année hors de 1 à 9999, que la forme AAAA-MM-JJ ne sait pas écrire.
    Date,
    /// Simulation à une date déjà passée.
    PastDate,
    /// Échéance antérieure à la date du cours.
    Deadline,
    /// Une saisie rapide sans matière.
    MissingSubject,
    EmptyChapterTitle,
    EmptyNotionTitle,
    /// La matière a déjà un chapitre de ce titre.
    DuplicateChapter,
    /// Le chapitre a déjà un cours de ce titre à cette date.
    DuplicateCourse,
    /// Le cours a déjà une notion de ce titre.
    DuplicateNotion,
    /// Un nouvel ordre doit citer chaque notion du cours une seule fois.
    NotionOrder,
    /// La cible a déjà un cycle actif.
    ActiveCycle,
    /// Une évaluation sans chapitre.
    NoChapter,
    /// Un chapitre d'une autre matière que l'évaluation.
    ChapterSubject,
    /// Barème nul ou hors bornes.
    Scale,
    /// Note saisie sans barème.
    MissingScale,
    /// Note supérieure au barème.
    Score,
    /// Une évaluation annulée ne reçoit ni note ni mention.
    CancelledOutcome,
    /// Score hors de 0 à 100.
    RecallScore,
    /// Le cycle est archivé : il n'attend plus de révision.
    FinishedCycle,
    /// Séance antérieure à la date prévue.
    EarlyReview,
    /// Le score d'une séance ne se refait pas après la révélation du cours.
    ConfirmedScore,
    /// Reprise en apprentissage qui n'est pas proposée pour ce cycle.
    NoRelearning,
    /// Séance terminée sans auto-évaluation.
    MissingRecallScore,
    /// Préparation demandée le jour du contrôle ou après.
    PastExam,
    /// Heure illisible ou hors de 00:00 à 23:59.
    Time,
    /// Fin qui ne suit pas le début.
    Hours,
    /// Dernier jour d'un créneau antérieur au premier.
    Period,
    /// Alternance A/B sans semaine de repère.
    MissingWeekReference,
    /// Exception sur une date où le créneau n'a pas cours.
    NoOccurrence,
    /// Modification qui laisserait une exception hors de la récurrence.
    OrphanedException,
    EmptyCardFront,
    EmptyCardBack,
    /// Texte à trous sans aucun fragment masqué.
    NoGap,
    /// Fragment masqué qui ne montre aucun caractère.
    EmptyGap,
    /// Bord d'un trou au milieu d'un caractère composé.
    SplitCharacter,
    EmptySheetTitle,
    EmptySheetBody,
    EmptyDeckName,
    /// La matière a déjà un paquet de ce nom.
    DuplicateDeck,
    /// Paquet, chapitre, cours ou notion d'une autre matière que le support.
    SupportSubject,
    /// Une fiche ne se range pas dans un paquet.
    NotACard,
    /// Une carte ne devient pas une fiche, ni l'inverse.
    SupportKind,
    /// Fiche en blocs : la réécrire comme un texte simple en perdrait la structure.
    StructuredSheet,
    /// Bloc vide ou mal rempli, ou illustration sans description.
    SheetBlock,
    /// Image d'un autre format, abîmée ou trop grande.
    SheetImage,
    SheetTooLarge,
    /// Fichier qui n'est pas une fiche Memora, ou qui est abîmé.
    SheetFormat,
    /// Fiche écrite par une version plus récente de Memora.
    NewerSheet,
    /// Le J est déjà prévu à la date choisie.
    SameDate,
    /// Le cycle a déjà eu une séance à la date choisie, ou après.
    ReviewedThatDay,
    /// La séance attendue a un score confirmé : elle se termine avant tout
    /// déplacement.
    StartedReview,
    /// Déplacement avec des conflits, sans l'accord de l'élève.
    UnconfirmedConflicts,
    /// La révision attendue n'a pas été déplacée.
    NothingToUndo,
    /// Page d'un document qui n'est pas une image PNG ou JPEG lisible.
    DocumentPicture,
    /// Document sans page.
    NoPage,
    TooManyPages,
    /// Un nouvel ordre doit citer chaque page une seule fois.
    PageOrder,
    /// Recadrage ou masque vide, hors de la page, ou masques trop nombreux.
    PageZone,
    DocumentTitle,
    EmptyTranscript,
    TranscriptTooLong,
    /// L'élève n'a pas activé l'analyse.
    ExtractionOff,
    /// Aucun fournisseur d'analyse : la saisie manuelle reste.
    NoAnalyst,
    /// Moins de 15 ans, ou âge non dit : l'accord parental n'est pas encore recueilli.
    ParentalConsent,
    /// Ce qui partirait n'est plus ce que l'aperçu montrait.
    PreviewChanged,
    /// Ni texte lu ni texte saisi à jour : rien à proposer.
    NoDocumentText,
    /// Le cours de ce brouillon est créé : il ne change plus.
    DraftAccepted,
    /// Un cours de la matière porte déjà ce titre : à confirmer.
    PossibleDuplicate,
    /// Les pages ont changé depuis le brouillon : le relire et l'enregistrer.
    OutdatedDraft,
    /// Le document n'est rattaché à aucune évaluation.
    NoMarkedCopy,
    /// Le texte du document n'est pas relu par l'élève, ou les pages ont changé depuis.
    UnverifiedTranscript,
    /// Une copie ne se rattache pas à une évaluation annulée.
    CancelledExam,
    NoQuestion,
    /// Trop de questions, ou texte trop long.
    TooManyQuestions,
    /// Notion hors des chapitres de l'évaluation.
    QuestionNotion,
    /// L'élève a déjà donné l'autre réponse à cette proposition.
    SuggestionDecided,
    /// L'écart n'est accompagné d'aucune date à avancer.
    NothingToAdapt,
    /// Nombre de questions ou durée hors bornes.
    MockSettings,
    /// Trop de sujets d'exemple pour une matière, un enseignant et une année.
    TooManyExamples,
    /// Un sujet blanc de Memora, rempli ou non, n'est ni un exemple, ni une vraie copie.
    FilledMockCopy,
    /// Le document est déjà un exemple, ou la copie d'une vraie évaluation.
    DocumentInUse,
    /// Le document n'est la copie d'aucun sujet blanc.
    NoFilledCopy,
    /// Ce sujet a déjà ses questions.
    MockComposed,
    /// Un exemple a été supprimé depuis la préparation du sujet.
    MissingExample,
    /// Les questions de la copie ne sont pas toutes relues par l'élève.
    UnvalidatedCopy,
    /// Un caractère manque aux polices du PDF.
    Unprintable,
    /// Supports assistés sans aucun passage choisi.
    NoExcerpt,
    /// Trop de passages choisis, ou trop longs.
    TooManyExcerpts,
    /// Supports assistés sans aucun format choisi.
    NoFormat,
    /// Validation sans aucune suggestion choisie.
    NoSuggestion,
    /// Notion d'un autre cours que celui du brouillon.
    SuggestionNotion,
    /// Le support de cette suggestion est créé : elle ne change plus.
    SuggestionAccepted,
    /// Un support semblable existe, ou est choisi deux fois : à confirmer.
    DuplicateSupport,
}

impl ProfileDetails {
    pub fn normalized(self) -> Result<Self, Invalid> {
        Ok(Self {
            name: text(&self.name).ok_or(Invalid::EmptyName)?,
            program: self.program.map(Program::normalized).transpose()?,
            establishment: self.establishment.as_deref().and_then(text),
            ..self
        })
    }
}

impl fmt::Display for Invalid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::EmptyName => "le nom du profil est vide",
            Self::MissingProgram => "le niveau n'est pas renseigné",
            Self::EmptyCourse => "la formation n'est pas renseignée",
            Self::StudyYear => "l'année d'études commence à 1",
            Self::EmptySubjectName => "le nom de la matière est vide",
            Self::DuplicateSubject => "une matière porte déjà ce nom",
            Self::Color => "la couleur n'est pas valide",
            Self::Icon => "l'identifiant d'icône n'est pas valide",
            Self::Coefficient => "le coefficient va de 0,01 à 100",
            Self::Difficulty => "la difficulté va de 1 à 5",
            Self::Date => "l'année va de 1 à 9999",
            Self::PastDate => "la date choisie est déjà passée",
            Self::Deadline => "l'échéance précède la date du cours",
            Self::MissingSubject => "la matière n'est pas choisie",
            Self::EmptyChapterTitle => "le titre du chapitre est vide",
            Self::EmptyNotionTitle => "le titre de la notion est vide",
            Self::DuplicateChapter => "un chapitre porte déjà ce titre",
            Self::DuplicateCourse => "un cours porte déjà ce titre à cette date",
            Self::DuplicateNotion => "une notion porte déjà ce titre",
            Self::NotionOrder => "l'ordre doit citer chaque notion une seule fois",
            Self::ActiveCycle => "un cycle est déjà actif",
            Self::NoChapter => "aucun chapitre n'est choisi",
            Self::ChapterSubject => "un chapitre appartient à une autre matière",
            Self::Scale => "le barème va de 0,01 à 1 000",
            Self::MissingScale => "le barème de la note n'est pas renseigné",
            Self::Score => "la note dépasse le barème",
            Self::CancelledOutcome => "une évaluation annulée n'a pas de note",
            Self::RecallScore => "le score va de 0 à 100",
            Self::FinishedCycle => "le cycle est terminé",
            Self::EarlyReview => "la révision n'est pas encore due",
            Self::ConfirmedScore => "le score est déjà confirmé",
            Self::MissingRecallScore => "le score n'est pas confirmé",
            Self::NoRelearning => "aucune reprise en apprentissage n'est proposée",
            Self::PastExam => "le contrôle est déjà arrivé",
            Self::Time => "l'heure n'est pas valide",
            Self::Hours => "la fin doit suivre le début",
            Self::Period => "le dernier jour précède le premier",
            Self::MissingWeekReference => "aucune semaine A ou B n'est indiquée",
            Self::NoOccurrence => "le créneau n'a pas cours à cette date",
            Self::OrphanedException => "une annulation ou un déplacement ne serait plus rattaché",
            Self::EmptyCardFront => "le recto est vide",
            Self::EmptyCardBack => "le verso est vide",
            Self::NoGap => "aucun fragment n'est masqué",
            Self::EmptyGap => "un fragment masqué est vide",
            Self::SplitCharacter => "un trou coupe un caractère en deux",
            Self::EmptySheetTitle => "le titre de la fiche est vide",
            Self::EmptySheetBody => "la fiche est vide",
            Self::EmptyDeckName => "le nom du paquet est vide",
            Self::DuplicateDeck => "un paquet porte déjà ce nom",
            Self::SupportSubject => "l'élément choisi appartient à une autre matière",
            Self::NotACard => "seule une carte se range dans un paquet",
            Self::SupportKind => "une carte et une fiche ne s'échangent pas",
            Self::StructuredSheet => "cette fiche se modifie bloc par bloc",
            Self::SheetBlock => "un bloc de la fiche est incomplet",
            Self::SheetImage => "l'image n'est pas utilisable",
            Self::SheetTooLarge => "la fiche est trop grande",
            Self::SheetFormat => "ce fichier n'est pas une fiche lisible",
            Self::NewerSheet => "cette fiche vient d'une version plus récente de Memora",
            Self::SameDate => "la révision est déjà prévue à cette date",
            Self::ReviewedThatDay => "une séance de ce J a déjà eu lieu à cette date ou après",
            Self::StartedReview => "la séance est commencée : termine-la d'abord",
            Self::UnconfirmedConflicts => "cette date a des conflits à confirmer",
            Self::NothingToUndo => "aucun déplacement à annuler",
            Self::DocumentPicture => "la page n'est pas une image lisible",
            Self::NoPage => "un document garde au moins une page",
            Self::TooManyPages => "le document a trop de pages",
            Self::PageOrder => "l'ordre doit citer chaque page une seule fois",
            Self::PageZone => "une zone sort de la page ou est vide",
            Self::DocumentTitle => "le titre du document est trop long",
            Self::EmptyTranscript => "le texte est vide",
            Self::TranscriptTooLong => "le texte est trop long",
            Self::ExtractionOff => "l'analyse des documents n'est pas activée",
            Self::NoAnalyst => "aucun service d'analyse n'est disponible",
            Self::ParentalConsent => "l'analyse demande d'avoir 15 ans ou plus",
            Self::PreviewChanged => "le document a changé : l'aperçu est à revoir",
            Self::NoDocumentText => "le document n'a pas de texte à jour",
            Self::DraftAccepted => "le cours de ce brouillon est déjà créé",
            Self::PossibleDuplicate => "un cours porte déjà ce titre",
            Self::OutdatedDraft => "le document a changé : relis le brouillon",
            Self::NoMarkedCopy => "le document n'est rattaché à aucune évaluation",
            Self::UnverifiedTranscript => "le texte du document est à relire",
            Self::CancelledExam => "l'évaluation est annulée",
            Self::NoQuestion => "aucune question n'est renseignée",
            Self::TooManyQuestions => "la copie a trop de questions ou de texte",
            Self::QuestionNotion => "une notion n'est pas au programme de l'évaluation",
            Self::SuggestionDecided => "tu as déjà répondu à cette proposition",
            Self::NothingToAdapt => "aucune révision n'est à avancer",
            Self::MockSettings => {
                "le nombre de questions va de 1 à 30, et la durée de 1 à 300 minutes"
            }
            Self::TooManyExamples => {
                "cette matière a déjà dix exemples pour cet enseignant et cette année"
            }
            Self::FilledMockCopy => "ce document vient d'un sujet blanc de Memora",
            Self::DocumentInUse => "ce document sert déjà d'exemple ou de copie d'une évaluation",
            Self::NoFilledCopy => "le document n'est rattaché à aucun sujet blanc",
            Self::MockComposed => "ce sujet blanc est déjà prêt",
            Self::UnvalidatedCopy => "relis d'abord toutes les questions de cette copie",
            Self::MissingExample => "un exemple a été supprimé : prépare un nouveau sujet",
            Self::Unprintable => "le sujet contient un caractère qui ne s'imprime pas",
            Self::NoExcerpt => "aucun passage n'est choisi",
            Self::TooManyExcerpts => "les passages choisis sont trop longs ou trop nombreux",
            Self::NoFormat => "aucun format n'est choisi",
            Self::NoSuggestion => "aucune suggestion n'est choisie",
            Self::SuggestionNotion => "la notion n'est pas dans ce cours",
            Self::SuggestionAccepted => "ce support est déjà créé",
            Self::DuplicateSupport => "un support semblable existe déjà",
        })
    }
}

impl std::error::Error for Invalid {}
