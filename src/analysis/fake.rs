use super::{Analyst, Failure, Known, Progress, Purpose, Read, Request};
use crate::domain::document::{Certainty, Untrusted};
use std::{
    collections::{HashMap, VecDeque},
    sync::{Mutex, MutexGuard, PoisonError},
};

/// Prochaine réaction du faux fournisseur à un envoi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Script {
    /// Répond aussitôt.
    Answer(Vec<Read>),
    /// Reçoit, et répondra à une vérification.
    Later(Vec<Read>),
    /// Reçoit et garde, mais la réponse se perd.
    Lost(Vec<Read>),
    /// Échoue sans rien recevoir.
    Fail(Failure),
}

/// Faux fournisseur : réponses déterministes et fictives, rien ne sort du processus.
#[derive(Debug, Default)]
pub struct FakeAnalyst(Mutex<State>);

#[derive(Debug, Default)]
struct State {
    scripts: VecDeque<Script>,
    forgetful: bool,
    offline: bool,
    sent: Vec<Request>,
    kept: HashMap<String, Vec<Read>>,
    erased: Vec<String>,
}

impl FakeAnalyst {
    /// Suit les réactions données, puis répond toujours [`FakeAnalyst::reading`].
    pub fn new(scripts: impl IntoIterator<Item = Script>) -> Self {
        let fake = Self::default();
        fake.state().scripts.extend(scripts);
        fake
    }

    /// Une phrase sûre par page.
    pub fn reading(request: &Request) -> Vec<Read> {
        let Purpose::Transcribe = request.purpose;
        (0..request.pages.len())
            .map(|page| Read {
                page,
                certainty: Certainty::Sure,
                text: Untrusted::new(&format!("Texte fictif de la page {}", page + 1)),
            })
            .collect()
    }

    /// Ne sait plus dire s'il a reçu une demande.
    pub fn set_forgetful(&self, forgetful: bool) {
        self.state().forgetful = forgetful;
    }

    /// Plus aucun appel n'aboutit.
    pub fn set_offline(&self, offline: bool) {
        self.state().offline = offline;
    }

    /// Demandes parties, dans l'ordre.
    pub fn sent(&self) -> Vec<Request> {
        self.state().sent.clone()
    }

    /// Clés dont le contenu est encore chez le fournisseur.
    pub fn kept(&self) -> Vec<String> {
        self.state().kept.keys().cloned().collect()
    }

    pub fn erased(&self) -> Vec<String> {
        self.state().erased.clone()
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

const NO_NETWORK: Failure = Failure::NotSent { retry_after: None };

impl Analyst for FakeAnalyst {
    fn name(&self) -> &str {
        "Analyse fictive"
    }

    fn submit(&self, request: &Request) -> Result<Progress, Failure> {
        let mut state = self.state();
        if state.offline {
            return Err(NO_NETWORK);
        }
        state.sent.push(request.clone());
        let script = state.scripts.pop_front();
        let script = script.unwrap_or_else(|| Script::Answer(Self::reading(request)));
        let (reads, progress) = match script {
            Script::Answer(reads) => (reads.clone(), Ok(Progress::Done(reads))),
            Script::Later(reads) => {
                let reference = Some(format!("fictif-{}", state.sent.len()));
                (reads, Ok(Progress::Pending { reference }))
            }
            Script::Lost(reads) => (reads, Err(Failure::Uncertain)),
            Script::Fail(failure) => return Err(failure),
        };
        state.kept.insert(request.key.clone(), reads);
        progress
    }

    fn check(&self, key: &str, _: Option<&str>) -> Result<Known, Failure> {
        let state = self.state();
        if state.offline {
            return Err(NO_NETWORK);
        }
        Ok(match state.kept.get(key) {
            _ if state.forgetful => Known::Unknown,
            Some(reads) => Known::Found(Progress::Done(reads.clone())),
            None => Known::Absent,
        })
    }

    fn erase(&self, key: &str, _: Option<&str>) -> Result<(), Failure> {
        let mut state = self.state();
        if state.offline {
            return Err(NO_NETWORK);
        }
        state.kept.remove(key);
        state.erased.push(key.to_owned());
        Ok(())
    }
}
