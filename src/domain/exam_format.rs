//! Format habituel d'un contrôle : ce que montrent les exemples choisis par l'élève, ce
//! qu'il en dit, et ce que Memora suppose faute de mieux.
//!
//! La lecture se fait sur l'appareil, par des règles fixes. Chaque observation garde les
//! documents d'où elle vient. Rien ici ne dit ce que sera le prochain contrôle.
use super::{
    document::{DocumentId, Untrusted},
    exam::Scale,
    profile::Invalid,
};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

/// Bornes provisoires (docs/decisions.md).
pub const MAX_EXAMPLES: usize = 10;
pub const MAX_ASKED: usize = 30;
pub const MAX_MINUTES: u32 = 300;
/// À montrer avec tout format et tout sujet.
pub const DISCLAIMER: &str = "Sujet d'entraînement : il ne prédit pas le vrai contrôle.";
/// À montrer quand aucun exemple n'a rien appris ([`Format::is_generic`]).
pub const GENERIC: &str = "Format générique : aucun exemple ne le confirme.";

/// À montrer quand les exemples laissent une part à supposer.
const PARTIAL: &str = "Format en partie supposé : les exemples ne montrent pas tout.";

/// Format supposé sans exemple ni indication.
const USUAL_KINDS: [QuestionKind; 2] = [QuestionKind::Recall, QuestionKind::Exercise];
const USUAL_QUESTIONS: usize = 6;
const USUAL_TOTAL: u32 = 2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuestionKind {
    /// Choix multiple.
    Choice,
    TrueFalse,
    /// Question de cours.
    Recall,
    /// Calcul, démonstration ou application.
    Exercise,
    /// Réponse rédigée.
    Essay,
}

impl QuestionKind {
    pub const ALL: [Self; 5] = [
        Self::Choice,
        Self::TrueFalse,
        Self::Recall,
        Self::Exercise,
        Self::Essay,
    ];

    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Choice => "choice",
            Self::TrueFalse => "true-false",
            Self::Recall => "recall",
            Self::Exercise => "exercise",
            Self::Essay => "essay",
        }
    }
}

/// Ce que l'élève sait des contrôles de son professeur. Des choix et des nombres
/// seulement : aucun nom ne peut s'y glisser.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hints {
    pub kinds: Vec<QuestionKind>,
    pub questions: Option<usize>,
    pub total: Option<Scale>,
    pub minutes: Option<u32>,
}

impl Hints {
    pub fn normalized(mut self) -> Result<Self, Invalid> {
        self.kinds = (QuestionKind::ALL.into_iter())
            .filter(|kind| self.kinds.contains(kind))
            .collect();
        let asked = self.questions.is_none_or(|n| (1..=MAX_ASKED).contains(&n));
        let lasts = self.minutes.is_none_or(|m| (1..=MAX_MINUTES).contains(&m));
        if asked && lasts {
            Ok(self)
        } else {
            Err(Invalid::MockSettings)
        }
    }
}

/// Ce qu'un exemple montre. Rien n'y est supposé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sample {
    pub document: DocumentId,
    pub kinds: Vec<QuestionKind>,
    pub questions: Option<usize>,
    pub total: Option<Scale>,
    pub minutes: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    /// Vu dans ces exemples. Un document supprimé depuis peut encore y être cité.
    Observed(Vec<DocumentId>),
    /// Dit par l'élève.
    Declared,
    /// Ni vu ni dit : une hypothèse, à montrer comme telle.
    Supposed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Feature<T> {
    pub value: T,
    pub origin: Origin,
}

/// À demander à l'élève, faute d'exemple qui le montre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    Kinds,
    Questions,
    Total,
    Minutes,
}

/// Valeurs de la plus fréquente à la moins fréquente. La première est retenue ; pour les
/// types de questions, toutes le sont.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Format {
    /// Exemples lus. Une fréquence se compte sur leur nombre.
    pub examples: Vec<DocumentId>,
    /// Exemples dont le texte n'est pas relu, ou plus à jour : ils ne comptent pas.
    pub unread: Vec<DocumentId>,
    pub kinds: Vec<Feature<QuestionKind>>,
    pub questions: Vec<Feature<usize>>,
    pub total: Vec<Feature<Scale>>,
    /// Vide si la durée est inconnue : elle n'est pas supposée.
    pub minutes: Vec<Feature<u32>>,
}

