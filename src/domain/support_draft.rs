//! Supports assistés (#32) : les passages choisis, et les cartes et fiches proposées.
//!
//! Une suggestion n'est pas un support : rien n'entre dans une bibliothèque avant la
//! validation de l'élève. Le texte envoyé et le texte reçu sont des données, jamais des
//! consignes.
use super::{
    course::{CourseId, NotionId},
    course_draft::cut,
    document::{DocumentId, MAX_TEXT_BYTES, Untrusted},
    profile::Invalid,
    sheet::{Block, Sheet, Span},
    subject::{name_key, spaced},
    support::{Content, Segment, SupportId},
};
use serde_json::{Value, json};
use std::{collections::HashSet, fmt};

/// Bornes provisoires (docs/decisions.md).
pub const MAX_EXCERPTS: usize = 50;
/// Suggestions d'un brouillon. Le surplus d'une réponse est écarté, et signalé.
pub const MAX_SUGGESTIONS: usize = 30;
/// Au-delà, la réponse entière est refusée.
const MAX_PROPOSED: usize = 500;
/// Longueur d'une suggestion corrigée, encodée.
const MAX_PROPOSAL_BYTES: usize = MAX_TEXT_BYTES;
const MAX_LABEL_CHARS: usize = 80;
/// Un extrait plus court ne situe rien, sauf s'il est le passage entier.
const MIN_QUOTE_CHARS: usize = 12;

macro_rules! identifier {
    ($($(#[$doc:meta])* $name:ident),*) => {$(
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        pub struct $name(String);

        impl $name {
            pub fn new(id: impl Into<String>) -> Self {
                Self(id.into())
            }
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }
    )*};
}
identifier!(SupportDraftId, SuggestionId);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Format {
    /// Carte recto-verso.
    Card,
    /// Carte en texte à trous.
    Cloze,
    /// Fiche mémo.
    Sheet,
}

impl Format {
    pub const ALL: [Self; 3] = [Self::Card, Self::Cloze, Self::Sheet];

    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Card => "card",
            Self::Cloze => "cloze",
            Self::Sheet => "sheet",
        }
    }

    pub(crate) fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|format| format.code() == code)
    }
}

/// D'où vient un passage.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Source {
    /// Le résumé du cours choisi.
    Course,
    /// Le texte relu par l'élève d'un de ses documents.
    Document(DocumentId),
}

/// Passage choisi : une partie, ou la totalité, du texte de sa source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Excerpt {
    pub source: Source,
    pub text: Untrusted,
}

/// Ce que l'élève choisit. Rien d'autre ne part à l'analyse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection {
    /// Les supports iront dans sa matière.
    pub course: CourseId,
    pub excerpts: Vec<Excerpt>,
    /// Notions de ce cours auxquelles relier les suggestions. Peut être vide.
    pub notions: Vec<NotionId>,
    pub formats: Vec<Format>,
}

fn distinct<T: Clone + PartialEq>(all: Vec<T>) -> Vec<T> {
    let mut kept: Vec<T> = Vec::new();
    for item in all {
        if !kept.contains(&item) {
            kept.push(item);
        }
    }
    kept
}

impl Selection {
    pub fn normalized(self) -> Result<Self, Invalid> {
        let bytes = |excerpts: &[Excerpt]| -> usize {
            let sizes = excerpts.iter().map(|e| e.text.as_untrusted().len());
            sizes.sum()
        };
        if self.excerpts.len() > MAX_EXCERPTS || bytes(&self.excerpts) > MAX_TEXT_BYTES {
            return Err(Invalid::TooManyExcerpts);
        }
        let excerpts = (self.excerpts.into_iter())
            .filter(|excerpt| !excerpt.text.is_blank())
            .map(|excerpt| Excerpt {
                text: Untrusted::new(excerpt.text.as_untrusted().trim()),
                ..excerpt
            });
        let excerpts = distinct(excerpts.collect());
        if excerpts.is_empty() {
            return Err(Invalid::NoExcerpt);
        }
        let formats = distinct(self.formats);
        if formats.is_empty() {
            return Err(Invalid::NoFormat);
        }
        Ok(Self {
            course: self.course,
            excerpts,
            notions: distinct(self.notions),
            formats,
        })
    }
}

