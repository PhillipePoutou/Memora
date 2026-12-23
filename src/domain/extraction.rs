//! Analyse d'un document : ce que l'élève voit et accepte, puis où en est la tâche.
use super::{
    document::{
        Certainty, DocumentId, MAX_PASSAGES, MAX_TEXT_BYTES, PageId, Passage, Untrusted,
        within_bounds,
    },
    marked_copy::Fault,
    new_course::RequestKey,
    picture::Picture,
};
use sha2::{Digest, Sha256};

/// Version du texte d'information montré avec l'aperçu. L'augmenter quand il change.
pub const NOTICE: i64 = 2;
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

/// Ce qui est demandé. #31 et #32 ajouteront leurs demandes ici.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    /// Lire le texte des pages, sans le résumer ni le noter.
    Transcribe,
    /// Associer réponses, annotations, points et notions d'une copie corrigée (#30), à
    /// partir du texte relu par l'élève.
    Assess,
}

impl Purpose {
    pub(crate) const ALL: [Self; 2] = [Self::Transcribe, Self::Assess];

    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Transcribe => "transcribe",
            Self::Assess => "assess",
        }
    }
}

/// Tout ce qui sort de l'appareil.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    /// Aléatoire et propre à cet envoi : la même clé ne doit être traitée qu'une fois.
    pub key: String,
    pub purpose: Purpose,
    /// Images masquées et recadrées, sans métadonnées, dans l'ordre du document. Vide
    /// pour [`Purpose::Assess`].
    pub pages: Vec<Picture>,
    /// Pour [`Purpose::Assess`] seulement : le texte relu par l'élève, dans l'ordre.
    pub texts: Vec<Untrusted>,
    /// Pour [`Purpose::Assess`] seulement : titres des notions de l'évaluation.
    pub notions: Vec<String>,
}

/// Contenu d'une demande, montré puis envoyé tel quel.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Material {
    pub pages: Vec<Picture>,
    pub texts: Vec<Untrusted>,
    pub notions: Vec<String>,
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
    document: DocumentId,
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
    pub(crate) document: DocumentId,
    pub(crate) analyst: String,
    pub(crate) purpose: Purpose,
    pub(crate) digest: String,
}

impl Preview {
    pub(crate) fn new(
        key: RequestKey,
        grant: String,
        document: DocumentId,
        analyst: String,
        purpose: Purpose,
        material: Material,
    ) -> Self {
        Self {
            key,
            grant,
            document,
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

    /// À n'appeler que sur un geste explicite de l'élève, l'aperçu sous les yeux.
    pub fn accept(self) -> Consent {
        Consent {
            digest: digest(&self.analyst, self.purpose, &self.material),
            key: self.key,
            grant: self.grant,
            document: self.document,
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
    if purpose == Purpose::Assess {
        add(&(material.texts.len() as u64).to_be_bytes());
        for text in &material.texts {
            add(text.as_untrusted().as_bytes());
        }
        for notion in &material.notions {
            add(notion.as_bytes());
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
    /// Ce qui partirait n'est plus ce que l'élève a accepté.
    Changed,
    /// Une page ou ses zones ne se relisent plus sur l'appareil.
    Unreadable,
}

impl Cause {
    pub(crate) const ALL: [Self; 6] = [
        Self::Expired,
        Self::Interrupted,
        Self::Refused,
        Self::Incompatible,
        Self::Changed,
        Self::Unreadable,
    ];

    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Expired => "expired",
            Self::Interrupted => "interrupted",
            Self::Refused => "refused",
            Self::Incompatible => "incompatible",
            Self::Changed => "changed",
            Self::Unreadable => "unreadable",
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
    pub document: DocumentId,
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