impl Format {
    /// Une observation l'emporte sur ce que dit l'élève, qui l'emporte sur l'hypothèse.
    pub(crate) fn new(samples: &[Sample], unread: Vec<DocumentId>, hints: &Hints) -> Self {
        let usual = |known: &[QuestionKind]| match known {
            [] => (USUAL_KINDS.to_vec(), Origin::Supposed),
            known => (known.to_vec(), Origin::Declared),
        };
        let one = |hint: Option<_>, usual| match hint {
            Some(value) => (vec![value], Origin::Declared),
            None => (vec![usual], Origin::Supposed),
        };
        let total = Scale::from_hundredths(USUAL_TOTAL).expect("barème valide");
        Self {
            examples: samples.iter().map(|s| s.document.clone()).collect(),
            unread,
            kinds: features(samples, |s| s.kinds.clone(), usual(&hints.kinds)),
            questions: features(
                samples,
                |s| s.questions.into_iter().collect(),
                one(hints.questions, USUAL_QUESTIONS),
            ),
            total: features(
                samples,
                |s| s.total.into_iter().collect(),
                match hints.total {
                    Some(total) => (vec![total], Origin::Declared),
                    None => (vec![total], Origin::Supposed),
                },
            ),
            minutes: features(
                samples,
                |s| s.minutes.into_iter().collect(),
                (hints.minutes.into_iter().collect(), Origin::Declared),
            ),
        }
    }

    /// Aucun exemple n'a rien montré.
    pub fn is_generic(&self) -> bool {
        let seen = |origin: &Origin| matches!(origin, Origin::Observed(_));
        !(self.kinds.iter().any(|f| seen(&f.origin))
            || self.questions.iter().any(|f| seen(&f.origin))
            || self.total.iter().any(|f| seen(&f.origin))
            || self.minutes.iter().any(|f| seen(&f.origin)))
    }

    /// À montrer avec le format et sur le sujet. `None` si rien n'est supposé.
    pub fn notice(&self) -> Option<&'static str> {
        let guessed = |ask: &Ask| *ask != Ask::Minutes;
        if self.is_generic() {
            Some(GENERIC)
        } else {
            // Une durée inconnue n'est pas supposée : elle manque.
            self.asks().iter().any(guessed).then_some(PARTIAL)
        }
    }

    /// Ce que ni un exemple ni l'élève ne disent encore.
    pub fn asks(&self) -> Vec<Ask> {
        let supposed = |origin: Option<&Origin>| origin.is_none_or(|o| *o == Origin::Supposed);
        [
            (self.kinds.first().map(|f| &f.origin), Ask::Kinds),
            (self.questions.first().map(|f| &f.origin), Ask::Questions),
            (self.total.first().map(|f| &f.origin), Ask::Total),
            (self.minutes.first().map(|f| &f.origin), Ask::Minutes),
        ]
        .into_iter()
        .filter_map(|(origin, ask)| supposed(origin).then_some(ask))
        .collect()
    }

    /// « Vu dans 3 exemples sur 4 ». `None` si ce n'est pas une observation.
    pub fn frequency<T>(&self, feature: &Feature<T>) -> Option<(usize, usize)> {
        match &feature.origin {
            Origin::Observed(sources) => Some((sources.len(), self.examples.len())),
            _ => None,
        }
    }
}

fn features<T: PartialEq>(
    samples: &[Sample],
    read: impl Fn(&Sample) -> Vec<T>,
    otherwise: (Vec<T>, Origin),
) -> Vec<Feature<T>> {
    let mut found: Vec<(T, Vec<DocumentId>)> = Vec::new();
    for sample in samples {
        for value in read(sample) {
            let source = sample.document.clone();
            match found.iter_mut().find(|(known, _)| *known == value) {
                Some((_, sources)) => sources.push(source),
                None => found.push((value, vec![source])),
            }
        }
    }
    if found.is_empty() {
        let (values, origin) = otherwise;
        return (values.into_iter())
            .map(|value| Feature {
                value,
                origin: origin.clone(),
            })
            .collect();
    }
    // Tri stable : à égalité, l'exemple ajouté en dernier passe devant.
    found.sort_by_key(|(_, sources)| std::cmp::Reverse(sources.len()));
    (found.into_iter())
        .map(|(value, sources)| Feature {
            value,
            origin: Origin::Observed(sources),
        })
        .collect()
}

/// Minuscules sans accents.
pub(crate) fn plain(text: &str) -> String {
    let bare: String = text.nfd().filter(|c| !is_combining_mark(*c)).collect();
    bare.to_lowercase()
}

