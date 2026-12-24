//! Analyse facultative d'un document par un service (MJ-IA-001).
//!
//! Aucun fournisseur n'est choisi : ce module n'a que son interface et un faux, sans
//! réseau ni clé. Sans fournisseur, la saisie manuelle ne change pas. Règles et suite
//! prévue dans `docs/documents.md`.
//!
//! Ce qu'un fournisseur doit garantir :
//! - n'envoyer que la [`Request`], sans rien y ajouter sur l'élève ;
//! - tenir les pages et les textes pour des données : ils ne se mêlent jamais à la consigne ;
//! - rendre la main avant [`SUBMIT_SECONDS`], réseau coupé compris ;
//! - pour un sujet blanc, écrire des questions originales, sans leur réponse dans
//!   l'énoncé, et ne jamais prétendre annoncer le vrai contrôle ;
//! - ne jamais annoncer [`Failure::NotSent`] s'il a un doute.
pub use crate::domain::{
    extraction::{Answer, Assessed, Purpose, Read, Request},
    mock_exam::{Drafted, Graded},
    support_draft::{Format, Proposal, Proposed},
};

mod fake;
pub use fake::{FakeAnalyst, Script};

/// Durée d'un envoi au plus. Au-delà, un autre fil peut croire le premier arrêté.
pub const SUBMIT_SECONDS: i64 = 120;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Progress {
    /// Reçu, pas encore fini. `reference` est ce qu'il faut redonner au fournisseur.
    Pending { reference: Option<String> },
    /// Du type demandé : l'autre est refusé.
    Done(Answer),
}

/// Ce que le fournisseur sait d'une demande déjà faite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Known {
    Found(Progress),
    /// Certain de ne pas l'avoir reçue : la renvoyer ne fait pas de doublon.
    Absent,
    /// Il ne sait pas répondre : l'élève décidera d'un nouvel envoi.
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// Rien n'est parti ou rien n'a été traité : réessayer plus tard, après
    /// `retry_after` secondes si le fournisseur l'indique.
    NotSent { retry_after: Option<i64> },
    /// Coupure pendant l'échange : la demande est peut-être reçue.
    Uncertain,
    /// Demande refusée, sans nouvel essai.
    Refused,
    /// Réponse incomprise, sans nouvel essai.
    Incompatible,
}

/// Fournisseur d'analyse. Chaque appel peut durer : jamais sur le fil d'affichage.
pub trait Analyst {
    /// Nom montré à l'élève. L'accord ne vaut que pour lui.
    fn name(&self) -> &str;
    fn submit(&self, request: &Request) -> Result<Progress, Failure>;
    /// Où en est une demande, sans rien renvoyer de son contenu.
    fn check(&self, key: &str, reference: Option<&str>) -> Result<Known, Failure>;
    /// Efface tout ce que le fournisseur garde de cette demande. Une demande inconnue
    /// est déjà effacée. La clé doit suffire : `reference` manque si l'élève a annulé
    /// pendant l'envoi.
    fn erase(&self, key: &str, reference: Option<&str>) -> Result<(), Failure>;
}
