//! Cœur de Memora, indépendant de toute interface.
//!
//! - `domain` : types et calculs purs, sans horloge, réseau ni base.
//! - `usecases` : opérations offertes aux clients, et interfaces de stockage.
//! - `storage` : adaptateur SQLite de ces interfaces.
//!
//! Le cœur n'écrit rien sur les sorties du programme : une donnée d'élève ne doit
//! pas finir dans un journal (docs/confidentialite.md).
#![deny(clippy::print_stdout, clippy::print_stderr, clippy::dbg_macro)]

pub mod analysis;
pub mod domain;
pub mod school;
pub mod storage;
pub mod usecases;