/// Suite de mots et de nombres, sans rien d'autre.
pub(crate) fn words(text: &str) -> Vec<String> {
    (plain(text).split(|c: char| !c.is_alphanumeric()))
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Mots, nombres et signes. Seule la ponctuation d'une phrase est ignorée.
pub(crate) fn terms(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let (mut joined, mut grouped) = (false, false);
    let chars: Vec<char> = text.nfd().collect();
    let digits = |from: usize| {
        (chars[from.min(chars.len())..].iter())
            .take(4)
            .take_while(|c| c.is_ascii_digit())
            .count()
    };
    let space = |c: &char| matches!(c, ' ' | '\u{a0}' | '\u{2009}' | '\u{202f}');
    let mut next = 0;
    while let Some(&c) = chars.get(next) {
        let at = next;
        next += 1;
        // La barre de « ≠ » se décompose comme un accent : elle change pourtant le sens.
        if is_combining_mark(c) && c != '\u{338}' {
            continue;
        }
        if c.is_alphanumeric() {
            if !joined {
                found.push(String::new());
                grouped = false;
            }
            found.last_mut().expect("terme").extend(c.to_lowercase());
            joined = true;
            continue;
        }
        // Un nombre décimal reste d'un seul tenant, à la virgule comme au point.
        let number = |term: &String| term.chars().all(|c| c.is_ascii_digit());
        if joined
            && matches!(c, ',' | '.')
            && digits(at + 1) > 0
            && found.last().is_some_and(number)
        {
            found.last_mut().expect("terme").push('.');
            continue;
        }
        // « 10 000 » aussi, quelles que soient les espaces.
        let thousands =
            |term: &String| term.len() <= 15 && number(term) && (grouped || term.len() <= 3);
        if joined && space(&c) && found.last().is_some_and(thousands) {
            let gap = chars[at..].iter().take_while(|c| space(c)).count();
            if digits(at + gap) == 3 {
                grouped = true;
                next = at + gap;
                continue;
            }
        }
        joined = false;
        let sign = match c {
            '−' | '–' | '—' | '‐' | '‑' => '-',
            '·' | '⋅' | '*' => '×',
            '∕' | '⁄' => '/',
            c if c.is_whitespace() || ".,;:!?…'’‘\"“”«»_`".contains(c) => continue,
            other => other,
        };
        found.push(sign.to_string());
    }
    found
}

/// Mots d'un en-tête de contrôle, sans accents.
const PAPERS: [&str; 9] = [
    "epreuve",
    "controle",
    "devoir",
    "interrogation",
    "evaluation",
    "examen",
    "test",
    "ds",
    "dm",
];

#[derive(Debug, PartialEq)]
enum Token {
    /// Au centième.
    Number(u32),
    Word(String),
    Sign(char),
}

fn tokens(line: &str) -> Vec<Token> {
    let chars: Vec<char> = line.chars().collect();
    let digit = |at: usize| chars.get(at).is_some_and(char::is_ascii_digit);
    let mut found = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        let start = at;
        if digit(at) {
            while digit(at) || (matches!(chars.get(at), Some(',' | '.')) && digit(at + 1)) {
                at += 1;
            }
            let raw: String = chars[start..at].iter().collect();
            let raw = raw.replace(',', ".");
            let number = super::marked_copy::hundredths(&raw);
            found.push(number.map_or(Token::Sign('?'), Token::Number));
        } else if chars[at].is_alphabetic() {
            while chars.get(at).is_some_and(|c| c.is_alphabetic()) {
                at += 1;
            }
            found.push(Token::Word(chars[start..at].iter().collect()));
        } else {
            if !chars[at].is_whitespace() {
                found.push(Token::Sign(chars[at]));
            }
            at += 1;
        }
    }
    found
}

fn is_word(token: Option<&Token>, known: &[&str]) -> bool {
    matches!(token, Some(Token::Word(word)) if known.contains(&word.as_str()))
}

fn has(line: &[Token], known: &[&str]) -> bool {
    line.iter().any(|token| is_word(Some(token), known))
}

/// Points portés par une ligne. `spaced` : une barre y suit une espace, comme dans
/// « Exercice 1 /5 », et non dans « Exercice 1/2 ».
/// « (4 points) », « …/5 » ou « note sur 20 ». Ni une fraction, ni une date, ni « placer
/// 3 points ».
fn marks(line: &[Token], spaced: bool) -> Vec<u32> {
    let mut found = Vec::new();
    for (at, token) in line.iter().enumerate() {
        let Token::Number(number) = token else {
            continue;
        };
        let before = |back: usize| at.checked_sub(back).and_then(|at| line.get(at));
        let units = is_word(line.get(at + 1), &["point", "points", "pt", "pts"])
            && !matches!(line.get(at + 2), Some(Token::Word(_)))
            && match before(1) {
                None | Some(Token::Sign(_)) => true,
                word => is_word(word, &["sur"]),
            };
        let blank = |token: Option<&Token>| match token {
            None => true,
            // « …/20 », « : /20 », jamais « x²/2 ».
            Some(Token::Sign(sign)) => "….:_-–—([|".contains(*sign),
            Some(Token::Word(_)) => is_word(token, &["note", "total", "bareme"]),
            Some(Token::Number(_)) => false,
        };
        let colon = Some(&Token::Sign(':'));
        // « ( )/20 » et « Note : 14/20 ».
        let filled = match before(2) {
            Some(Token::Sign(')')) => before(3) == Some(&Token::Sign('(')),
            Some(Token::Number(_)) => before(3) == colon && is_word(before(4), &["note", "total"]),
            _ => false,
        };
        // « Contrôle de maths /20 » et « Exercice 1 /5 », en fin de ligne.
        let closing = line.len() == at + 1
            && match before(2) {
                Some(Token::Word(word)) => word.len() > 1 && has(line, &PAPERS),
                Some(Token::Number(_)) => {
                    spaced && at == 3 && is_word(line.first(), &["exercice", "ex", "question"])
                }
                _ => false,
            };
        let slash = before(1) == Some(&Token::Sign('/'))
            && (blank(before(2)) || filled || closing)
            && line.get(at + 1) != Some(&Token::Sign('/'));
        let on = is_word(before(1), &["sur"])
            && is_word(before(2), &["note", "notee", "total", "bareme"]);
        if units || slash || on {
            found.push(*number);
        }
    }
    found
}

