//! Lecture facultative de Pronote (MJ-SYNC-002), derrière le port
//! [`SchoolSource`](memora::school::SchoolSource) du cœur, qui reste sans réseau.
//!
//! Le protocole n'est pas officiel. Il est repris du POC jmethod, lui-même fondé sur
//! pronotepy (MIT, voir `licenses/PRONOTEPY-MIT`). Contrat dans `docs/pronote.md`.
//!
//! Rien n'est écrit sur les sorties du programme, et aucune erreur ne transporte de
//! texte (docs/confidentialite.md).
#![deny(clippy::print_stdout, clippy::print_stderr, clippy::dbg_macro)]

mod address;
mod crypto;
mod error;
mod page;
mod read;
mod secret;
mod session;
mod source;
#[cfg(test)]
mod tests;
mod transport;
mod vault;

pub use address::Address;
pub use error::Error;
pub use secret::Secret;
pub use source::{Keep, Login, ParentalConsent, PronoteSource, Throttle};
pub use transport::{Https, Request, Response, Transport};
pub use vault::{MemoryVault, SystemVault, Vault, VaultUnavailable};
