//! Client réseau du service facultatif : session, profils du compte et synchronisation
//! (#44). Le cœur décide de tout ; ici, seulement l'échange HTTPS du contrat décrit dans
//! `docs/serveur.md`.
//!
//! Aucune adresse n'est fournie : sans [`Address`] donnée par l'appelant, rien ne part.
//! Ni jeton, ni contenu, ni adresse ne doit finir dans un journal ou une erreur.
#![deny(clippy::print_stdout, clippy::print_stderr, clippy::dbg_macro)]

mod address;
mod client;
mod remote;
mod transport;
mod vault;

pub use address::Address;
pub use client::{Client, Error};
pub use transport::{Https, Request, Response, Transport, Unreachable};
pub use vault::{Tokens, Vault};