/// La ligne donne le total ou la note : « Total : 20 », « notée sur 20 », jamais « on note
/// x la longueur AB ». Une fois les questions commencées, seulement si elle s'ouvre ainsi.
fn labels_total(line: &[Token], started: bool) -> bool {
    let known = ["total", "bareme", "note", "notee"];
    let opens = is_word(line.first(), &known)
        && match line.get(1) {
            Some(Token::Word(word)) => ["sur", "finale", "globale"].contains(&word.as_str()),
            _ => true,
        };
    let within = line.iter().enumerate().any(|(at, token)| {
        let on = at > 0 && is_word(line.get(at - 1), &["on"]);
        is_word(Some(token), &known) && !on
    });
    // « Chaque exercice est noté sur 10 » ne donne pas le total.
    let whole = !has(line, &["chaque", "exercice", "question"]);
    opens || (!started && within && whole)
}

/// La ligne donne la durée de l'épreuve, et non celle d'un trajet.
fn labels_time(line: &[Token]) -> bool {
    line.iter().enumerate().any(|(at, token)| {
        is_word(Some(token), &["duree", "temps"])
            && match line.get(at + 1) {
                Some(Token::Word(word)) => {
                    ["conseill", "imparti", "allou", "total", "maxim", "prevu"]
                        .iter()
                        .any(|start| word.starts_with(start))
                        || has(line, &PAPERS)
                }
                next => next.is_some(),
            }
    })
}

/// Durée en minutes : « 1 h 30 », « 2 heures », « 55 min ».
fn minutes(line: &[Token]) -> Option<u32> {
    line.iter().enumerate().find_map(|(at, token)| {
        let Token::Number(number) = token else {
            return None;
        };
        let after = |ahead: usize| line.get(at + ahead);
        let found = if is_word(after(1), &["h", "heure", "heures"]) {
            let rest = match after(2) {
                Some(Token::Number(rest)) if rest % 100 == 0 && *rest < 6000 => rest / 100,
                _ => 0,
            };
            number.checked_mul(60)? / 100 + rest
        } else if is_word(after(1), &["min", "mn", "minute", "minutes"]) {
            number / 100
        } else {
            return None;
        };
        (5..=MAX_MINUTES).contains(&found).then_some(found)
    })
}

/// Début d'une question ou d'un exercice numéroté.
#[derive(Clone, Copy, PartialEq)]
enum Start {
    Exercise,
    Part,
    Question,
    Number,
}

fn start(line: &[Token]) -> Option<Start> {
    let numbered =
        |token: Option<&Token>| matches!(token, Some(Token::Number(n)) if n % 100 == 0 && *n > 0);
    for (names, start) in [
        (&["exercice", "ex"][..], Start::Exercise),
        (&["partie"], Start::Part),
    ] {
        if is_word(line.first(), names) && line.len() > 1 {
            return Some(start);
        }
    }
    if is_word(line.first(), &["question", "q"]) && numbered(line.get(1)) {
        return Some(Start::Question);
    }
    let closed = matches!(line.get(1), Some(Token::Sign('.' | ')' | '°' | '-')));
    // « 15-12-2026 », « 15-12 Contrôle » et « 2025-2026 » sont des dates, « 1- 2x + 3 » non.
    let dash = Some(&Token::Sign('-'));
    let number = |at: usize| matches!(line.get(at), Some(Token::Number(_)));
    let dated = line.get(1) == dash
        && number(2)
        && (line.len() == 3 || (line.get(3) == dash && number(4)) || is_word(line.get(3), &PAPERS));
    // Un nombre à quatre chiffres est une année.
    let small = matches!(line.first(), Some(Token::Number(n)) if *n < 100_000);
    (numbered(line.first()) && small && closed && !dated).then_some(Start::Number)
}

