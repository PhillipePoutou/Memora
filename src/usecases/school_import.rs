//! Import scolaire : accord, connexion, aperçu, écriture et déconnexion.
//!
//! La lecture de la source ([`fetch`]) ne touche pas à la base, et l'écriture ne
//! touche pas au réseau. Voir `docs/pronote.md`.
use crate::domain::{
    profile::ProfileId,
    school_import::{Batch, Choices, Report, School, SchoolId, Trial},
};
use std::time::Duration;

pub use crate::domain::school_import::fetch;

/// Plus longue attente gardée, même écrite par une horloge en avance.
const LONGEST_WAIT: i64 = 86_400;

/// Que faire des cours et des notes importés à la déconnexion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Imported {
    Keep,
    /// Retire les évaluations et créneaux créés par l'import, avec ce que l'élève y a
    /// ajouté. Ses propres saisies et les matières restent.
    Erase,
}

/// Réponse du stockage à un import.
#[derive(Debug, PartialEq, Eq)]
pub enum Attempt {
    /// L'établissement n'existe pas dans ce profil.
    Missing,
    NotConnected,
    /// Enregistré seulement sans question, et si l'écriture était demandée.
    Tried(Trial),
}

/// Stockage de l'import. Chaque écriture est atomique et porte le profil.
pub trait Schools {
    type Error;

    /// Enregistre l'accord sur un établissement connu, ou sur un nouveau, qui prend la
    /// place d'un établissement jamais importé. `None` si
    /// le profil ou l'établissement n'existe pas.
    fn save_consent(
        &self,
        owner: &ProfileId,
        known: Option<&SchoolId>,
        now_utc: i64,
    ) -> Result<Option<School>, Self::Error>;
    /// Du plus ancien au plus récent, `None` si le profil n'existe pas.
    fn list_schools(&self, owner: &ProfileId) -> Result<Option<Vec<School>>, Self::Error>;
    /// Coupe tout autre établissement du profil. `false` sans accord ou s'il est
    /// introuvable.
    fn mark_connected(&self, owner: &ProfileId, id: &SchoolId) -> Result<bool, Self::Error>;
    /// Coupe et oublie l'accord. `false` s'il est introuvable.
    fn mark_disconnected(
        &self,
        owner: &ProfileId,
        id: &SchoolId,
        data: Imported,
    ) -> Result<bool, Self::Error>;
    fn save_retry(
        &self,
        owner: &ProfileId,
        id: &SchoolId,
        until_utc: i64,
    ) -> Result<bool, Self::Error>;
    /// Dernier instant avant lequel ne rien tenter, tous profils confondus : la
    /// source bloque l'appareil, pas un élève.
    /// Une échéance au-delà de `limit_utc` y est d'abord ramenée, pour de bon.
    fn latest_retry(&self, limit_utc: i64) -> Result<Option<i64>, Self::Error>;
    /// Essaie tout l'import dans une transaction, gardée si `write` et sans question.
    fn try_import(
        &self,
        owner: &ProfileId,
        id: &SchoolId,
        batch: &Batch,
        choices: &Choices,
        now_utc: i64,
        write: bool,
    ) -> Result<Attempt, Self::Error>;
}

#[derive(Debug, PartialEq, Eq)]
pub enum Failure<E> {
    /// Profil ou établissement introuvable.
    NotFound,
    /// Aucun accord déclaré, ou déconnexion : rien n'est lu ni écrit.
    NotConnected,
    /// Trop d'essais : ne rien tenter avant ce délai.
    Wait(Duration),
    Storage(E),
}

/// Suite d'une demande d'import.
#[derive(Debug, PartialEq, Eq)]
pub enum Import {
    Done(Report),
    /// Rien n'est écrit : l'élève doit d'abord répondre.
    ToDecide(Trial),
}

/// Déclare l'accord d'un parent, avant toute connexion. `known` reprend un
/// établissement déjà relié, pour ne créer aucun doublon ; `None` en ajoute un.
pub fn declare_consent<S: Schools>(
    store: &S,
    owner: &ProfileId,
    known: Option<&SchoolId>,
    now_utc: i64,
) -> Result<School, Failure<S::Error>> {
    store
        .save_consent(owner, known, now_utc)
        .map_err(Failure::Storage)?
        .ok_or(Failure::NotFound)
}

pub fn schools<S: Schools>(store: &S, owner: &ProfileId) -> Result<Vec<School>, Failure<S::Error>> {
    store
        .list_schools(owner)
        .map_err(Failure::Storage)?
        .ok_or(Failure::NotFound)
}

