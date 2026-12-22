//! Cœur de Memora, indépendant de toute interface.
//!
//! - `domain` : types et calculs purs, sans horloge, réseau ni base.
//! - `usecases` : opérations offertes aux clients, et interfaces de stockage.
//! - `storage` : adaptateur SQLite de ces interfaces.
pub mod domain;
pub mod school;
pub mod storage;
pub mod usecases;
