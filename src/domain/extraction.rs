//! Analyse d'un document : ce que l'élève voit et accepte, puis où en est la tâche.
use super::{
    document::{
        Certainty, DocumentId, MAX_PASSAGES, MAX_TEXT_BYTES, PageId, Passage, Untrusted,
        within_bounds,
    },
    marked_copy::Fault,
    mock_exam::{Asked, Brief, Drafted, Graded, MockExamId},
    new_course::RequestKey,
    picture::Picture,
    support_draft::{Format, Proposed, SupportDraftId},
};
use sha2::{Digest, Sha256};

/// Version du texte d'information montré avec l'aperçu. L'augmenter quand il change.
pub const NOTICE: i64 = 4;
/// Au-delà, une demande sans réponse est abandonnée.
pub const LIFETIME_SECONDS: i64 = 24 * 3600;
/// Un effacement demandé en vain est abandonné : le fournisseur ne garde rien plus
/// longtemps (docs/confidentialite.md, I12).
pub const ERASURE_SECONDS: i64 = 30 * 24 * 3600;
/// Envoi commencé depuis moins longtemps : un autre fil s'en occupe sans doute.
pub(crate) const LEASE_SECONDS: i64 = 5 * 60;
const FIRST_WAIT: i64 = 15;
pub(crate) const LONGEST_WAIT: i64 = 3600;
/// Référence du fournisseur, gardée telle quelle.
pub(crate) const MAX_REFERENCE_BYTES: usize = 1024;

/// Ce dont une demande traite, et ce qu'elle remplira.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum About {
    Document(DocumentId),
    /// Sujet blanc à composer (#31).
    Mock(MockExamId),
    /// Brouillon de supports (#32) : ses passages choisis.
    Supports(SupportDraftId),
}

impl From<&DocumentId> for About {
    fn from(id: &DocumentId) -> Self {
        Self::Document(id.clone())
    }
}

impl From<&SupportDraftId> for About {
    fn from(id: &SupportDraftId) -> Self {
        Self::Supports(id.clone())
    }
}

impl From<&MockExamId> for About {
    fn from(id: &MockExamId) -> Self {
        Self::Mock(id.clone())
    }
}

impl From<&About> for About {
    fn from(about: &About) -> Self {
        about.clone()
    }
}

/// Ce qui est demandé.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    /// Lire le texte des pages, sans le résumer ni le noter.
    Transcribe,
    /// Associer réponses, annotations, points et notions d'une copie corrigée (#30), à
    /// partir du texte relu par l'élève.
    Assess,
    /// Composer un sujet blanc original (#31), à partir des exemples choisis.
    Compose,
    /// Corriger un sujet blanc rempli (#31), à partir du texte relu par l'élève.
    Grade,
    /// Proposer des cartes et des fiches tirées des passages choisis (#32).
    Propose,
}

impl Purpose {
    pub(crate) const ALL: [Self; 5] = [
        Self::Transcribe,
        Self::Assess,
        Self::Compose,
        Self::Grade,
        Self::Propose,
    ];

    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Transcribe => "transcribe",
            Self::Assess => "assess",
            Self::Compose => "compose",
            Self::Grade => "grade",
            Self::Propose => "propose",
        }
    }
}

/// Tout ce qui sort de l'appareil.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    /// Aléatoire et propre à cet envoi : la même clé ne doit être traitée qu'une fois.
    pub key: String,
    pub purpose: Purpose,
    /// Images masquées et recadrées, sans métadonnées, dans l'ordre du document. Pour
    /// [`Purpose::Transcribe`] seulement.
    pub pages: Vec<Picture>,
    /// Textes relus par l'élève, dans l'ordre : sa copie, les exemples choisis pour
    /// [`Purpose::Compose`], ou les passages choisis pour [`Purpose::Propose`]. Vide pour
    /// [`Purpose::Transcribe`].
    pub texts: Vec<Untrusted>,
    /// Titres des notions de l'évaluation, des chapitres du sujet blanc, ou de celles
    /// choisies avec les passages.
    pub notions: Vec<String>,
    /// Pour [`Purpose::Compose`] seulement.
    pub brief: Option<Brief>,
    /// Pour [`Purpose::Grade`] seulement : le sujet blanc et ses réponses attendues.
    pub paper: Vec<Asked>,
    /// Pour [`Purpose::Propose`] seulement : ce qui peut être proposé.
    pub formats: Vec<Format>,
}

/// Contenu d'une demande, montré puis envoyé tel quel.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Material {
    pub pages: Vec<Picture>,
    pub texts: Vec<Untrusted>,
    pub notions: Vec<String>,
    pub brief: Option<Brief>,
    pub paper: Vec<Asked>,
    pub formats: Vec<Format>,
}

/// Passage lu. Jamais cru sur parole : l'appelant le contrôle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Read {
    /// Rang de la page dans la demande, depuis 0.
    pub page: usize,
    pub certainty: Certainty,
    pub text: Untrusted,
}

