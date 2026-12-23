//! Service facultatif de Memora : comptes, sessions, profils rattachés et leur
//! synchronisation.
//!
//! Le contrat est décrit dans `docs/serveur.md`. L'application n'en dépend pas : sans
//! compte ni réseau, toutes les révisions restent possibles.
//!
//! Une donnée reçue ne doit finir ni dans un journal, ni dans une erreur. Seul
//! `report` écrit sur la sortie d'erreur, avec un texte fixe.
#![deny(clippy::print_stdout, clippy::print_stderr, clippy::dbg_macro)]

pub mod accounts;
pub mod config;
pub mod crypto;
pub mod db;
pub mod error;
pub mod http;
pub mod journal;
pub mod limits;
pub mod mail;
pub mod profiles;
pub mod purge;
pub mod sessions;
pub mod sync;
pub mod turns;

use crypto::{Key, Passwords};
use mail::Mailer;
use sqlx::PgPool;
use std::sync::Arc;

const LONGEST_SEND: std::time::Duration = std::time::Duration::from_secs(10);

/// Instant courant en secondes Unix, remplaçable dans les tests.
pub type Clock = Arc<dyn Fn() -> i64 + Send + Sync>;

#[derive(Clone)]
pub struct App {
    pub db: PgPool,
    pub rules: Arc<config::Rules>,
    pub key: Arc<Key>,
    pub passwords: Passwords,
    pub mailer: Arc<dyn Mailer>,
    pub clock: Clock,
    pub turns: Arc<turns::Turns>,
}

impl App {
    pub fn now(&self) -> i64 {
        (self.clock)()
    }

    /// Une messagerie qui ne répond pas vaut un échec, avant la coupure de la requête.
    pub async fn send(&self, to: &str, message: mail::Message) -> Result<(), mail::Undelivered> {
        let sent = tokio::time::timeout(LONGEST_SEND, self.mailer.send(to, message)).await;
        sent.unwrap_or(Err(mail::Undelivered))
    }
}

pub fn system_clock() -> Clock {
    Arc::new(|| {
        let elapsed = std::time::SystemTime::UNIX_EPOCH.elapsed();
        elapsed.map_or(0, |d| d.as_secs() as i64)
    })
}

/// Message de panne, sans donnée reçue ni détail venu de la base.
#[allow(clippy::print_stderr)]
pub fn report(what: &str, code: &str) {
    eprintln!("memora-server : {what} ({code})");
}
