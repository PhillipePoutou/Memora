//! Synchroniser un profil rattaché (#44) : accords, puis échange avec le service.
//!
//! Le cœur tient le journal, fusionne et décide. Le client réseau n'est qu'un `Remote`.
//! Sans accord donné sur cet appareil, aucune requête ne part. Hors ligne, session
//! expirée ou arrêt brutal, rien ne change pour les révisions : le journal attend.
use super::{
    Error,
    accounts::{Accounts, Outcome},
    profiles::Profiles,
};
use crate::domain::{
    account::{AccountId, Link, RemoteProfileId},
    profile::{Profile, ProfileId},
    sync::{
        Missing, Notice, Operation, Page, Position, Receipt, RemoteState, Situation, Usage, Verdict,
    },
    time_zone::TimeZone,
};

/// Essais d'affilée quand d'autres appareils écrivent en même temps.
const MOST_ROUNDS: usize = 10;

/// Pourquoi un échange s'est arrêté. Rien n'est perdu : le prochain reprend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoteError {
    /// Aucune réponse. L'envoi a pu aboutir : il sera répété à l'identique.
    Offline,
    /// Service occupé ou en panne, à réessayer plus tard.
    Busy,
    /// Limite d'usage atteinte : ne rien redemander avant ce nombre de secondes.
    Later(u32),
    /// Plus de place pour ce profil ou ce compte. Rien n'est perdu sur l'appareil :
    /// supprimer fait de la place, et tout repart ensuite.
    Full,
    /// Se reconnecter. Le profil local reste ouvert.
    SessionExpired,
    /// Le profil n'est plus sur ce compte.
    NotFound,
    /// L'accord a été retiré depuis un autre appareil.
    Inactive,
    /// Le texte de l'accord a changé : le montrer de nouveau.
    ConsentOutdated,
    /// La suite des révisions est rompue, tout est à relire.
    EpochChanged,
    /// Absence trop longue, tout est à relire.
    CursorExpired,
    /// Le service refuse cet envoi, ou sa réponse est illisible.
    Refused,
}

/// Le service, vu du cœur, pour une session ouverte.
pub trait Remote {
    /// Compte de la session.
    fn account(&self) -> &AccountId;
    fn state(&mut self, profile: &RemoteProfileId) -> Result<RemoteState, RemoteError>;
    fn notify(&mut self, profile: &RemoteProfileId, notice: &Notice) -> Result<(), RemoteError>;
    fn rename(&mut self, profile: &RemoteProfileId, name: &str) -> Result<(), RemoteError>;
    fn pull(&mut self, profile: &RemoteProfileId, from: &Position) -> Result<Page, RemoteError>;
    /// Une réponse par opération, dans l'ordre.
    fn push(
        &mut self,
        profile: &RemoteProfileId,
        epoch: &str,
        operations: &[Operation],
    ) -> Result<Vec<Receipt>, RemoteError>;
}

/// Ce que devient ce qui a été reçu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Settled {
    Done,
    /// Écrit par une version plus récente de Memora : rien n'est rangé.
    Newer,
}

/// Journal et réglages. Chaque écriture est atomique et porte le profil propriétaire.
pub trait Syncs {
    type Error;

    /// `None` si le profil n'existe pas.
    fn situation(&self, owner: &ProfileId) -> Result<Option<Situation>, Self::Error>;
    /// `Stale` si le profil n'est rattaché à aucun compte.
    fn start_usage(
        &self,
        owner: &ProfileId,
        usage: Usage,
        text: &str,
    ) -> Result<Outcome<()>, Self::Error>;
    fn stop_usage(
        &self,
        owner: &ProfileId,
        usage: Usage,
        erase: bool,
    ) -> Result<Outcome<()>, Self::Error>;
    /// Crée le profil local d'une copie déjà rattachée ailleurs.
    fn insert_received(
        &self,
        account: &AccountId,
        copy: &RemoteCopy,
        zone: TimeZone,
    ) -> Result<Outcome<ProfileId>, Self::Error>;