/// « a) » ou « b. ».
fn is_part(line: &[Token]) -> bool {
    matches!(line.first(), Some(Token::Word(word)) if word.len() == 1)
        && matches!(line.get(1), Some(Token::Sign(')' | '.')))
}

/// La ligne d'une question commence par sa première partie : « 1. a) », « Question 1 : a) ».
fn opens_part(line: &[Token]) -> bool {
    let number = line
        .iter()
        .position(|token| matches!(token, Token::Number(_)));
    // « Partie A. » : la lettre est ici le numéro.
    let after = number.map_or(2, |at| at + 1).min(line.len());
    let rest = &line[after..];
    let signs = rest
        .iter()
        .take_while(|token| matches!(token, Token::Sign(_)));
    is_part(&rest[signs.count()..])
}

/// Une question, un exercice ou une partie, et les points qu'il porte.
struct Block {
    start: Start,
    points: Option<u32>,
    /// Points lus sur une ligne qui suit son début.
    below: bool,
}

/// Somme des points d'un même niveau, le plus large qui en porte. `None` s'il en manque à
/// l'un de ses éléments, ou si une partie du contrôle n'a rien à ce niveau.
fn summed(blocks: &[Block]) -> Option<u32> {
    // Des exercices peuvent former une partie, ou l'inverse : la première venue est la plus
    // large.
    let first = |start| blocks.iter().position(|block| block.start == start);
    let parted = matches!((first(Start::Part), first(Start::Exercise)),
        (Some(part), Some(exercise)) if part < exercise);
    // Une partie qui porte des points, puis un exercice : dedans ou à côté, rien ne le dit.
    if parted && (blocks.iter()).any(|b| b.start == Start::Part && b.points.is_some()) {
        return None;
    }
    let rank = |block: &Block| match block.start {
        Start::Exercise => u8::from(parted),
        Start::Part => u8::from(!parted),
        Start::Question => 2,
        Start::Number => 3,
    };
    let level = (blocks.iter().filter(|block| block.points.is_some()))
        .map(rank)
        .min()?;
    let covered = blocks.iter().enumerate().all(|(at, block)| {
        rank(block) >= level
            || (blocks[at + 1..].iter())
                .take_while(|next| rank(next) > rank(block))
                .any(|next| rank(next) == level)
    });
    let same: Vec<_> = blocks.iter().filter(|block| rank(block) == level).collect();
    if !covered || same.len() < 2 {
        return None;
    }
    (same.iter()).try_fold(0_u32, |sum, block| sum.checked_add(block.points?))
}

const HABITS: [(QuestionKind, &[&str]); 5] = [
    (
        QuestionKind::Choice,
        &[
            "qcm",
            "choix multiple",
            "coche",
            "bonne reponse",
            "bonnes reponses",
        ],
    ),
    (QuestionKind::TrueFalse, &["vrai ou faux", "vrai faux"]),
    (
        QuestionKind::Recall,
        &["defini", "cite", "citer", "rappel", "enonce", "nomme"],
    ),
    (
        QuestionKind::Exercise,
        &[
            "calcul", "resou", "determin", "demontr", "montre", "simplifi", "factoris", "construi",
            "trace",
        ],
    ),
    (
        QuestionKind::Essay,
        &[
            "redige",
            "dissertation",
            "developpement construit",
            "argument",
            "commente",
        ],
    ),
];

