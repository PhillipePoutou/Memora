//! Suppression d'un profil de cet appareil (#130) : aperçu, accord et restes à effacer.
use super::{account::Link, profile::ProfileSummary};

/// Ce que l'aperçu compte.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Content {
    Subjects,
    Courses,
    Cycles,
    /// Séances terminées.
    Results,
    Exams,
    /// Créneaux de l'emploi du temps.
    Slots,
    /// Cartes et fiches.
    Supports,
    Documents,
    /// Questions, points et rattachement des copies corrigées. Leurs photos sont des documents.
    Copies,
    /// Exemples et indications sur les contrôles d'un professeur.
    Formats,
    MockExams,
    /// Brouillons de cours et de supports.
    Drafts,
}

/// Ce qu'une sauvegarde faite juste avant garderait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Saved {
    /// Pour les fiches, leurs images suivent le choix `Pictures`, et celles des anciennes
    /// rédactions ne sont jamais gardées.
    Always,
    /// Seulement avec `Pictures::WithDocuments`.
    WithDocuments,
    /// Perdu même avec une sauvegarde.
    Never,
}

impl Content {
    pub const ALL: [Self; 12] = [
        Self::Subjects,
        Self::Courses,
        Self::Cycles,
        Self::Results,
        Self::Exams,
        Self::Slots,
        Self::Supports,
        Self::Documents,
        Self::Copies,
        Self::Formats,
        Self::MockExams,
        Self::Drafts,
    ];

    pub fn saved(self) -> Saved {
        match self {
            Self::Documents => Saved::WithDocuments,
            Self::Copies | Self::Formats | Self::MockExams | Self::Drafts => Saved::Never,
            _ => Saved::Always,
        }
    }
}

/// À montrer avant de supprimer. L'obtenir n'écrit rien. Le programme, les réglages et tout
/// le reste du profil partent aussi, sans être comptés.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    pub profile: ProfileSummary,
    /// Dans l'ordre de `Content::ALL`, zéros compris.
    pub contents: Vec<(Content, u64)>,
    /// Copie en ligne éventuelle. Elle reste : l'effacer est une demande à part, sur le
    /// compte (`Client::erase` de `memora-sync`). `None` : rattachement illisible, qui
    /// n'empêche pas de supprimer.
    pub link: Option<Link>,
    /// Objets changés ici que le service n'a pas reçus : ils seront perdus. Zéro ne veut pas
    /// dire que tout est en ligne : sans accord de synchronisation, rien n'est compté, et
    /// documents, copies ou emploi du temps ne partent jamais.
    pub unsent: u64,
    /// Un retrait d'accord, avec ou sans effacement en ligne, n'est pas encore arrivé au
    /// service. Supprimer maintenant l'abandonne : proposer d'abord un échange.
    pub withdrawal_unsent: bool,
    /// Demandes encore à faire effacer chez un fournisseur d'analyse. Elles le resteront.
    pub owed_erasures: u64,
    pub(crate) version: i64,
}

/// Accord explicite, propre à l'aperçu montré.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Confirmation(Preview);

impl Preview {
    /// Au geste de l'élève, jamais avant.
    pub fn confirm(self) -> Confirmation {
        Confirmation(self)
    }

    /// Même profil et mêmes quantités. Ce qui avance seul en arrière-plan ne compte pas.
    pub(crate) fn shows(&self, now: &Self) -> bool {
        self.profile == now.profile
            && self.version == now.version
            && self.contents == now.contents
            && self.link == now.link
    }
}

impl Confirmation {
    pub(crate) fn preview(&self) -> &Preview {
        &self.0
    }
}

/// Ce qui reste d'un profil déjà supprimé de la base.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Trace {
    /// Fichiers écrits par le client hors de la base.
    Files,
    /// Secrets dans le stockage sécurisé du système.
    Secrets,
    /// Restes dans le fichier de la base et ses journaux.
    Content,
}

impl Trace {
    pub const ALL: [Self; 3] = [Self::Files, Self::Secrets, Self::Content];
}