/// Contenu d'une suggestion. Il peut rester incomplet jusqu'à sa validation.
#[derive(Clone, PartialEq, Eq)]
pub enum Proposal {
    Card {
        front: String,
        back: String,
    },
    Cloze {
        segments: Vec<Segment>,
    },
    /// Sans image ni bloc inconnu : ils s'ajoutent une fois la fiche créée.
    Sheet(Sheet),
}

/// Le texte tiré d'un cours reste hors des mises au point.
impl fmt::Debug for Proposal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Proposal({})", self.format().code())
    }
}

/// Ce qui fait de deux supports d'une même matière des doublons : le recto d'une carte,
/// le texte et les trous d'un texte à trous, le titre d'une fiche.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) struct Key(Format, String);

impl Key {
    /// Carte recto-verso ou fiche déjà enregistrée, par son recto ou son titre.
    pub(crate) fn titled(format: Format, front: &str) -> Self {
        Self(format, name_key(front))
    }

    /// La place de chaque trou compte : « [x] et x » n'est pas « x et [x] ».
    pub(crate) fn cloze(segments: &[Segment]) -> Self {
        let marked = segments.iter().map(|segment| match segment {
            Segment::Text(text) => text.clone(),
            // Deux caractères à usage privé, absents d'un texte ordinaire.
            // Une espace au bord d'un trou compte comme si elle était à côté.
            Segment::Hidden(text) => {
                let inside = text.trim();
                let from = text.len() - text.trim_start().len();
                let (before, after) = (&text[..from], &text[from + inside.len()..]);
                format!("{before}\u{e000}{inside}\u{e001}{after}")
            }
        });
        Self(Format::Cloze, name_key(&marked.collect::<String>()))
    }
}

impl Proposal {
    pub fn format(&self) -> Format {
        match self {
            Self::Card { .. } => Format::Card,
            Self::Cloze { .. } => Format::Cloze,
            Self::Sheet(_) => Format::Sheet,
        }
    }

    pub(crate) fn key(&self) -> Key {
        match self {
            Self::Card { front, .. } => Key::titled(Format::Card, front),
            Self::Cloze { segments } => Key::cloze(segments),
            Self::Sheet(sheet) => Key::titled(Format::Sheet, &sheet.title),
        }
    }

    /// De quoi reconnaître une suggestion écartée, sans montrer ce que cache un trou.
    fn label(&self) -> Untrusted {
        let text = match self {
            Self::Card { front, .. } => spaced(front),
            Self::Cloze { segments } => {
                let shown = segments.iter().map(|segment| match segment {
                    Segment::Text(text) => text.as_str(),
                    Segment::Hidden(_) => "…",
                });
                spaced(&shown.collect::<String>())
            }
            Self::Sheet(sheet) => spaced(&sheet.title),
        };
        Untrusted::new(&cut(&text, MAX_LABEL_CHARS))
    }

    /// Les contrôles de la saisie manuelle.
    pub(crate) fn normalized(self) -> Result<Self, Invalid> {
        let content = match self {
            Self::Card { front, back } => Content::Card { front, back },
            Self::Cloze { segments } => Content::Cloze { segments },
            Self::Sheet(sheet) => {
                let sheet = sheet.normalized()?;
                writable(&sheet)?;
                return Ok(Self::Sheet(sheet));
            }
        };
        Ok(match content.normalized()? {
            Content::Card { front, back } => Self::Card { front, back },
            Content::Cloze { segments } => Self::Cloze { segments },
            Content::Sheet { .. } => return Err(Invalid::SupportKind),
        })
    }

    /// Correction de l'élève, gardée telle quelle même incomplète, si elle se relit.
    pub(crate) fn kept(&self) -> Result<String, Invalid> {
        if let Self::Sheet(sheet) = self {
            writable(sheet)?;
        }
        let encoded = self.encode();
        if encoded.len() > MAX_PROPOSAL_BYTES {
            return Err(Invalid::TranscriptTooLong);
        }
        match Self::decode(&encoded) {
            Some(_) => Ok(encoded),
            None => Err(Invalid::SheetBlock),
        }
    }