impl Sample {
    /// Lit un exemple relu par l'élève. Un nombre ou un type qui ne se reconnaît pas
    /// manque, plutôt que d'être deviné.
    pub(crate) fn read(document: DocumentId, texts: &[Untrusted]) -> Self {
        let mut blocks: Vec<Block> = Vec::new();
        let (mut heads, mut labelled, mut loose) = (Vec::new(), Vec::new(), Vec::new());
        let mut unclear = false;
        let mut headed = 0;
        let mut maybe = Vec::new();
        let mut lasts = None;
        let mut prose = String::from(" ");
        for line in texts.iter().flat_map(|text| text.as_untrusted().lines()) {
            let line = plain(line);
            for word in words(&line) {
                // « Calculatrice autorisée » n'est pas une question.
                if !word.starts_with("calculatrice") {
                    prose.push_str(&word);
                    prose.push(' ');
                }
            }
            let spaced = line.contains(" /");
            let line = tokens(&line);
            let begins = start(&line);
            let started = begins.is_some() || !blocks.is_empty();
            if lasts.is_none() && !started && labels_time(&line) {
                lasts = minutes(&line);
            }
            let notation = (line.windows(2))
                .any(|pair| is_word(pair.first(), &["on"]) && is_word(pair.get(1), &["note"]));
            let found = marks(&line, spaced);
            if begins.is_none() && labels_total(&line, started) {
                headed += usize::from(!started && !found.is_empty());
                labelled.push(found);
            } else if !started {
                // « Présentation : 1 point » n'est pas le total. « On note M le milieu
                // (2 points) » est déjà une question.
                let bare = !line.iter().any(|token| matches!(token, Token::Word(_)));
                let large = found.iter().all(|n| *n >= 1000);
                if has(&line, &PAPERS) && !notation || bare {
                    heads.extend(found);
                } else if large && !notation && line.contains(&Token::Sign('/')) {
                    // « Nom : … /20 » ou « Mathématiques …/20 ». Mais aussi une compétence.
                    maybe.extend(found);
                } else {
                    loose.extend(found);
                }
            } else if is_word(line.first(), &["total", "bareme"]) {
                // « Total exercice 1 : 5 points » répète ce qui est déjà compté.
            } else if let Some(start) = begins {
                // Plusieurs nombres sur une ligne : lequel compte ne se sait pas.
                let points = match found[..] {
                    // « 1. a) (2 points) » ne donne que ceux de « a) ».
                    [points] if !opens_part(&line) => Some(points),
                    _ => None,
                };
                blocks.push(Block {
                    start,
                    points,
                    below: false,
                });
            } else if has(&line, &["bonus"]) {
                // Hors du total.
            } else if let (Some(block), [points]) = (blocks.last_mut(), &found[..]) {
                // Les points d'un énoncé long finissent souvent à la ligne. Ceux de « a) »
                // sont compris dans ceux de la question, ou lui manquent.
                if !is_part(&line) {
                    unclear |= block.below;
                    if block.points.is_none() {
                        block.points = Some(*points);
                        block.below = true;
                    }
                }
            } else {
                unclear |= !found.is_empty();
            }
        }
        let sum = summed(&blocks).filter(|_| !unclear);
        // Un total annoncé doit être seul, et couvrir les points des questions. Sinon la
        // ligne détaille un barème, ou ne parle que d'une partie : le total manque.
        labelled.retain(|found: &Vec<u32>| !found.is_empty());
        let labelled = labelled.concat();
        let certain = !labelled.is_empty() || !heads.is_empty();
        let told: Vec<u32> = match (labelled.is_empty(), heads.is_empty()) {
            (false, _) => labelled,
            (true, false) => heads,
            (true, true) => maybe,
        };
        let total = match told[..] {
            // Des points hors des questions, pour le soin par exemple, manquent à la somme.
            [] => sum.filter(|sum| loose.is_empty() || loose == [*sum]),
            // Une grille de compétences : la ligne sur 10 n'est pas le total.
            [one] if !certain && !loose.is_empty() => sum.filter(|sum| *sum == one),
            [one] => sum.is_none_or(|sum| one >= sum).then_some(one),
            // Répété : confirmé par la somme, ou rappel de l'en-tête.
            [one, ..] if told.iter().all(|other| *other == one) => {
                (sum.map_or(headed == 1, |sum| sum == one)).then_some(one)
            }
            _ => None,
        };
        let count = |kind| blocks.iter().filter(|block| block.start == kind).count();
        let questions = [Start::Question, Start::Number, Start::Exercise, Start::Part]
            .into_iter()
            .map(count)
            .find(|count| *count > 0);
        let shows = |habits: &[&str]| habits.iter().any(|h| prose.contains(&format!(" {h}")));
        Self {
            document,
            kinds: (HABITS.into_iter())
                .filter_map(|(kind, habits)| shows(habits).then_some(kind))
                .collect(),
            questions: questions.filter(|count| *count <= MAX_ASKED),
            total: total.and_then(|total| Scale::from_hundredths(total).ok()),
            minutes: lasts,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Sample {
        Sample::read(DocumentId::new("d"), &[Untrusted::new(text)])
    }

    fn scale(hundredths: u32) -> Option<Scale> {
        Scale::from_hundredths(hundredths).ok()
    }

    #[test]
    fn a_paper_shows_its_structure() {
        let found = read(
            "Contrôle no 3\nDurée : 1 h 30. Calculatrice interdite.\n\
             Exercice 1 (8 points)\n1. Définir une suite. (3 pts)\n2. Calculer u3. (5 pts)\n\
             Exercice 2 (12 points)\n1) Rédiger la conclusion.",
        );
        assert_eq!(found.questions, Some(3));
        assert_eq!((found.total, found.minutes), (scale(2000), Some(90)));
        let kinds = [
            QuestionKind::Recall,
            QuestionKind::Exercise,
            QuestionKind::Essay,
        ];
        assert_eq!(found.kinds, kinds);
    }

    #[test]
    fn a_total_is_read_not_guessed() {
        for (text, total) in [
            ("Note : …/20\n1. Citer 3/4 des pays", scale(2000)),
            (
                "Interrogation /10\n1. (4 points)\n2. (6 points)",
                scale(1000),
            ),
            ("1. Combien font 3/4 ?\n2. Le 12/01/2026", None),
            ("1. Seule question (4 points)", None),
            ("1. Un (2,5 pts)\n2. Deux (2,5 pts)", scale(500)),
            (
                "1. Placer 3 points non alignés. (2 pts)\n2. Tracer. (4 pts)",
                scale(600),
            ),
            (
                "Interrogation /20\nExercice 1\nOn note x la longueur AB. Exprimer l'aire. (2 points)",
                scale(2000),
            ),
            ("On note M le milieu. Placer M. (2 points)", None),
            ("1. Étudier f(x) = x²/2\n2. Étudier g(x) = x³/3", None),
            ("Note : 14/20\n1. Citer", scale(2000)),
            ("Contrôle (   )/20\n1. Citer", scale(2000)),
            (
                "1. Citer (2 pts)\n2. Tracer (2 pts)\nTotal : …/5",
                scale(500),
            ),
            ("1. Placer 3 points.\n2. Relier 2 points.", None),
            (
                "Barème : Exercice 1 (5 points), Exercice 2 (7 points)\n1. Citer",
                None,
            ),
            ("Barème : 6 pts / 8 pts / 6 pts\n1. Citer", None),
            (
                "Soin (2 points)\nExercice 1 (8 points)\nExercice 2 (10 points)",
                None,
            ),
            ("Présentation : 1 point\n1. Citer", None),
            (
                "Exercice 1\n1. Un (10 pts)\nTotal : 10 points\nExercice 2\n1. Deux (10 pts)\nTotal : 10 points",
                None,
            ),
            (
                "1. Un (5 pts)\nTotal exercice 1 : 5 points\n2. Deux (5 pts)",
                scale(1000),
            ),
            ("15-12-2026 Contrôle de maths /20\n1. Citer", scale(2000)),
            ("Exercice 1 /5\nExercice 2 /15", scale(2000)),
            (
                "Question 1 (4 points)\na) Un (2 points)\nb) Deux (2 points)\nQuestion 2 (6 points)",
                scale(1000),
            ),
            (
                "Note : …/20\n1. (10 points)\na) (4 pts)\nb) (6 pts)\n2. (10 points)",
                scale(2000),
            ),
            (
                "Exercice 1 (10 points)\nPartie A (4 points)\nPartie B (6 points)\nExercice 2 (10 points)",
                scale(2000),
            ),
            (
                "Exercice 1 (5 points)\nExercice 2 (5 points)\nExercice 3\n1. (4 pts)\n2. (6 pts)",
                None,
            ),
            (
                "Exercice 1\nPartie A (4 pts)\nPartie B (6 pts)\nExercice 2\n1. (10 pts)",
                None,
            ),
            (
                "Exercice 1 (5 pts)\nExercice 2 (8 pts)\nExercice 3 (7 points dont 2 de bonus)",
                None,
            ),
            ("1. a) (2 pts)\nb) (2 pts)\n2. (4 pts)", None),
            (
                "1. Lire le texte\npuis citer. (3 pts)\n2. Tracer. (4 pts)",
                scale(700),
            ),
            (
                "1. Lire. \nCiter. (3 pts)\nTracer. (2 pts)\n2. Dire. (4 pts)",
                None,
            ),
            ("Partie 1/2\nPartie 2/2", None),
            ("Restituer : /5\nRaisonner : /5\n1. Citer", None),
            ("Présentation : …/2\n1. Citer", None),
            ("Barème : 8/12\n1. Citer", None),
            ("Chaque exercice est noté sur 10\n1. Citer", None),
            (
                "1. Un (5 pts)\n2. Deux (5 pts)\nBonus (2 points)",
                scale(1000),
            ),
            (
                "Mathématiques – 20 points\nExercice 1 (8 points)\nExercice 2 (12 points)",
                scale(2000),
            ),
            ("2025-2026\nContrôle de maths /20\n1. Citer", scale(2000)),
            (
                "Question 1 : a) (2 pts)\nb) (2 pts)\nQuestion 2 (4 pts)",
                None,
            ),
            (
                "Question 1. a) (2 pts)\nb) (2 pts)\nQuestion 2 (4 pts)",
                None,
            ),
            ("Partie A. (4 points)\nPartie B. (6 points)", scale(1000)),
            ("Nom : ………… /20\n1. Citer", scale(2000)),
            ("Nom : Prénom : /10\n1. Citer", scale(1000)),
            ("Mathématiques 3e B …/20\n1. Citer", scale(2000)),
            ("Restituer : /10\nRaisonner : /10\n1. Citer", None),
            (
                "Note : …/10\nExercice 1 (4 pts)\nExercice 2 (6 pts)\nTotal : 10 points",
                scale(1000),
            ),
            ("Note : …/20\n1. Citer\nTotal : …/20", scale(2000)),
            ("1. Un\nTotal : 10 points\n2. Deux\nTotal : 10 points", None),
            (
                "Partie A (10 points)\nExercice 1 (4 pts)\nExercice 2 (6 pts)\nPartie B (10 points)",
                None,
            ),
            ("1. Un (5 pts)\n2. Deux\nBonus (2 points)", None),
            (
                "Partie A (5 points)\nPartie B (5 points)\nExercice (10 points)",
                None,
            ),
            (
                "Partie A\nExercice 1 (10 pts)\nPartie B\nExercice 2 (10 pts)",
                scale(2000),
            ),
            (
                "Compréhension : …/10\nExpression : …/5\nLangue : …/5\n1. Citer",
                None,
            ),
            ("Nom : … Prénom : … Présentation : …/1\n1. Citer", None),
            ("Nom : … Soin : /2\n1. Citer", None),
            ("Travail en classe : 2 points\n1. Citer", None),
            ("Rien de tout cela", None),
        ] {
            assert_eq!(read(text).total, total, "{text}");
        }
        for (text, minutes) in [
            ("Durée de l'épreuve : 55 min\n1. Citer", Some(55)),
            ("Temps conseillé : 1 h", Some(60)),
            ("2025-2026\nDurée : 1 h\n1. Citer", Some(60)),
            ("15-12-2026\nDurée : 1 h\n1. Citer", Some(60)),
            ("Le temps de parcours est de 45 min.", None),
            ("1. Citer\nDurée : 20 min", None),
        ] {
            assert_eq!(read(text).minutes, minutes, "{text}");
        }
        assert_eq!(
            read("1- 2x + 3 = 7\n2- 3x = 9\n3- 3 + 4 = ?").questions,
            Some(3)
        );
        for (text, questions) in [
            ("2025-2026\nContrôle\nDurée : 1 h\n1. Citer\n2. Calculer", 2),
            ("2025-2026 Contrôle de maths /20\n1. Citer", 1),
            ("15-12 Contrôle\n1. Citer", 1),
            ("1- Citer\n2- 3 + 4 = ?", 2),
        ] {
            assert_eq!(read(text).questions, Some(questions), "{text}");
        }
        // Au-delà de 30 questions, le nombre manque et la somme reste juste.
        let long: String = (1..=40).map(|n| format!("{n}. Citer (0,5 pt)\n")).collect();
        let long = read(&long);
        assert_eq!((long.questions, long.total), (None, scale(2000)));
        let none = read("Calculatrice autorisée");
        assert_eq!(
            (none.kinds, none.questions, none.minutes),
            (vec![], None, None)
        );
    }

    #[test]
    fn what_is_seen_said_and_supposed_stay_apart() {
        let sample = |id: &str, questions| Sample {
            document: DocumentId::new(id),
            kinds: vec![QuestionKind::Choice],
            questions: Some(questions),
            total: None,
            minutes: None,
        };
        let hints = Hints {
            total: scale(1000),
            questions: Some(9),
            ..Hints::default()
        };
        let samples = [sample("a", 4), sample("b", 5), sample("c", 5)];
        let found = Format::new(&samples, Vec::new(), &hints);
        assert!(!found.is_generic());
        assert_eq!(found.questions[0].value, 5);
        assert_eq!(found.frequency(&found.questions[0]), Some((2, 3)));
        let sources = [DocumentId::new("b"), DocumentId::new("c")];
        assert_eq!(found.questions[0].origin, Origin::Observed(sources.into()));
        assert_eq!(found.questions[1].value, 4);
        assert_eq!(found.total[0].origin, Origin::Declared);
        assert_eq!(found.asks(), [Ask::Minutes]);
        assert_eq!(found.notice(), None);
        let partial = Format::new(&samples, Vec::new(), &Hints::default());
        assert_eq!(partial.notice(), Some(PARTIAL));

        let generic = Format::new(&[], Vec::new(), &Hints::default());
        assert!(generic.is_generic());
        assert_eq!(generic.notice(), Some(GENERIC));
        assert_eq!(generic.kinds[0].origin, Origin::Supposed);
        assert_eq!(generic.frequency(&generic.kinds[0]), None);
        let all = [Ask::Kinds, Ask::Questions, Ask::Total, Ask::Minutes];
        assert_eq!(generic.asks(), all);
    }
}
