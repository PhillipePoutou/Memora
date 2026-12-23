//! Session et profils d'un compte.
use crate::{Address, Https, Request, Response, Tokens, Transport, Vault};
use memora::{
    domain::account::{AttachRequest, RemoteProfileId},
    usecases::sync::{RemoteCopy, RemoteError},
};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::{
    fmt,
    time::{Duration, Instant},
};

/// Attente la plus longue suivie. Au-delà, le service est interrogé de nouveau.
const LONGEST_PAUSE: u32 = 60 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// Adresse ou mot de passe refusés.
    Credentials,
    /// Trop d'essais, à reprendre plus tard.
    TooManyAttempts,
    /// Le système n'a pas pu garder la session : elle n'est pas ouverte.
    Vault,
    Remote(RemoteError),
}

impl From<RemoteError> for Error {
    fn from(error: RemoteError) -> Self {
        Self::Remote(error)
    }
}

/// Client d'une session. Les appels attendent la réponse : à lancer hors du fil
/// d'affichage.
pub struct Client<V, T = Https> {
    address: Address,
    vault: V,
    transport: T,
    pub(crate) tokens: Option<Tokens>,
    /// Version du profil lue sur le service, à redonner pour le renommer.
    pub(crate) version: Option<i64>,
    /// Avant cet instant, la synchronisation ne demande rien au service.
    paused: Option<Instant>,
}

impl<V, T> fmt::Debug for Client<V, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Client(…)")
    }
}

#[derive(Deserialize)]
pub(crate) struct Profile {
    id: String,
    request_key: String,
    pub(crate) name: String,
    pub(crate) version: i64,
}

#[derive(Deserialize)]
struct Refusal {
    error: String,
}

impl<V: Vault> Client<V> {
    pub fn new(address: Address, vault: V) -> Self {
        Self::with(address, vault, Https::new())
    }
}

impl<V: Vault, T: Transport> Client<V, T> {
    /// Reprend la session gardée, s'il y en a une. Ne contacte personne.
    pub fn with(address: Address, vault: V, transport: T) -> Self {
        let tokens = vault.load();
        Self {
            address,
            vault,
            transport,
            tokens,
            version: None,
            paused: None,
        }
    }

    pub fn is_open(&self) -> bool {
        self.tokens.is_some()
    }

    /// Ouvre une session. `label` nomme l'appareil dans la liste des sessions.
    pub fn log_in(&mut self, email: &str, password: &str, label: &str) -> Result<(), Error> {
        let body = json!({ "email": email, "password": password, "label": label });
        let answer = self.send("POST", "sessions", Some(&body), None)?;
        match answer.status {
            201 => {
                let tokens = Tokens::read(&answer.body).ok_or(RemoteError::Refused)?;
                // L'attente était celle de la session d'avant, peut-être d'un autre compte.
                self.paused = None;
                self.keep(tokens)
            }
            401 => Err(Error::Credentials),
            429 => Err(Error::TooManyAttempts),
            _ => Err(refused(&answer).into()),
        }
    }

    /// Ferme la session, sur l'appareil même sans réponse du service. Profils et
    /// révisions restent.
    pub fn log_out(&mut self) -> Result<(), Error> {
        let closed = self.call("DELETE", "sessions/current", None);
        self.close();
        match closed {
            Ok(_) | Err(RemoteError::SessionExpired) => Ok(()),
            Err(error) => Err(error.into()),
        }
    }

    /// Profils du compte, pour en ouvrir un sur cet appareil.
    pub fn profiles(&mut self) -> Result<Vec<RemoteCopy>, Error> {
        #[derive(Deserialize)]
        struct Listed {
            profiles: Vec<Profile>,
        }
        let listed: Listed = self.ask("GET", "profiles", None)?;
        let copies = listed.profiles.into_iter().map(|profile| {
            Some(RemoteCopy {
                remote: RemoteProfileId::new(&profile.id)?,
                request_key: profile.request_key,
                name: profile.name,
            })
        });
        let copies: Option<Vec<_>> = copies.collect();
        copies.ok_or(Error::Remote(RemoteError::Refused))
    }

    /// Envoie la demande de rattachement acceptée par l'élève. La répéter est sans effet.
    pub fn attach(&mut self, request: &AttachRequest) -> Result<RemoteProfileId, Error> {
        let AttachRequest { request_key, name } = request;
        let body = json!({ "request_key": request_key, "name": name });
        let profile: Profile = self.ask("POST", "profiles", Some(&body))?;
        RemoteProfileId::new(&profile.id).ok_or(Error::Remote(RemoteError::Refused))
    }

    /// Efface la copie du service. Le profil local reste.
    pub fn erase(&mut self, profile: &RemoteProfileId) -> Result<(), Error> {
        let path = format!("profiles/{}", profile.as_str());
        Ok(self.call("DELETE", &path, None).map(drop)?)
    }

