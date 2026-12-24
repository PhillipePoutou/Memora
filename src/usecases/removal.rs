//! Supprimer un profil de cet appareil (#130) : aperçu, accord, suppression, puis restes
//! hors de la base.
//!
//! La base change en une transaction : une coupure laisse le profil entier, ou plus rien de
//! lui. Fichiers, secrets et réécriture du fichier de la base suivent, notés dans la même
//! transaction : [`finish`] les reprend.
//!
//! Rien n'est effacé en ligne, et rien n'y est demandé. Le rattachement disparaît avec le
//! profil : seul `sync::receive_profile`, sur un geste de l'élève, peut le rouvrir.
use super::{Error, accounts::Outcome, extractions::Erasure};
use crate::{
    analysis::Analyst,
    domain::{
        extraction::LONGEST_WAIT,
        profile::ProfileId,
        removal::{Confirmation, Preview, Trace},
    },
};

pub trait Removals {
    type Error;

    /// `None` si le profil n'existe pas.
    fn preview_removal(&self, owner: &ProfileId) -> Result<Option<Preview>, Self::Error>;
    /// Efface le profil, et note ses restes et les effacements dus, en une transaction.
    /// `Stale` si l'aperçu n'est plus juste.
    fn remove_profile(
        &self,
        confirmation: &Confirmation,
        now_utc: i64,
    ) -> Result<Outcome<()>, Self::Error>;

    /// Profils supprimés dont il reste quelque chose.
    fn pending_traces(&self) -> Result<Vec<(ProfileId, Vec<Trace>)>, Self::Error>;
    fn settle_trace(&self, removed: &ProfileId, trace: Trace) -> Result<(), Self::Error>;
    /// Réécrit le fichier de la base et vide son journal. Faux si c'est à refaire plus
    /// tard : base occupée ou disque plein.
    fn compact(&self) -> Result<bool, Self::Error>;

    /// Effacements dus à ce fournisseur pour des profils supprimés. Les trop anciens, de
    /// tous, sont abandonnés.
    fn due_orphans(&self, analyst: Option<&str>, now_utc: i64)
    -> Result<Vec<Erasure>, Self::Error>;
    /// `retry_utc` absent : c'est effacé.
    fn settle_orphan(
        &self,
        analyst: &str,
        key: &str,
        retry_utc: Option<i64>,
    ) -> Result<(), Self::Error>;
    fn next_orphan(&self, analyst: Option<&str>, now_utc: i64) -> Result<Option<i64>, Self::Error>;
}

/// Effacement impossible pour l'instant. Aucun détail, qui pourrait nommer l'élève.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StillThere;

/// Ce que le client garde d'un profil hors de la base. Chaque appel réussit aussi quand il
/// n'y a rien, et peut être répété.
pub trait Traces {
    /// Impressions et fichiers temporaires. Une archive exportée appartient à l'élève :
    /// elle reste.
    fn erase_files(&self, removed: &ProfileId) -> Result<(), StillThere>;
    /// Jeton de Pronote, et tout autre secret de ce profil. La session du compte n'en est
    /// pas un : elle sert à d'autres profils.
    fn erase_secrets(&self, removed: &ProfileId) -> Result<(), StillThere>;
}

/// Ce qui partira et ce qui restera. N'écrit rien : fermer l'aperçu suffit à renoncer.
/// Proposer alors une sauvegarde (`backup::export`).
pub fn preview<S: Removals>(store: &S, owner: &ProfileId) -> Result<Preview, Error<S::Error>> {
    let found = store.preview_removal(owner).map_err(Error::Storage)?;
    found.ok_or(Error::NotFound)
}

/// Supprime le profil de l'appareil, sans retour possible. `Conflict`, sans rien écrire, si
/// l'aperçu a vieilli : le montrer de nouveau. Aucun autre profil ne devient actif. Fermer
/// avant ce que le client fait pour ce profil, dont sa session Pronote, et appeler
/// [`finish`] juste après.
pub fn remove<S: Removals>(
    store: &S,
    confirmation: &Confirmation,
    now_utc: i64,
) -> Result<(), Error<S::Error>> {
    match store
        .remove_profile(confirmation, now_utc)
        .map_err(Error::Storage)?
    {
        Outcome::Done(()) => Ok(()),
        Outcome::Missing => Err(Error::NotFound),
        Outcome::Stale => Err(Error::Conflict),
    }
}

/// Efface ce qui reste des profils supprimés, et rend ce qui n'a pas pu l'être. À appeler
/// après [`remove`] et à chaque lancement : sans rien en attente, c'est immédiat. Sinon, le
/// fichier de la base est réécrit en entier, hors du fil d'affichage.
pub fn finish<S: Removals>(store: &S, traces: &dyn Traces) -> Result<Vec<Trace>, Error<S::Error>> {
    let pending = store.pending_traces().map_err(Error::Storage)?;
    let mut rewritten = Vec::new();
    for (removed, left) in &pending {
        for trace in left {
            let erased = match trace {
                Trace::Files => traces.erase_files(removed),
                Trace::Secrets => traces.erase_secrets(removed),
                Trace::Content => {
                    rewritten.push(removed);
                    continue;
                }
            };
            if erased.is_ok() {
                store
                    .settle_trace(removed, *trace)
                    .map_err(Error::Storage)?;
            }
        }
    }
    if !rewritten.is_empty() && store.compact().map_err(Error::Storage)? {
        for removed in rewritten {
            (store.settle_trace(removed, Trace::Content)).map_err(Error::Storage)?;
        }
    }
    let pending = store.pending_traces().map_err(Error::Storage)?;
    let left = |trace: &Trace| pending.iter().any(|(_, left)| left.contains(trace));
    Ok(Trace::ALL.into_iter().filter(left).collect())
}

/// Demande au fournisseur d'effacer ce qu'il garde des profils supprimés. Un échec sera
/// retenté. À appeler comme `extractions::advance`, mais une fois pour tout l'appareil.
pub fn erase_owed<S: Removals>(
    store: &S,
    analyst: Option<&dyn Analyst>,
    clock: &dyn Fn() -> i64,
) -> Result<(), Error<S::Error>> {
    let due = store.due_orphans(analyst.map(Analyst::name), clock());
    let due = due.map_err(Error::Storage)?;
    let Some(analyst) = analyst else {
        return Ok(());
    };
    for Erasure { key, reference } in due {
        let retry = match analyst.erase(&key, reference.as_deref()) {
            Ok(()) => None,
            Err(_) => Some(clock() + LONGEST_WAIT),
        };
        (store.settle_orphan(analyst.name(), &key, retry)).map_err(Error::Storage)?;
    }
    Ok(())
}

/// Quand rappeler [`erase_owed`]. `None` s'il ne reste rien.
pub fn next_owed<S: Removals>(
    store: &S,
    analyst: Option<&dyn Analyst>,
    now_utc: i64,
) -> Result<Option<i64>, Error<S::Error>> {
    (store.next_orphan(analyst.map(Analyst::name), now_utc)).map_err(Error::Storage)
}