    pub(crate) fn encode(&self) -> String {
        let format = self.format().code();
        match self {
            Self::Card { front, back } => json!({"format": format, "front": front, "back": back}),
            Self::Cloze { segments } => {
                let segments: Vec<Value> = (segments.iter())
                    .map(|segment| match segment {
                        Segment::Text(text) => json!([text, false]),
                        Segment::Hidden(text) => json!([text, true]),
                    })
                    .collect();
                json!({"format": format, "segments": segments})
            }
            Self::Sheet(sheet) => json!({"format": format, "sheet": sheet.encode()}),
        }
        .to_string()
    }

    pub(crate) fn decode(raw: &str) -> Option<Self> {
        let value: Value = serde_json::from_str(raw).ok()?;
        let text = |name: &str| Some(value.get(name)?.as_str()?.to_owned());
        Some(match Format::from_code(&text("format")?)? {
            Format::Card => Self::Card {
                front: text("front")?,
                back: text("back")?,
            },
            Format::Cloze => Self::Cloze {
                segments: (value.get("segments")?.as_array()?.iter())
                    .map(|segment| {
                        let text = segment.get(0)?.as_str()?.to_owned();
                        Some(if segment.get(1)?.as_bool()? {
                            Segment::Hidden(text)
                        } else {
                            Segment::Text(text)
                        })
                    })
                    .collect::<Option<_>>()?,
            },
            Format::Sheet => {
                Self::Sheet(Sheet::decode_with(&text("sheet")?, &mut |_| None, &mut |_| None).ok()?)
            }
        })
    }

    /// Texte reçu, sans les caractères qui feraient lire autre chose.
    fn cleaned(self) -> Self {
        let clean = |text: String| Untrusted::new(&text).as_untrusted().to_owned();
        let spans = |spans: Vec<Span>| -> Vec<Span> {
            (spans.into_iter())
                .map(|span| Span {
                    text: clean(span.text),
                    ..span
                })
                .collect()
        };
        match self {
            Self::Card { front, back } => Self::Card {
                front: clean(front),
                back: clean(back),
            },
            Self::Cloze { segments } => Self::Cloze {
                segments: (segments.into_iter())
                    .map(|segment| match segment {
                        Segment::Text(text) => Segment::Text(clean(text)),
                        Segment::Hidden(text) => Segment::Hidden(clean(text)),
                    })
                    .collect(),
            },
            Self::Sheet(sheet) => Self::Sheet(Sheet {
                title: clean(sheet.title),
                blocks: (sheet.blocks.into_iter())
                    .map(|block| match block {
                        Block::Heading { level, text } => Block::Heading {
                            level,
                            text: spans(text),
                        },
                        Block::Text(text) => Block::Text(spans(text)),
                        Block::Definition { term, text } => Block::Definition {
                            term: spans(term),
                            text: spans(text),
                        },
                        Block::Example(text) => Block::Example(spans(text)),
                        Block::Pictogram { name, label } => Block::Pictogram {
                            name,
                            label: clean(label),
                        },
                        // Refusés ensuite.
                        other => other,
                    })
                    .collect(),
            }),
        }
    }
}

/// Ni image ni bloc inconnu dans un brouillon.
fn writable(sheet: &Sheet) -> Result<(), Invalid> {
    let foreign = |block: &Block| {
        matches!(
            block,
            Block::Illustration(_) | Block::Schema(_) | Block::Unknown(_)
        )
    };
    if sheet.blocks.iter().any(foreign) {
        return Err(Invalid::SheetImage);
    }
    Ok(())
}

/// Suggestion reçue d'une analyse. Jamais crue sur parole : l'appelant la contrôle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposed {
    pub proposal: Proposal,
    /// Rang du passage dans la demande, depuis 0.
    pub excerpt: usize,
    /// Ce qui, dans ce passage, justifie la suggestion, mot pour mot.
    pub quote: Untrusted,
    /// Rang dans les notions de la demande, depuis 0.
    pub notion: Option<usize>,
}