/// Question lue dans une copie. Jamais crue sur parole : l'appelant la contrôle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assessed {
    pub label: Untrusted,
    pub answer: Untrusted,
    pub comment: Untrusted,
    pub explanation: Untrusted,
    /// Points et barème lus sur la copie, au centième. Absents s'ils n'y sont pas.
    pub points: Option<u32>,
    pub out_of: Option<u32>,
    /// Rangs dans les notions de la demande, depuis 0.
    pub notions: Vec<usize>,
    pub fault: Option<Fault>,
    pub certainty: Certainty,
}

/// Réponse à une demande, selon son type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Text(Vec<Read>),
    Questions(Vec<Assessed>),
    Subject(Vec<Drafted>),
    Grades(Vec<Graded>),
    Supports(Vec<Proposed>),
}

impl From<Vec<Drafted>> for Answer {
    fn from(questions: Vec<Drafted>) -> Self {
        Self::Subject(questions)
    }
}

impl From<Vec<Graded>> for Answer {
    fn from(grades: Vec<Graded>) -> Self {
        Self::Grades(grades)
    }
}

impl From<Vec<Read>> for Answer {
    fn from(reads: Vec<Read>) -> Self {
        Self::Text(reads)
    }
}

impl From<Vec<Assessed>> for Answer {
    fn from(questions: Vec<Assessed>) -> Self {
        Self::Questions(questions)
    }
}

impl From<Vec<Proposed>> for Answer {
    fn from(supports: Vec<Proposed>) -> Self {
        Self::Supports(supports)
    }
}

/// Âge déclaré à l'activation, jamais déduit du niveau scolaire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgeBand {
    Under15,
    From15,
}

/// Exactement ce qui partirait, et à qui. À montrer en entier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    key: RequestKey,
    grant: String,
    about: About,
    analyst: String,
    purpose: Purpose,
    material: Material,
}

/// Accord de l'élève pour un seul envoi. Il ne s'obtient que d'un aperçu, et ne vaut
/// que pour les images, la demande et le fournisseur montrés.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Consent {
    pub(crate) key: RequestKey,
    /// Activation sous laquelle l'aperçu a été montré.
    pub(crate) grant: String,
    pub(crate) about: About,
    pub(crate) analyst: String,
    pub(crate) purpose: Purpose,
    pub(crate) digest: String,
}

impl Preview {
    pub(crate) fn new(
        key: RequestKey,
        grant: String,
        about: About,
        analyst: String,
        purpose: Purpose,
        material: Material,
    ) -> Self {
        Self {
            key,
            grant,
            about,
            analyst,
            purpose,
            material,
        }
    }

    pub fn analyst(&self) -> &str {
        &self.analyst
    }

    pub fn purpose(&self) -> Purpose {
        self.purpose
    }

    /// Les images mêmes qui partiraient, à l'octet près.
    pub fn pages(&self) -> &[Picture] {
        &self.material.pages
    }

    /// Le texte qui partirait, à la lettre.
    pub fn texts(&self) -> &[Untrusted] {
        &self.material.texts
    }

    /// Les titres de notions qui partiraient.
    pub fn notions(&self) -> &[String] {
        &self.material.notions
    }

    /// La consigne d'un sujet blanc.
    pub fn brief(&self) -> Option<&Brief> {
        self.material.brief.as_ref()
    }

    /// Le sujet blanc et son corrigé, joints à une copie à corriger.
    pub fn paper(&self) -> &[Asked] {
        &self.material.paper
    }

    /// Les formats qui seraient demandés.
    pub fn formats(&self) -> &[Format] {
        &self.material.formats
    }

    /// À n'appeler que sur un geste explicite de l'élève, l'aperçu sous les yeux.
    pub fn accept(self) -> Consent {
        Consent {
            digest: digest(&self.analyst, self.purpose, &self.material),
            key: self.key,
            grant: self.grant,
            about: self.about,
            analyst: self.analyst,
            purpose: self.purpose,
        }
    }
}