fn school<S: Schools>(
    store: &S,
    owner: &ProfileId,
    id: &SchoolId,
) -> Result<School, Failure<S::Error>> {
    let mut known = schools(store, owner)?.into_iter();
    known.find(|s| s.id == *id).ok_or(Failure::NotFound)
}

/// À appeler une fois la source ouverte.
pub fn connected<S: Schools>(
    store: &S,
    owner: &ProfileId,
    id: &SchoolId,
) -> Result<(), Failure<S::Error>> {
    school(store, owner, id)?;
    match store.mark_connected(owner, id).map_err(Failure::Storage)? {
        true => Ok(()),
        false => Err(Failure::NotConnected),
    }
}

/// Coupe l'import, même s'il est déjà coupé. Les secrets s'effacent à part, par la
/// source. Un lot lu avant est refusé tant que l'établissement reste déconnecté.
pub fn disconnect<S: Schools>(
    store: &S,
    owner: &ProfileId,
    id: &SchoolId,
    data: Imported,
) -> Result<(), Failure<S::Error>> {
    match store
        .mark_disconnected(owner, id, data)
        .map_err(Failure::Storage)?
    {
        true => Ok(()),
        false => Err(Failure::NotFound),
    }
}

/// Garde l'attente demandée par la source, au-delà d'une fermeture.
pub fn postpone<S: Schools>(
    store: &S,
    owner: &ProfileId,
    id: &SchoolId,
    wait: Duration,
    now_utc: i64,
) -> Result<(), Failure<S::Error>> {
    // Corrige d'abord une échéance démesurée : la plus lointaine l'emporte ensuite.
    waiting(store, now_utc)?;
    // Arrondi vers le haut : ne jamais recommencer trop tôt.
    let wait = i64::try_from(wait.as_secs())
        .unwrap_or(LONGEST_WAIT)
        .saturating_add(1)
        .min(LONGEST_WAIT);
    match store
        .save_retry(owner, id, now_utc.saturating_add(wait))
        .map_err(Failure::Storage)?
    {
        true => Ok(()),
        false => Err(Failure::NotFound),
    }
}

/// Attente encore en cours, pour tout l'appareil.
pub fn waiting<S: Schools>(store: &S, now_utc: i64) -> Result<Option<Duration>, Failure<S::Error>> {
    let until = store
        .latest_retry(now_utc.saturating_add(LONGEST_WAIT))
        .map_err(Failure::Storage)?;
    Ok(until
        .map(|until| until.saturating_sub(now_utc))
        .and_then(|left| u64::try_from(left).ok())
        .filter(|left| *left > 0)
        .map(Duration::from_secs))
}

/// À vérifier avant chaque lecture de la source.
pub fn ready<S: Schools>(
    store: &S,
    owner: &ProfileId,
    id: &SchoolId,
    now_utc: i64,
) -> Result<(), Failure<S::Error>> {
    if !school(store, owner, id)?.connected {
        return Err(Failure::NotConnected);
    }
    match waiting(store, now_utc)? {
        Some(wait) => Err(Failure::Wait(wait)),
        None => Ok(()),
    }
}

fn tried<E>(attempt: Attempt) -> Result<Trial, Failure<E>> {
    match attempt {
        Attempt::Missing => Err(Failure::NotFound),
        Attempt::NotConnected => Err(Failure::NotConnected),
        Attempt::Tried(trial) => Ok(trial),
    }
}

/// Ce que l'import ferait, par la même écriture, ensuite abandonnée.
pub fn preview<S: Schools>(
    store: &S,
    owner: &ProfileId,
    id: &SchoolId,
    batch: &Batch,
    choices: &Choices,
    now_utc: i64,
) -> Result<Trial, Failure<S::Error>> {
    tried(
        store
            .try_import(owner, id, batch, choices, now_utc, false)
            .map_err(Failure::Storage)?,
    )
}

/// Enregistre tout le lot, ou rien. Le lot ne dit pas d'où il vient : ne le présenter
/// qu'au profil et à l'établissement dont la source l'a lu.
pub fn import<S: Schools>(
    store: &S,
    owner: &ProfileId,
    id: &SchoolId,
    batch: &Batch,
    choices: &Choices,
    now_utc: i64,
) -> Result<Import, Failure<S::Error>> {
    let trial = tried(
        store
            .try_import(owner, id, batch, choices, now_utc, true)
            .map_err(Failure::Storage)?,
    )?;
    Ok(if trial.questions.is_empty() {
        Import::Done(trial.report)
    } else {
        Import::ToDecide(trial)
    })
}