/// Ce qui ressemble déjà à une suggestion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Twin {
    /// Support de la même matière.
    Support(SupportId),
    /// Suggestion précédente du même brouillon.
    Suggestion(SuggestionId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    pub id: SuggestionId,
    pub proposal: Proposal,
    /// Rang de son passage dans la sélection.
    pub excerpt: usize,
    /// Extrait exact de ce passage.
    pub quote: Untrusted,
    /// Sans notion, le support est relié au cours.
    pub notion: Option<NotionId>,
    /// Corrigée par l'élève.
    pub edited: bool,
    /// Support créé. La suggestion ne change plus.
    pub support: Option<SupportId>,
    /// À montrer avant de valider. Absent d'une suggestion validée.
    pub twin: Option<Twin>,
}

/// Pourquoi une suggestion reçue n'est pas dans le brouillon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reason {
    /// Le brouillon est plein.
    Limit,
    /// Semblable à une autre suggestion du brouillon.
    Duplicate,
    /// Semblable à un support de la matière.
    Existing(SupportId),
    /// Son extrait n'est pas dans le passage choisi.
    Unsourced,
    /// D'un format que l'élève n'a pas demandé.
    Format,
    /// Incomplète ou inutilisable.
    Incomplete,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dropped {
    pub reason: Reason,
    /// Début du recto, du texte ou du titre.
    pub label: Untrusted,
}

/// État du brouillon tel que l'élève l'a vu, à joindre à l'action suivante.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub(crate) version: i64,
    pub(crate) outdated: bool,
}

/// Brouillon enregistré.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupportDraft {
    pub id: SupportDraftId,
    pub seen: Seen,
    pub created_utc: i64,
    pub updated_utc: i64,
    pub selection: Selection,
    /// Un passage n'est plus dans sa source, ou une notion choisie, ou reliée à une
    /// suggestion en attente, n'existe plus. Rien ne
    /// part plus à l'analyse ; les suggestions déjà là restent, à revérifier.
    pub outdated: bool,
    pub suggestions: Vec<Suggestion>,
    /// Ce que la dernière réponse proposait et qui n'a pas été gardé, dans l'ordre.
    pub dropped: Vec<Dropped>,
}

/// La réponse ne cite que des passages et des notions envoyés, dans les bornes. Sinon
/// elle est refusée en entier.
pub(crate) fn plausible(proposed: &[Proposed], excerpts: usize, notions: usize) -> bool {
    let bytes = |one: &Proposed| match &one.proposal {
        // Comptée sans être encodée : ses images sont refusées ensuite.
        Proposal::Sheet(sheet) => sheet.plain().len() + sheet.title.len(),
        other => other.encode().len(),
    } + one.quote.as_untrusted().len();
    (1..=MAX_PROPOSED).contains(&proposed.len())
        && proposed.iter().map(bytes).sum::<usize>() <= MAX_TEXT_BYTES
        && (proposed.iter())
            .all(|one| one.excerpt < excerpts && one.notion.is_none_or(|notion| notion < notions))
}

/// Trie une réponse plausible : ce qui entre au brouillon, et ce qui est écarté avec sa
/// raison. `known` sont les supports de la matière, `drafted` les suggestions déjà là.
pub(crate) fn sort(
    proposed: Vec<Proposed>,
    selection: &Selection,
    known: &[(Key, SupportId)],
    drafted: &[Suggestion],
) -> (Vec<Proposed>, Vec<Dropped>) {
    let mut taken: HashSet<Key> = drafted.iter().map(|one| one.proposal.key()).collect();
    let mut room = MAX_SUGGESTIONS.saturating_sub(drafted.len());
    let (mut kept, mut dropped) = (Vec::new(), Vec::new());
    for one in proposed {
        let proposal = one.proposal.cleaned();
        let label = proposal.label();
        let quote = spaced(one.quote.as_untrusted());
        let sourced = !one.quote.is_blank()
            && (selection.excerpts.get(one.excerpt)).is_some_and(|from| {
                let from = spaced(from.text.as_untrusted());
                from == quote || (quote.chars().count() >= MIN_QUOTE_CHARS && from.contains(&quote))
            });
        let checked = if !selection.formats.contains(&proposal.format()) {
            Err(Reason::Format)
        } else if !sourced {
            Err(Reason::Unsourced)
        } else {
            (proposal.normalized().ok())
                .filter(|proposal| proposal.kept().is_ok())
                .ok_or(Reason::Incomplete)
        };
        let checked = checked.and_then(|proposal| {
            let key = proposal.key();
            if let Some((_, id)) = known.iter().find(|(other, _)| *other == key) {
                Err(Reason::Existing(id.clone()))
            } else if taken.contains(&key) {
                Err(Reason::Duplicate)
            } else if room == 0 {
                Err(Reason::Limit)
            } else {
                taken.insert(key);
                room -= 1;
                Ok(proposal)
            }
        });
        match checked {
            Ok(proposal) => kept.push(Proposed { proposal, ..one }),
            Err(reason) => dropped.push(Dropped { reason, label }),
        }
    }
    (kept, dropped)
}