    fn keep(&mut self, tokens: Tokens) -> Result<(), Error> {
        if !self.vault.save(&tokens) {
            self.close();
            return Err(Error::Vault);
        }
        self.tokens = Some(tokens);
        Ok(())
    }

    fn close(&mut self) {
        self.tokens = None;
        self.vault.forget();
    }

    fn send(
        &self,
        method: &'static str,
        path: &str,
        body: Option<&Value>,
        tokens: Option<&Tokens>,
    ) -> Result<Response, RemoteError> {
        let body = body.map(Value::to_string);
        let mut request = Request::new(&self.address, method, path, body);
        if let Some(tokens) = tokens {
            request.token = tokens.access.clone();
        }
        let sent = self.transport.send(&request);
        sent.map_err(|_| RemoteError::Offline)
    }

    /// Demande sous session. Un accès expiré est renouvelé une seule fois, puis la demande
    /// répétée.
    pub(crate) fn call(
        &mut self,
        method: &'static str,
        path: &str,
        body: Option<&Value>,
    ) -> Result<Response, RemoteError> {
        let tokens = self.tokens.as_ref().ok_or(RemoteError::SessionExpired)?;
        let mut answer = self.send(method, path, body, Some(tokens))?;
        if answer.status == 401 {
            self.renew()?;
            answer = self.send(method, path, body, self.tokens.as_ref())?;
        }
        match answer.status {
            200..=299 => Ok(answer),
            _ => Err(self.failed(&answer)),
        }
    }

    /// Sans réponse, les anciens jetons restent : le service rend les mêmes nouveaux pendant
    /// une minute.
    fn renew(&mut self) -> Result<(), RemoteError> {
        let tokens = self.tokens.as_ref().ok_or(RemoteError::SessionExpired)?;
        let body = json!({ "refresh_token": *tokens.refresh });
        let answer = self.send("POST", "sessions/refresh", Some(&body), None)?;
        match answer.status {
            200 => {
                let renewed = Tokens::read(&answer.body).ok_or(RemoteError::Refused)?;
                if renewed.account != tokens.account {
                    return Err(RemoteError::Refused);
                }
                // Impossible à garder : la session est à rouvrir.
                self.keep(renewed).map_err(|_| RemoteError::SessionExpired)
            }
            401 => {
                self.close();
                Err(RemoteError::SessionExpired)
            }
            _ => Err(self.failed(&answer)),
        }
    }

    /// Garde l'attente demandée par le service.
    fn failed(&mut self, answer: &Response) -> RemoteError {
        let cause = refused(answer);
        if let RemoteError::Later(wait) = cause {
            self.paused = Some(Instant::now() + Duration::from_secs(wait.into()));
        }
        cause
    }

    /// À vérifier avant une demande de synchronisation. Pendant l'attente, rien ne part. Une
    /// déconnexion, un retrait d'accord ou un effacement n'attendent pas.
    pub(crate) fn ready(&self) -> Result<(), RemoteError> {
        let left = self
            .paused
            .and_then(|until| until.checked_duration_since(Instant::now()));
        match left {
            Some(left) if !left.is_zero() => {
                let seconds = left.as_secs() + u64::from(left.subsec_nanos() > 0);
                let seconds = u32::try_from(seconds).unwrap_or(LONGEST_PAUSE);
                Err(RemoteError::Later(seconds))
            }
            _ => Ok(()),
        }
    }

    pub(crate) fn ask<D: DeserializeOwned>(
        &mut self,
        method: &'static str,
        path: &str,
        body: Option<&Value>,
    ) -> Result<D, RemoteError> {
        let answer = self.call(method, path, body)?;
        serde_json::from_slice(&answer.body).map_err(|_| RemoteError::Refused)
    }
}

/// Sens d'une réponse d'échec.
fn refused(answer: &Response) -> RemoteError {
    let code = serde_json::from_slice::<Refusal>(&answer.body);
    let code = code.map(|refusal| refusal.error).unwrap_or_default();
    match (answer.status, code.as_str()) {
        (401, _) => RemoteError::SessionExpired,
        (403, "sync_inactive" | "documents_inactive") => RemoteError::Inactive,
        (404, "not_found") => RemoteError::NotFound,
        (409, "epoch_changed") => RemoteError::EpochChanged,
        // Un curseur que le service n'a jamais donné se corrige aussi par une relecture.
        (409, "cursor_expired") | (422, "cursor") => RemoteError::CursorExpired,
        (409, "version_conflict") => RemoteError::Busy,
        (422, "consent_version") => RemoteError::ConsentOutdated,
        (422, "too_much_data") => RemoteError::Full,
        (429 | 503, _) if answer.retry_after.is_some() => {
            let wait = answer.retry_after.unwrap_or_default();
            RemoteError::Later(wait.clamp(1, LONGEST_PAUSE))
        }
        (408 | 429 | 500..=599, _) => RemoteError::Busy,
        _ => RemoteError::Refused,
    }
}
