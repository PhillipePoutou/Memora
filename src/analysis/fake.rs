use super::{
    Analyst, Answer, Assessed, Drafted, Failure, Format, Graded, Known, Progress, Proposal,
    Proposed, Purpose, Read, Request,
};
use crate::domain::{
    document::{Certainty, Untrusted},
    exam_format::QuestionKind,
    sheet::Sheet,
    support::Segment,
};
use std::{
    collections::{HashMap, VecDeque},
    sync::{Mutex, MutexGuard, PoisonError},
};

/// Prochaine réaction du faux fournisseur à un envoi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Script {
    /// Répond aussitôt.
    Answer(Answer),
    /// Reçoit, et répondra à une vérification.
    Later(Answer),
    /// Reçoit et garde, mais la réponse se perd.
    Lost(Answer),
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
    kept: HashMap<String, Answer>,
    erased: Vec<String>,
}

impl FakeAnalyst {
    /// Suit les réactions données, puis répond toujours [`FakeAnalyst::reading`].
    pub fn new(scripts: impl IntoIterator<Item = Script>) -> Self {
        let fake = Self::default();
        fake.state().scripts.extend(scripts);
        fake
    }

    /// Une phrase sûre par page, une question sans note par texte, un sujet au bon
    /// barème, une correction sans points par question, ou un support par passage.
    pub fn reading(request: &Request) -> Answer {
        match request.purpose {
            Purpose::Transcribe => (0..request.pages.len())
                .map(|page| Read {
                    page,
                    certainty: Certainty::Sure,
                    text: Untrusted::new(&format!("Texte fictif de la page {}", page + 1)),
                })
                .collect::<Vec<_>>()
                .into(),
            Purpose::Assess => (request.texts.iter().enumerate())
                .map(|(index, text)| Assessed {
                    label: Untrusted::new(&format!("{}", index + 1)),
                    answer: text.clone(),
                    comment: Untrusted::new(""),
                    explanation: Untrusted::new("Explication fictive"),
                    points: None,
                    out_of: None,
                    notions: Vec::new(),
                    fault: None,
                    certainty: Certainty::Uncertain,
                })
                .collect::<Vec<_>>()
                .into(),
            Purpose::Compose => Self::subject(request).into(),
            Purpose::Grade => (0..request.paper.len())
                .map(|question| Graded {
                    question,
                    answer: Untrusted::new(""),
                    points: None,
                    explanation: Untrusted::new("Explication fictive"),
                    fault: None,
                    certainty: Certainty::Uncertain,
                })
                .collect::<Vec<_>>()
                .into(),
            Purpose::Propose => (request.texts.iter().enumerate())
                .zip(request.formats.iter().cycle())
                .map(|((excerpt, quote), format)| Proposed {
                    proposal: support(excerpt + 1, *format),
                    excerpt,
                    quote: quote.clone(),
                    notion: None,
                })
                .collect::<Vec<_>>()
                .into(),
        }
    }

    fn subject(request: &Request) -> Vec<Drafted> {
        let Some(brief) = &request.brief else {
            return Vec::new();
        };
        let count = u32::try_from(brief.questions).unwrap_or(u32::MAX).max(1);
        let total = brief.total.hundredths();
        (0..count)
            .map(|index| {
                let kind = brief.kinds[index as usize % brief.kinds.len()];
                let choice = kind == QuestionKind::Choice;
                Drafted {
                    kind,
                    statement: Untrusted::new(&format!("Énoncé fictif {}", index + 1)),
                    choices: if choice {
                        ["Choix A", "Choix B"].map(Untrusted::new).into()
                    } else {
                        Vec::new()
                    },
                    answer: Untrusted::new(if choice { "Choix B" } else { "Vrai" }),
                    explanation: Untrusted::new("Explication fictive"),
                    // La première question prend le reste de la division.
                    points: total / count + if index == 0 { total % count } else { 0 },
                    notions: Vec::new(),
                }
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

fn support(number: usize, format: Format) -> Proposal {
    let (front, back) = (format!("Question fictive {number}"), "Réponse fictive");
    match format {
        Format::Card => Proposal::Card {
            front,
            back: back.into(),
        },
        Format::Cloze => Proposal::Cloze {
            segments: vec![
                Segment::Text(format!("{front} : ")),
                Segment::Hidden(back.into()),
            ],
        },
        Format::Sheet => Proposal::Sheet(Sheet::from_plain(front, back)),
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