    /// Accords et retraits à annoncer, dans l'ordre.
    fn notices(&self, owner: &ProfileId) -> Result<Vec<Notice>, Self::Error>;
    fn announced(&self, owner: &ProfileId, notice: &Notice) -> Result<(), Self::Error>;
    /// Aligne les réglages sur un retrait fait ailleurs. Vrai si les J sont arrêtés.
    fn follow_remote(&self, owner: &ProfileId, state: &RemoteState) -> Result<bool, Self::Error>;
    /// L'accord n'est plus valable : il faudra le redonner.
    fn revoke_agreements(&self, owner: &ProfileId) -> Result<(), Self::Error>;

    /// Suit cette époque. Une autre que la dernière fait tout relire.
    fn enter_epoch(&self, owner: &ProfileId, epoch: &str) -> Result<(), Self::Error>;
    /// Fait tout relire après une trop longue absence.
    fn relist(&self, owner: &ProfileId) -> Result<(), Self::Error>;
    /// `None` si l'accord sur les J n'est pas actif.
    fn position(&self, owner: &ProfileId) -> Result<Option<Position>, Self::Error>;
    /// Opérations préparées dont la réponse n'est jamais arrivée.
    fn unanswered(&self, owner: &ProfileId) -> Result<Vec<Operation>, Self::Error>;
    /// Prépare le prochain envoi, vide s'il n'y a rien à envoyer ou aucun accord.
    /// `freeing` : seulement les suppressions.
    fn next_batch(&self, owner: &ProfileId, freeing: bool) -> Result<Vec<Operation>, Self::Error>;
    /// Remet les opérations sans réponse parmi les changements à préparer.
    fn retract(&self, owner: &ProfileId) -> Result<(), Self::Error>;
    fn acknowledge(&self, owner: &ProfileId, receipts: &[Receipt]) -> Result<(), Self::Error>;
    /// Garde une page et son curseur ensemble, sans rien ranger.
    fn receive(&self, owner: &ProfileId, epoch: &str, page: &Page) -> Result<(), Self::Error>;
    /// Range en une fois tout ce qui a été reçu, en fusionnant avec les changements
    /// d'ici.
    fn settle(&self, owner: &ProfileId) -> Result<Settled, Self::Error>;

    fn list_missing(&self, owner: &ProfileId) -> Result<Vec<Missing>, Self::Error>;
    fn resolve_missing(&self, owner: &ProfileId, keep: bool) -> Result<(), Self::Error>;
}

/// Profil du compte, tel que `GET /profiles` le rend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteCopy {
    pub remote: RemoteProfileId,
    pub request_key: String,
    pub name: String,
}

fn done<T, E>(outcome: Result<Outcome<T>, E>) -> Result<T, Error<E>> {
    match outcome.map_err(Error::Storage)? {
        Outcome::Done(value) => Ok(value),
        Outcome::Missing => Err(Error::NotFound),
        Outcome::Stale => Err(Error::Conflict),
    }
}

/// Réglages, attente et questions à poser. Ne contacte personne.
pub fn situation<S: Syncs>(store: &S, owner: &ProfileId) -> Result<Situation, Error<S::Error>> {
    let found = store.situation(owner).map_err(Error::Storage)?;
    found.ok_or(Error::NotFound)
}

/// Accord explicite de l'élève pour un seul usage, après lui avoir montré `Sent::ALL` et
/// `Withheld::ALL`. `text` est la version du texte montré. `Conflict` si le profil n'est
/// rattaché à aucun compte.
pub fn agree<S: Syncs>(
    store: &S,
    owner: &ProfileId,
    usage: Usage,
    text: &str,
) -> Result<(), Error<S::Error>> {
    done(store.start_usage(owner, usage, text))
}

/// Retire un accord. Plus rien ne part dès cet instant, même hors ligne ; le service
/// l'apprend au prochain échange. `erase` demande aussi d'effacer sa copie des J ; celle
/// des pièces l'est toujours. Rien ne change sur l'appareil.
pub fn stop<S: Syncs>(
    store: &S,
    owner: &ProfileId,
    usage: Usage,
    erase: bool,
) -> Result<(), Error<S::Error>> {
    done(store.stop_usage(owner, usage, erase))
}