/// Empreinte de ce qui a été montré. Chaque élément est précédé de sa longueur : deux
/// contenus différents ne se confondent pas.
pub(crate) fn digest(analyst: &str, purpose: Purpose, material: &Material) -> String {
    let mut hash = Sha256::new();
    let mut add = |bytes: &[u8]| {
        hash.update((bytes.len() as u64).to_be_bytes());
        hash.update(bytes);
    };
    add(&NOTICE.to_be_bytes());
    add(analyst.as_bytes());
    add(purpose.code().as_bytes());
    for page in &material.pages {
        add(page.bytes());
    }
    // Un document a toujours une page : rien de tel ne suit une demande d'images.
    if purpose != Purpose::Transcribe {
        add(&(material.texts.len() as u64).to_be_bytes());
        for text in &material.texts {
            add(text.as_untrusted().as_bytes());
        }
        for notion in &material.notions {
            add(notion.as_bytes());
        }
        // Cette écriture échappe les textes : elle distingue toutes les consignes.
        add(format!("{:?}", material.brief).as_bytes());
        for asked in &material.paper {
            add(&asked.points.hundredths().to_be_bytes());
            add(&(asked.choices.len() as u64).to_be_bytes());
            for text in [&asked.statement, &asked.answer]
                .into_iter()
                .chain(&asked.choices)
            {
                add(text.as_untrusted().as_bytes());
            }
        }
    }
    if purpose == Purpose::Propose {
        add(&(material.formats.len() as u64).to_be_bytes());
        for format in &material.formats {
            add(format.code().as_bytes());
        }
    }
    hash.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Pourquoi une tâche s'est arrêtée. La saisie manuelle reste dans tous les cas, et un
/// nouvel envoi demande un nouvel aperçu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    /// Aucune réponse à temps.
    Expired,
    /// Demande peut-être reçue, sans moyen de le savoir : elle n'est pas renvoyée seule.
    Interrupted,
    Refused,
    /// Réponse incomprise ou démesurée : rien n'en est gardé.
    Incompatible,
    /// Ce qui partirait, ou ce dont la réponse est tirée, n'est plus ce que l'élève a
    /// accepté.
    Changed,
    /// Une page ou ses zones ne se relisent plus sur l'appareil.
    Unreadable,
    /// Sujet blanc avec un caractère que le PDF ne sait pas imprimer.
    Unprintable,
}

impl Cause {
    pub(crate) const ALL: [Self; 7] = [
        Self::Expired,
        Self::Interrupted,
        Self::Refused,
        Self::Incompatible,
        Self::Changed,
        Self::Unreadable,
        Self::Unprintable,
    ];

    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Expired => "expired",
            Self::Interrupted => "interrupted",
            Self::Refused => "refused",
            Self::Incompatible => "incompatible",
            Self::Changed => "changed",
            Self::Unreadable => "unreadable",
            Self::Unprintable => "unprintable",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Acceptée, pas encore partie.
    Queued,
    /// Envoi commencé. Après un arrêt, le fournisseur est interrogé avant tout renvoi.
    Sending,
    /// Reçue par le fournisseur, réponse attendue.
    Waiting,
    /// Réponse enregistrée, à vérifier par l'élève.
    Done,
    Failed(Cause),
    /// Par l'élève, par un changement du document ou par la coupure de l'analyse.
    Cancelled,
}

impl State {
    pub fn is_running(self) -> bool {
        matches!(self, Self::Queued | Self::Sending | Self::Waiting)
    }

    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Sending => "sending",
            Self::Waiting => "waiting",
            Self::Done => "done",
            Self::Failed(_) => "failed",
            Self::Cancelled => "cancelled",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    pub key: RequestKey,
    pub about: About,
    pub purpose: Purpose,
    pub analyst: String,
    pub consented_utc: i64,
    pub state: State,
    /// Prochain essai, tant que la tâche court.
    pub next_utc: i64,
    pub(crate) digest: String,
    pub(crate) reference: Option<String>,
    /// Augmente à chaque envoi : une réponse à un envoi dépassé est ignorée.
    pub(crate) attempts: i64,
}

impl Task {
    pub(crate) fn expired(&self, now_utc: i64) -> bool {
        now_utc >= self.consented_utc + LIFETIME_SECONDS
    }

    pub(crate) fn request(&self, material: Material) -> Request {
        Request {
            key: self.key.as_str().to_owned(),
            purpose: self.purpose,
            pages: material.pages,
            texts: material.texts,
            notions: material.notions,
            brief: material.brief,
            paper: material.paper,
            formats: material.formats,
        }
    }
}

/// Attente avant de réessayer, en secondes : elle double depuis l'accord, jusqu'à une
/// heure.
pub(crate) fn wait(elapsed: i64, retry_after: Option<i64>) -> i64 {
    retry_after
        .unwrap_or(elapsed)
        .clamp(FIRST_WAIT, LONGEST_WAIT)
}

/// Contrôle une réponse, qui peut contenir n'importe quoi. `None` si elle cite une page
/// inconnue ou dépasse les bornes. Une page sans texte lisible devient un passage
/// illisible : elle n'est jamais passée sous silence.
pub(crate) fn passages(pages: &[PageId], reads: Vec<Read>) -> Option<Vec<Passage>> {
    let bytes: usize = (reads.iter())
        .map(|read| read.text.as_untrusted().len())
        .sum();
    if reads.len() > MAX_PASSAGES || bytes > MAX_TEXT_BYTES {
        return None;
    }
    let mut passages = Vec::new();
    for read in reads {
        let blank = read.text.is_blank();
        passages.push(Passage {
            page: pages.get(read.page)?.clone(),
            certainty: if blank {
                Certainty::Illegible
            } else {
                read.certainty
            },
            text: read.text,
        });
    }
    for page in pages {
        if !passages.iter().any(|passage| passage.page == *page) {
            passages.push(Passage {
                page: page.clone(),
                certainty: Certainty::Illegible,
                text: Untrusted::new(""),
            });
        }
    }
    within_bounds(&passages).then_some(passages)
}
