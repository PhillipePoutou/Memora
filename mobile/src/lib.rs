//! Liaison du cœur de Memora avec Swift et Kotlin (docs/liaison-mobile.md).
//!
//! - `api` : l'objet `Memora` et ses opérations, seul point d'entrée des clients.
//! - `dto` : les objets échangés, sans règle métier.
//! - `error` : les erreurs, toutes récupérables.
//! - `worker` : le fil qui possède la base.
//!
//! Aucune règle métier ici : chaque opération convertit ses paramètres, appelle un cas
//! d'usage et convertit sa réponse.
#![deny(clippy::print_stdout, clippy::print_stderr, clippy::dbg_macro)]

mod api;
mod dto;
mod error;
mod worker;

pub use api::*;
pub use dto::*;
pub use error::*;

uniffi::setup_scaffolding!();