/// Ouvre sur cet appareil un profil déjà rattaché depuis un autre. Il reste vide jusqu'à
/// l'accord et au premier échange. `Conflict` si l'appareil l'a déjà.
pub fn receive_profile<S, E>(
    store: &S,
    account: &AccountId,
    copy: &RemoteCopy,
    zone: TimeZone,
) -> Result<Profile, Error<E>>
where
    S: Syncs<Error = E> + Profiles<Error = E>,
{
    let id = done(store.insert_received(account, copy, zone))?;
    let profile = store.load(&id).map_err(Error::Storage)?;
    profile.ok_or(Error::NotFound)
}

/// Objets disparus du service pendant une trop longue absence.
pub fn missing<S: Syncs>(store: &S, owner: &ProfileId) -> Result<Vec<Missing>, Error<S::Error>> {
    store.list_missing(owner).map_err(Error::Storage)
}

/// Les garde et les renvoie, ou les retire de cet appareil.
pub fn resolve_missing<S: Syncs>(
    store: &S,
    owner: &ProfileId,
    keep: bool,
) -> Result<(), Error<S::Error>> {
    store.resolve_missing(owner, keep).map_err(Error::Storage)
}

/// Issue d'un échange complet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Synced {
    /// Aucun accord actif : aucune donnée de révision n'est partie.
    Off,
    /// L'accord a été retiré ailleurs, cet appareil s'arrête aussi.
    Withdrawn,
    /// Tout est échangé. Regarder `situation` pour les choix à demander.
    Done,
}

#[derive(Debug, PartialEq)]
pub enum Failure<E> {
    NotFound,
    /// Session d'un autre compte que celui du profil : rien n'est envoyé.
    WrongAccount,
    /// Mettre Memora à jour avant de synchroniser.
    Newer,
    Remote(RemoteError),
    Storage(E),
}

impl<E> From<RemoteError> for Failure<E> {
    fn from(error: RemoteError) -> Self {
        Self::Remote(error)
    }
}

/// Échange complet d'un profil avec le service. Peut être interrompu à tout moment et
/// relancé.
pub fn run<S, R, E>(store: &S, remote: &mut R, owner: &ProfileId) -> Result<Synced, Failure<E>>
where
    S: Syncs<Error = E> + Accounts<Error = E> + Profiles<Error = E>,
    R: Remote,
{
    let link = store.load_link(owner).map_err(Failure::Storage)?;
    let (account, profile) = match link.ok_or(Failure::NotFound)? {
        Link::Attached { account, remote } => (account, remote),
        _ => return Ok(Synced::Off),
    };
    let notices = store.notices(owner).map_err(Failure::Storage)?;
    let active = store.position(owner).map_err(Failure::Storage)?.is_some();
    if notices.is_empty() && !active {
        return Ok(Synced::Off);
    }
    if *remote.account() != account {
        return Err(Failure::WrongAccount);
    }
    for notice in &notices {
        match remote.notify(&profile, notice) {
            Ok(()) => store.announced(owner, notice).map_err(Failure::Storage)?,
            Err(error) => {
                if error == RemoteError::ConsentOutdated {
                    store.revoke_agreements(owner).map_err(Failure::Storage)?;
                }
                return Err(error.into());
            }
        }
    }
    for _ in 0..MOST_ROUNDS {
        match exchange(store, remote, owner, &profile) {
            Err(Failure::Remote(RemoteError::EpochChanged)) => {}
            Err(Failure::Remote(RemoteError::CursorExpired)) => {
                store.relist(owner).map_err(Failure::Storage)?;
            }
            // Le prochain tour lit les réglages du service et s'arrête.
            Err(Failure::Remote(RemoteError::Inactive)) => {}
            other => return other,
        }
    }
    Err(Failure::Remote(RemoteError::Busy))
}

