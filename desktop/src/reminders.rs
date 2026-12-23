//! Envoi des rappels (#33), tant que Memora est ouverte. Le cœur dit quelle file avoir ;
//! ce module la garde en mémoire, comme le ferait un système qui programme, et envoie
//! chaque rappel à son heure après avoir relu l'état.
//!
//! - `journal` : identifiants partis, pour ne rien envoyer deux fois.
//! - `system` : les notifications de chaque système, derrière [`Notifier`].
pub mod journal;
mod system;

use crate::session::{Clock, FILE};
use journal::Journal;
use memora::{
    domain::reminder::{Kind, Permission, Reminder},
    storage::Store,
    usecases::reminders::plan,
};
use std::{
    path::PathBuf,
    sync::{Arc, mpsc},
    thread,
    time::Duration,
};
pub use system::System;
#[cfg(windows)]
pub use system::identify;

/// Notifications d'un système. Appelé hors du fil d'affichage.
pub trait Notifier: Send + Sync {
    /// Seulement lu quand un rappel est activé. Ne demande rien à l'élève.
    fn permission(&self) -> Permission;
    /// `text` est l'un des textes fixes du cœur.
    fn send(&self, text: &str) -> Result<(), String>;
    /// Ce que l'élève doit savoir de ce système quand des rappels sont activés.
    fn about(&self) -> &'static str;
}

/// Les notifications de l'application, absentes des tests qui n'en posent pas.
pub struct Outlet(pub Arc<dyn Notifier>);

impl gpui::Global for Outlet {}

/// Où en sont les envois, pour l'écran Rappels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// Aucun rappel activé : le système n'est pas interrogé.
    Off,
    Ready(&'static str),
    Refused,
    /// Les données n'ont pas pu être relues : rien ne part tant que cela dure.
    Unreadable,
    /// Le dernier envoi n'est pas parti, avec la cause.
    Failed(String),
}

/// Attente la plus longue : une veille ou un changement d'heure est vu au plus tard
/// après elle, l'horloge des attentes ne suivant pas celle du mur.
const LONGEST: i64 = 60;

/// Attente d'un envoi. Un système muet ne doit pas retenir les fils de fond.
const PATIENCE: Duration = Duration::from_secs(10);

pub struct Service {
    folder: PathBuf,
    clock: Clock,
    notifier: Arc<dyn Notifier>,
    /// Rappels à venir. Jamais enregistrés : un lancement repart de l'état des données,
    /// et ne rattrape pas une heure passée avant lui.
    pending: Vec<Reminder>,
    failure: Option<String>,
    pub patience: Duration,
}

impl Service {
    pub fn new(folder: PathBuf, clock: Clock, notifier: Arc<dyn Notifier>) -> Self {
        Self {
            folder,
            clock,
            notifier,
            pending: Vec::new(),
            failure: None,
            patience: PATIENCE,
        }
    }

    /// Envoie ce qui est dû et reprend la file. Rend l'état des envois et l'attente avant
    /// le prochain passage.
    pub fn check(&mut self) -> (Status, Duration) {
        let now = (self.clock)();
        let (status, wait) = match self.run(now) {
            Some(status) => {
                let next = self.pending.iter().map(|r| r.at_utc - now).min();
                (status, next.unwrap_or(LONGEST).clamp(1, LONGEST))
            }
            // Un rappel dû resté en attente ne fait pas relire chaque seconde.
            None => (Status::Unreadable, LONGEST),
        };
        (status, Duration::from_secs(wait.unsigned_abs()))
    }

    /// `None` si les données n'ont pas pu être lues.
    fn run(&mut self, now: i64) -> Option<Status> {
        let file = self.folder.join(FILE);
        if !file.exists() {
            self.pending.clear();
            return Some(Status::Off);
        }
        // Relu à chaque passage : désactivé, fait, reporté ou annulé ne part pas.
        let store = Store::open(&file).ok()?;
        // Sans interroger le système : le cœur dit seulement si un rappel est activé.
        let any = plan(&store, Permission::NeverAsked, &[], now).ok()?;
        if !any.ask_permission {
            self.pending.clear();
            self.failure = None;
            return Some(Status::Off);
        }
        let permission = self.notifier.permission();
        let journal = Journal::new(&self.folder);
        // D'abord ce qui est dû : ce que le cœur ne veut plus est retiré, le reste part.
        // Puis la file à venir, une fois ces envois notés : un rappel dû encore en
        // attente passerait sinon pour parti, et retiendrait la nouvelle heure du jour.
        for sending in [true, false] {
            let mut known = journal.sent().ok()?;
            known.extend(self.pending.iter().map(|r| r.id.clone()));
            let changes = plan(&store, permission, &known, now).ok()?;
            self.pending.retain(|r| !changes.cancel.contains(&r.id));
            if sending {
                self.send_due(&journal, now);
            } else {
                self.pending.extend(changes.schedule);
            }
        }
        Some(match (&self.failure, permission) {
            (_, Permission::Denied) => Status::Refused,
            (Some(cause), _) => Status::Failed(cause.clone()),
            (None, _) => Status::Ready(self.notifier.about()),
        })
    }

    fn send_due(&mut self, journal: &Journal, now: i64) {
        let (due, later) = self.pending.drain(..).partition(|r| r.at_utc <= now);
        self.pending = later;
        let due: Vec<Reminder> = due;
        // Un envoi réussi n'efface pas l'échec d'un autre du même passage.
        let mut outcome: Option<Option<String>> = None;
        // Après une veille, deux heures passées d'un même type ne font qu'un envoi.
        let mut said: Vec<Kind> = Vec::new();
        for reminder in due {
            // Noté avant l'envoi : au pire un rappel manque, jamais deux.
            let result = match journal.claim(&reminder.id) {
                Ok(true) if !said.contains(&reminder.kind) => {
                    said.push(reminder.kind);
                    self.send(reminder.kind.message())
                }
                Ok(_) => continue,
                Err(cause) => Err(cause.to_string()),
            };
            let failure = outcome.get_or_insert(None);
            *failure = failure.take().or(result.err());
        }
        if let Some(failure) = outcome {
            self.failure = failure;
        }
    }

    /// Sur un fil à part, abandonné si le système ne répond pas.
    fn send(&self, text: &'static str) -> Result<(), String> {
        let (said, answer) = mpsc::channel();
        let notifier = self.notifier.clone();
        thread::Builder::new()
            .name("memora-rappel".into())
            .spawn(move || said.send(notifier.send(text)))
            .map_err(|e| e.to_string())?;
        answer
            .recv_timeout(self.patience)
            .unwrap_or_else(|_| Err("le système ne répond pas".into()))
    }
}