/// Note sur chaque suggestion en attente ce qui lui ressemble déjà.
pub(crate) fn mark_twins(suggestions: &mut [Suggestion], known: &[(Key, SupportId)]) {
    let mut before: Vec<(Key, SuggestionId)> = Vec::new();
    for one in suggestions {
        let key = one.proposal.key();
        if one.support.is_none() {
            let support = known.iter().find(|(other, _)| *other == key);
            let earlier = before.iter().find(|(other, _)| *other == key);
            one.twin = support
                .map(|(_, id)| Twin::Support(id.clone()))
                .or_else(|| earlier.map(|(_, id)| Twin::Suggestion(id.clone())));
        }
        before.push((key, one.id.clone()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cloze(parts: &[(&str, bool)]) -> Proposal {
        let segments = (parts.iter())
            .map(|(text, hidden)| match hidden {
                true => Segment::Hidden((*text).into()),
                false => Segment::Text((*text).into()),
            })
            .collect();
        Proposal::Cloze { segments }
    }

    #[test]
    fn a_proposal_is_read_back_even_incomplete() {
        let empty = Sheet {
            title: String::new(),
            blocks: Vec::new(),
        };
        for proposal in [
            Proposal::Card {
                front: " r\n".into(),
                back: String::new(),
            },
            cloze(&[("a ", false), ("b", true)]),
            cloze(&[]),
            Proposal::Sheet(empty),
            Proposal::Sheet(Sheet::from_plain("T", "C")),
        ] {
            let kept = proposal.kept().unwrap();
            assert_eq!(Proposal::decode(&kept).as_ref(), Some(&proposal));
        }
        assert_eq!(Proposal::decode(r#"{"format":"quiz"}"#), None);
    }

    #[test]
    fn duplicates_ignore_case_and_spaces_but_not_the_hidden_part() {
        let card = |front: &str| Proposal::Card {
            front: front.into(),
            back: "x".into(),
        };
        assert!(card("Une  suite ?").key() == card("une suite ?").key());
        assert!(card("2+2").key() != card("2-2").key());
        let first = cloze(&[("La ", false), ("raison", true), (" r", false)]);
        let other = cloze(&[("La raison ", false), ("r", true)]);
        assert!(first.key() != other.key());
        let before = cloze(&[("x", true), (" et x", false)]);
        let after = cloze(&[("x et ", false), ("x", true)]);
        assert!(before.key() != after.key());
        let tight = cloze(&[("La ", false), ("raison", true), (" est x", false)]);
        let loose = cloze(&[("La", false), (" raison ", true), ("est x", false)]);
        assert!(tight.key() == loose.key());
        assert!(card("Titre").key() != Proposal::Sheet(Sheet::from_plain("Titre", "x")).key());
    }

    #[test]
    fn a_label_never_shows_a_hidden_part_nor_debug_a_text() {
        let hidden = cloze(&[("Le mot ", false), ("ZZSECRET", true)]);
        assert_eq!(hidden.label().as_untrusted(), "Le mot …");
        assert!(!format!("{hidden:?}").contains("mot"));
    }
}