fn exchange<S, R, E>(
    store: &S,
    remote: &mut R,
    owner: &ProfileId,
    profile: &RemoteProfileId,
) -> Result<Synced, Failure<E>>
where
    S: Syncs<Error = E> + Profiles<Error = E>,
    R: Remote,
{
    if store.position(owner).map_err(Failure::Storage)?.is_none() {
        return Ok(Synced::Off);
    }
    let state = remote.state(profile)?;
    if store
        .follow_remote(owner, &state)
        .map_err(Failure::Storage)?
    {
        return Ok(Synced::Withdrawn);
    }
    let epoch = state.epoch.ok_or(RemoteError::Refused)?;
    store.enter_epoch(owner, &epoch).map_err(Failure::Storage)?;
    // Une réponse perdue se redemande avant de lire quoi que ce soit.
    let unanswered = store.unanswered(owner).map_err(Failure::Storage)?;
    if !unanswered.is_empty() {
        match send(store, remote, owner, profile, &epoch, &unanswered) {
            // Refusé pour de bon : l'envoi est défait, la lecture continue.
            Err(Failure::Remote(RemoteError::Refused | RemoteError::Full)) => {}
            other => {
                other?;
            }
        }
    }
    let mut refused = None;
    for _ in 0..MOST_ROUNDS {
        loop {
            // Un retrait fait pendant l'échange l'arrête ici.
            let Some(from) = store.position(owner).map_err(Failure::Storage)? else {
                return Ok(Synced::Off);
            };
            let page = remote.pull(profile, &from)?;
            store
                .receive(owner, &epoch, &page)
                .map_err(Failure::Storage)?;
            if !page.more {
                break;
            }
        }
        if store.settle(owner).map_err(Failure::Storage)? == Settled::Newer {
            return Err(Failure::Newer);
        }
        let mut settled = true;
        while settled {
            let batch = store.next_batch(owner, refused.is_some());
            let batch = batch.map_err(Failure::Storage)?;
            if let Some(cause) = refused.filter(|_| batch.is_empty()) {
                return Err(Failure::Remote(cause));
            }
            if batch.is_empty() {
                let local = store.load(owner).map_err(Failure::Storage)?;
                let name = local.ok_or(Failure::NotFound)?.details.name;
                let active = store.position(owner).map_err(Failure::Storage)?.is_some();
                if active && name != state.name {
                    // Un nom que le service refuse reste seulement sur les appareils.
                    match remote.rename(profile, &name) {
                        Ok(()) | Err(RemoteError::Refused) => {}
                        Err(error) => return Err(error.into()),
                    }
                }
                return Ok(Synced::Done);
            }
            settled = match send(store, remote, owner, profile, &epoch, &batch) {
                // Service plein : supprimer fait de la place pour l'échange suivant.
                Err(Failure::Remote(cause @ (RemoteError::Refused | RemoteError::Full)))
                    if refused.is_none() =>
                {
                    refused = Some(cause);
                    true
                }
                other => other?,
            };
        }
    }
    Err(Failure::Remote(RemoteError::Busy))
}

/// Vrai si tout a été accepté. Sinon, il faut relire avant de renvoyer.
fn send<S, R, E>(
    store: &S,
    remote: &mut R,
    owner: &ProfileId,
    profile: &RemoteProfileId,
    epoch: &str,
    operations: &[Operation],
) -> Result<bool, Failure<E>>
where
    S: Syncs<Error = E>,
    R: Remote,
{
    let receipts = match remote.push(profile, epoch, operations) {
        Err(cause @ (RemoteError::Refused | RemoteError::Full)) => {
            store.retract(owner).map_err(Failure::Storage)?;
            return Err(cause.into());
        }
        other => other?,
    };
    let answered = receipts.len() == operations.len()
        && receipts.iter().zip(operations).all(|(r, o)| r.key == o.key);
    if !answered {
        return Err(RemoteError::Refused.into());
    }
    store
        .acknowledge(owner, &receipts)
        .map_err(Failure::Storage)?;
    Ok(receipts.iter().all(|r| r.verdict == Verdict::Accepted))
}
