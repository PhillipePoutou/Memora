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
use chrono::{Datelike, NaiveDate};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

/// Bornes provisoires (docs/decisions.md).
pub const MAX_EXAMPLES: usize = 10;
pub const MAX_ASKED: usize = 30;
pub const MAX_MINUTES: u32 = 300;
/// À montrer avec tout format et tout sujet.
pub const DISCLAIMER: &str = "Sujet d'entraînement : il ne prédit pas le vrai contrôle.";
/// Mots de [`DISCLAIMER`] qui suffisent à reconnaître un sujet imprimé par Memora.
const PRINTED: &str = " ne predit pas le vrai controle ";
/// À montrer quand aucun exemple n'a rien appris ([`Format::is_generic`]).
pub const GENERIC: &str = "Format générique : aucun exemple ne le confirme.";

/// À montrer quand les exemples laissent une part à supposer.
const PARTIAL: &str = "Format en partie supposé : les exemples ne montrent pas tout.";
/// Le total en fait partie. Il vaut alors [`USUAL_TOTAL`].
const TOTAL_SUPPOSED: &str =
    "Format en partie supposé, dont le total de 20 points : rien ne le confirme.";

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

/// Année scolaire, nommée par l'année civile de sa rentrée. Elle commence le 1er août.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SchoolYear(i32);

impl SchoolYear {
    pub fn of(day: NaiveDate) -> Self {
        Self(day.year() - i32::from(day.month() < 8))
    }
    /// 2026 pour 2026-2027.
    pub fn start(self) -> i32 {
        self.0
    }
    pub(crate) fn stored(start: i32) -> Self {
        Self(start)
    }
}

/// De qui et de quand sont des contrôles. Un format ne mélange jamais deux enseignants ni
/// deux années, dans une matière d'un élève.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scope {
    /// Absent s'il n'est pas renseigné : c'est alors un enseignant à part, jamais supposé
    /// être un autre.
    pub teacher: Option<String>,
    pub year: SchoolYear,
}

impl Scope {
    /// Même année, et même nom sans tenir compte des accents, majuscules et signes.
    pub fn matches(&self, other: &Self) -> bool {
        let name = |scope: &Self| scope.teacher.as_deref().map(words).unwrap_or_default();
        self.year == other.year && name(self) == name(other)
    }
}

/// Ce qu'un exemple montre. Rien n'y est supposé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sample {
    pub document: DocumentId,
    pub kinds: Vec<QuestionKind>,
    pub questions: Option<usize>,
    /// Barème de l'évaluation d'une copie corrigée. Jamais lu dans le texte (#49).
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
    /// Absent d'un sujet préparé avant cette distinction (#49).
    pub scope: Option<Scope>,
    /// Exemples lus. Une fréquence se compte sur leur nombre.
    pub examples: Vec<DocumentId>,
    /// Exemples dont le texte n'est pas relu, ou plus à jour : ils ne comptent pas.
    pub unread: Vec<DocumentId>,
    /// Exemples de la matière rangés sous un autre enseignant ou une autre année : ils ne
    /// comptent pas ici. Au-delà de [`MAX_EXAMPLES`], les plus anciens choisis aussi.
    pub aside: Vec<DocumentId>,
    /// Exemples reconnus comme un sujet blanc de Memora : ils ne comptent jamais.
    pub generated: Vec<DocumentId>,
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
            scope: None,
            aside: Vec::new(),
            generated: Vec::new(),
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
            let asks = self.asks();
            if asks.contains(&Ask::Total) {
                return Some(TOTAL_SUPPOSED);
            }
            asks.iter().any(guessed).then_some(PARTIAL)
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

/// Le texte porte la phrase que Memora imprime sur ses sujets.
pub(crate) fn is_printed(text: &[String]) -> bool {
    format!(" {} ", text.join(" ")).contains(PRINTED)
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
const PAPERS: [&str; 10] = [
    "interro",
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

/// Mots d'une ligne qui ne peut porter que le total : nom, classe, matière. Avec tout autre
/// mot, « Rédaction …/10 » par exemple, elle peut n'être qu'une partie du contrôle.
const TITLES: [&str; 57] = [
    "nom",
    "prenom",
    "classe",
    "date",
    "eleve",
    "de",
    "du",
    "et",
    "la",
    "le",
    "les",
    "en",
    "points",
    "pts",
    "sur",
    "eme",
    "ere",
    "nde",
    "tle",
    "sixieme",
    "cinquieme",
    "quatrieme",
    "troisieme",
    "seconde",
    "premiere",
    "terminale",
    "mathematiques",
    "maths",
    "francais",
    "histoire",
    "geographie",
    "geo",
    "emc",
    "ses",
    "svt",
    "physique",
    "chimie",
    "sciences",
    "technologie",
    "nsi",
    "philosophie",
    "philo",
    "anglais",
    "espagnol",
    "allemand",
    "italien",
    "latin",
    "grec",
    "eps",
    "musique",
    "arts",
    "plastiques",
    "economiques",
    "sociales",
    "snt",
    "vie",
    "terre",
];

/// Débuts d'un exercice sans numéro, reconnus même sans leurs points, avec ou sans article.
const SECTIONS: [&[&str]; 11] = [
    &["probleme"],
    &["redaction"],
    &["dissertation"],
    &["dictee"],
    &["commentaire"],
    &["traduction"],
    &["version"],
    &["developpement", "construit"],
    &["tache", "complexe"],
    &["production", "ecrite"],
    &["expression", "ecrite"],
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
        // « 2/3 = …/12 » est à compléter.
        let equal = (line[..at].iter().rev())
            .find(|token| !matches!(token, Token::Sign('/' | '…' | '.' | '_')))
            == Some(&Token::Sign('='));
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
                // « Exercice 1 : fonctions /5 » aussi.
                Some(Token::Word(word)) => {
                    let titled =
                        spaced && is_word(line.first(), &["exercice", "ex", "question", "partie"]);
                    // « Maths /20 » porte le total, « Géographie /10 » peut-être.
                    let subject = spaced && *number >= 2000 && is_title(line);
                    word.len() > 1 && (titled || subject || has(line, &PAPERS))
                }
                // « Contrôle n°3 /20 ».
                // Jamais « DS n°2/6 », le deuxième de six.
                Some(Token::Number(_)) if has(line, &PAPERS) && (spaced || *number >= 1000) => {
                    before(3) == Some(&Token::Sign('°'))
                        || is_word(before(3), &["n", "no", "nº", "numero"])
                }
                Some(Token::Number(_)) => {
                    spaced
                        && at == 3
                        && is_word(line.first(), &["exercice", "ex", "question", "partie"])
                }
                _ => false,
            };
        // « Devoir n°3 (1 heure) /20 ». En dessous de 20, ce peut être une date.
        let paper = spaced && *number >= 2000 && line.len() == at + 1 && has(line, &PAPERS);
        let slash = before(1) == Some(&Token::Sign('/'))
            && !equal
            && (blank(before(2)) || filled || closing || paper)
            && line.get(at + 1) != Some(&Token::Sign('/'));
        // « Notée sur 20 » et « Contrôle de maths sur 20 », jamais « Contrôle sur 3 chapitres ».
        let on = is_word(before(1), &["sur"])
            && (is_word(before(2), &["note", "notee", "total", "bareme"])
                || (has(line, &PAPERS) && *number >= 1000 && line.len() == at + 1));
        if units || slash || on {
            found.push(*number);
        }
    }
    found
}

/// Points écrits d'une façon que [`marks`] ne lit pas : « Production écrite /10 », « Tâche
/// complexe 10 points », « (sur 10) », « (10 p.) ». Ils ne se comptent pas, mais rendent la
/// somme douteuse. `strict` écarte ce qui peut être un énoncé : « Placer 3 points. », « AB/2 ».
fn hinted(line: &[Token], spaced: bool, strict: bool) -> Vec<u32> {
    const UNITS: [&str; 5] = ["point", "points", "pt", "pts", "p"];
    const SPELLED: [&str; 19] = [
        "deux", "trois", "quatre", "cinq", "six", "sept", "huit", "neuf", "dix", "onze", "douze",
        "treize", "quatorze", "quinze", "seize", "vingt", "trente", "quarante", "cent",
    ];
    const AROUND: [&str; 10] = [
        "environ",
        "max",
        "maxi",
        "maximum",
        "maximal",
        "dont",
        "au",
        "en",
        "possibles",
        "bonus",
    ];
    // « Page 1 sur 2 », « Page 1/6 ».
    if is_word(line.first(), &["page"]) {
        return Vec::new();
    }
    let get = |at: Option<usize>| at.and_then(|at| line.get(at));
    let long = |token: Option<&Token>| matches!(token, Some(Token::Word(word)) if word.len() > 1);
    // « le 5/12 » et « page 3/10 » ne notent rien.
    let dates = [
        "le", "du", "au", "date", "page", "lundi", "mardi", "mercredi", "jeudi", "vendredi",
        "samedi", "dimanche",
    ];
    let mut found = Vec::new();
    for (at, token) in line.iter().enumerate() {
        let after = |ahead: usize| line.get(at + ahead);
        let before = |back: usize| get(at.checked_sub(back));
        let free = |next: Option<&Token>| match next {
            // Jamais « 3 points A, B et C ».
            Some(Token::Word(word)) => is_word(next, &AROUND) || (!strict && word.len() > 1),
            Some(Token::Sign('.')) => !strict,
            _ => true,
        };
        match token {
            Token::Number(number) => {
                // « 10 p. » abrège toujours des points.
                let units =
                    is_word(after(1), &UNITS) && (is_word(after(1), &["p"]) || free(after(2)));
                // « 3 boules sur 10. » finit une phrase, « 1 sur 2 » numérote une page.
                let ends = match after(1) {
                    None => true,
                    Some(Token::Sign(sign)) => ")]:,;-".contains(*sign),
                    _ => false,
                };
                let on = is_word(before(1), &["sur"])
                    && ends
                    && !matches!(before(2), Some(Token::Number(_)));
                // « Points : 10 ».
                let label = (is_word(before(1), &UNITS[..4]))
                    || (before(1) == Some(&Token::Sign(':')) && is_word(before(2), &UNITS[..4]));
                let slash = before(1) == Some(&Token::Sign('/'))
                    && after(1) != Some(&Token::Sign('/'))
                    && match before(2) {
                        // Jamais « x / 2 ».
                        Some(Token::Word(_)) => {
                            long(before(2)) && (spaced || (!strict && *number >= 300))
                        }
                        // « Production (écrite) /10 », jamais « (x + 1) / 2 ».
                        Some(Token::Sign(')')) => long(before(3)),
                        // « Rédaction 8/10 », jamais « 3/4 », « 24/12 », « 05/12/2026 » ni
                        // « 2025/2026 ».
                        Some(Token::Number(got)) => {
                            !strict
                                && (500..=10_000).contains(number)
                                && got <= number
                                && at + 1 == line.len()
                                && before(3) != Some(&Token::Sign('/'))
                                && !is_word(before(3), &dates)
                        }
                        _ => false,
                    };
                // « Étude de texte (10) », sans dire que ce sont des points.
                let bracketed = matches!(line.first(), Some(Token::Word(_)))
                    && matches!(before(1), Some(Token::Sign('(' | '[')))
                    && matches!(after(1), Some(Token::Sign(')' | ']')))
                    && at + 2 == line.len()
                    && long(before(2));
                if bracketed || units || on || label || slash {
                    found.push(*number);
                }
            }
            // « dix points » : la valeur ne se lit pas.
            Token::Word(word)
                if (SPELLED.contains(&word.as_str())
                    || (word == "un" && before(1) == Some(&Token::Sign('('))))
                    && is_word(after(1), &UNITS[..4])
                    && !matches!(after(2), Some(Token::Word(_) | Token::Sign('.'))) =>
            {
                found.push(0);
            }
            _ => (),
        }
    }
    found
}

/// La ligne s'ouvre comme un exercice sans numéro : « Le problème », « Tâche complexe ».
fn opens_section(line: &[Token]) -> bool {
    let words: Vec<&str> = (line.iter())
        .filter_map(|token| match token {
            Token::Word(word) => Some(word.as_str()),
            _ => None,
        })
        .collect();
    let article = words
        .first()
        .is_some_and(|w| ["le", "la", "un", "une"].contains(w));
    let words = &words[usize::from(article)..];
    SECTIONS.iter().any(|known| words.starts_with(known))
}

/// Des noms de matière seuls : « Géographie », au milieu d'un contrôle d'histoire-géographie.
fn is_discipline(line: &[Token]) -> bool {
    let at = TITLES.iter().position(|word| *word == "mathematiques");
    let known = &TITLES[at.unwrap_or(TITLES.len())..];
    let mut words = line
        .iter()
        .filter(|token| matches!(token, Token::Word(_)))
        .peekable();
    words.peek().is_some()
        && words.all(|word| is_word(Some(word), known) || is_word(Some(word), &["et"]))
        && !line.iter().any(|token| matches!(token, Token::Number(_)))
}

/// « Partie rédaction », et non « Partie A » ni « Partie II ».
fn is_named_part(line: &[Token]) -> bool {
    is_word(line.first(), &["partie"])
        && matches!(line.get(1), Some(Token::Word(word))
            if word.len() > 1 && !word.chars().all(|c| "ivx".contains(c)))
}

/// Étiquette d'un bonus : « Bonus (2 points) », « Exercice bonus », « 3. Bonus : tracer ».
/// Jamais « Exercice 3 : Bonus-malus » ni « 2. Un bonus de 5 % ».
fn is_bonus(line: &[Token]) -> bool {
    let labels = [
        "exercice", "ex", "question", "q", "partie", "probleme", "bonus",
    ];
    let at = line
        .iter()
        .position(|token| is_word(Some(token), &["bonus"]));
    let Some(at) = at else {
        return false;
    };
    let alone = line[..at].iter().all(|token| match token {
        Token::Word(_) => is_word(Some(token), &labels),
        _ => true,
    });
    alone
        && (is_word(
            line.get(at + 1),
            &["pour", "hors", "facultatif", "facultative"],
        ) || !matches!(line.get(at + 1), Some(Token::Word(_))))
        && !has(line, &["malus", "dont", "inclus", "compris"])
}

/// Les points de la ligne ne comptent peut-être pas, ou pas tous : « dont 2 de bonus »,
/// « facultatif », « (+2 points) ».
fn is_optional(line: &[Token]) -> bool {
    let bonus = line.iter().enumerate().any(|(at, token)| {
        let before = at.checked_sub(1).and_then(|at| line.get(at));
        let after = line.get(at + 1);
        is_word(Some(token), &["bonus"])
            && (matches!(before, Some(Token::Sign('(' | '[')))
                || is_word(before, &["exercice", "question", "partie", "probleme"])
                || matches!(after, None | Some(Token::Sign('(' | '[' | ')' | ']')))
                || is_word(after, &["compris", "inclus"]))
    });
    let extra = line.windows(3).any(|three| {
        matches!(three, [Token::Sign('+'), Token::Number(_), unit]
            if is_word(Some(unit), &["point", "points", "pt", "pts"]))
    });
    let outside = line
        .windows(2)
        .any(|pair| is_word(pair.first(), &["hors"]) && is_word(pair.get(1), &["bareme", "total"]));
    bonus
        || extra
        || outside
        || has(
            line,
            &[
                "facultatif",
                "facultative",
                "facultatifs",
                "facultatives",
                "optionnel",
                "optionnelle",
            ],
        )
}

/// Tout n'est peut-être pas à traiter : « 3 exercices au choix », « l'un des deux sujets »,
/// « un seul des deux exercices », « l'exercice 1 ou l'exercice 2 », « OU » seul.
fn is_choice(line: &[Token]) -> bool {
    const TASKS: [&str; 8] = [
        "exercice",
        "exercices",
        "sujet",
        "sujets",
        "probleme",
        "problemes",
        "partie",
        "parties",
    ];
    let pair = |first: &[&str], second: &[&str]| {
        (line.windows(2)).any(|two| is_word(two.first(), first) && is_word(two.get(1), second))
    };
    let picks = line.iter().any(
        |token| matches!(token, Token::Word(word) if word.starts_with("choisi") || word == "parmi"),
    );
    let tasks = line
        .iter()
        .filter(|token| is_word(Some(token), &TASKS))
        .count();
    let several = has(line, &["exercices", "sujets", "problemes", "parties"]);
    let words = line
        .iter()
        .filter(|token| matches!(token, Token::Word(_)))
        .count();
    pair(&["au", "votre", "ton"], &["choix"])
        || (several && (picks || pair(&["un", "une"], &["des"])))
        || (tasks > 0 && pair(&["un", "une"], &["seul", "seule"]))
        || (tasks > 1 && has(line, &["ou", "soit"]))
        || (is_word(line.first(), &TASKS) && is_word(line.get(2), &["ou"]))
        || (words <= 2 && is_word(line.first(), &["ou"]))
}

/// Numéro d'une question : « 2. » ou « Question 2 ».
fn number_of(line: &[Token]) -> Option<u32> {
    line.iter().find_map(|token| match token {
        Token::Number(number) => Some(number / 100),
        _ => None,
    })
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

/// « a) », jamais « B. Rédaction », qui peut être un exercice.
fn is_small_part(raw: &str, line: &[Token]) -> bool {
    is_part(line) && raw.trim_start().starts_with(char::is_lowercase)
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

/// « 1.1. Citer », « Question 2.1 » : une numérotation à deux niveaux, qui ne se compte pas.
/// « 12.12.2025 » est une date.
fn is_nested(raw: &str) -> bool {
    let line = plain(raw);
    let line = line.trim_start();
    let line = (line
        .strip_prefix("question")
        .or_else(|| line.strip_prefix('q')))
    .unwrap_or(line);
    let mut parts = (line.split_whitespace().next().unwrap_or("")).split('.');
    let digits = |part: &str| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit());
    parts.next().is_some_and(digits)
        && (parts.next()).is_some_and(|part| part.starts_with(|c: char| c.is_ascii_digit()))
        && !parts
            .next()
            .is_some_and(|part| part.len() == 4 && digits(part))
}

/// Une question, un exercice ou une partie, et les points qu'il porte.
struct Block {
    start: Start,
    /// « Partie rédaction », sans lettre ni numéro.
    named: bool,
    /// Il porte le numéro 1.
    first: bool,
    /// « Exercice 2 », « Partie B », « Exercice III ».
    number: Option<u32>,
    points: Option<u32>,
    /// Somme des points de ses « a) », « b) ».
    parts: u32,
}

/// La ligne ne porte que des mots de titre.
fn is_title(line: &[Token]) -> bool {
    line.iter().all(|token| match token {
        Token::Word(word) => word.chars().count() == 1 || TITLES.contains(&word.as_str()),
        _ => true,
    })
}

/// La ligne continue un énoncé : elle commence en minuscule et finit sa phrase avant ses
/// points. Une autre peut être le titre d'un exercice sans numéro.
fn carries_on(raw: &str) -> bool {
    let raw = raw.trim();
    let text = raw.rfind(['(', '[']).map_or(raw, |at| raw[..at].trim_end());
    raw.starts_with(char::is_lowercase) && text.ends_with(['.', '?', '!']) && words(text).len() > 1
}

/// Points que portent au moins ces éléments : ceux d'un même niveau ne se recouvrent pas.
fn least<'a>(blocks: impl Iterator<Item = &'a Block> + Clone) -> u32 {
    let of = |start| {
        (blocks.clone().filter(|block| block.start == start))
            .filter_map(|block| block.points)
            .fold(0_u32, u32::saturating_add)
    };
    [Start::Exercise, Start::Part, Start::Question, Start::Number]
        .map(of)
        .into_iter()
        .max()
        .unwrap_or(0)
}

/// Numéro d'un élément : « Exercice n°2 », « Partie B », « Exercice III », « 4. ».
fn ordinal(start: Start, line: &[Token]) -> Option<u32> {
    let after = &line[usize::from(start != Start::Number)..];
    let token = after.iter().find(|token| {
        !matches!(token, Token::Sign(_)) && !is_word(Some(token), &["n", "no", "numero"])
    })?;
    match token {
        Token::Number(number) => (number % 100 == 0).then_some(number / 100),
        Token::Word(word) => {
            let roman = ["i", "ii", "iii", "iv", "v", "vi", "vii", "viii"];
            let letters = ["a", "b", "c", "d", "e", "f", "g", "h"];
            [roman, letters].iter().find_map(|known| {
                let at = known.iter().position(|known| known == word)?;
                u32::try_from(at + 1).ok()
            })
        }
        Token::Sign(_) => None,
    }
}

/// Largeur de chaque élément, du plus large au moins large. Des exercices peuvent former une
/// partie, ou l'inverse : la première venue est la plus large.
fn ranks(blocks: &[Block]) -> Vec<usize> {
    let first = |start| blocks.iter().position(|block| block.start == start);
    let parted = matches!((first(Start::Part), first(Start::Exercise)),
        (Some(part), Some(exercise)) if part < exercise);
    (blocks.iter())
        .map(|block| match block.start {
            Start::Exercise => usize::from(parted),
            Start::Part => usize::from(!parted),
            Start::Question => 2,
            Start::Number => 3,
        })
        .collect()
}

/// Chaque niveau est numéroté sans trou, et ne reprend à 1 que dans un nouvel élément plus
/// large.
fn is_ordered(blocks: &[Block]) -> bool {
    // Dernier numéro de chaque niveau, et si un élément plus large s'est ouvert depuis.
    let mut last: [(u32, bool); 4] = [(0, true); 4];
    blocks.iter().zip(ranks(blocks)).all(|(block, rank)| {
        let (before, open) = last[rank];
        for deeper in &mut last[rank + 1..] {
            deeper.1 = true;
        }
        let Some(number) = block.number else {
            return false;
        };
        last[rank] = (number, false);
        number == before + 1 || (open && number == 1)
    })
}

/// Toute la structure se comprend : elle est ordonnée, et les points d'un élément sont
/// exactement ceux de ses questions, si elles en portent. Sinon un exercice sans numéro s'y
/// cache peut-être.
fn is_understood(blocks: &[Block]) -> bool {
    let ranks = ranks(blocks);
    let balanced = blocks.iter().enumerate().all(|(at, block)| {
        let Some(points) = block.points else {
            return true;
        };
        let inside: Vec<(&Block, usize)> = (blocks[at + 1..].iter())
            .zip(ranks[at + 1..].iter().copied())
            .take_while(|(_, rank)| *rank > ranks[at])
            .collect();
        let level = (inside.iter().filter(|(block, _)| block.points.is_some()))
            .map(|(_, rank)| *rank)
            .min();
        let within = level.is_none_or(|level| {
            (inside.iter().filter(|(_, rank)| *rank == level))
                .try_fold(0_u32, |sum, (block, _)| sum.checked_add(block.points?))
                == Some(points)
        });
        within && (block.parts == 0 || block.parts == points)
    });
    balanced && is_ordered(blocks)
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
    // Une partie faite de questions, à côté d'exercices.
    let asked = blocks.windows(2).any(|pair| {
        pair[0].start == Start::Part && matches!(pair[1].start, Start::Question | Start::Number)
    });
    if parted && asked {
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
    // Ce qui précède le premier élément de ce niveau n'est compté nulle part.
    if blocks.first().is_some_and(|block| rank(block) > level) {
        return None;
    }
    // Plus de points dedans que l'élément n'en porte : un exercice sans numéro s'y cache.
    let hides = blocks.iter().enumerate().any(|(at, block)| {
        let Some(points) = block.points else {
            return false;
        };
        let inside: Vec<&Block> = (blocks[at + 1..].iter())
            .take_while(|next| rank(next) > rank(block))
            .collect();
        block.parts > points || least(inside.into_iter()) > points
    });
    if hides {
        return None;
    }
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
        let (mut heads, mut labelled) = (Vec::new(), Vec::new());
        // Des points en tête qu'aucun titre de contrôle n'explique.
        let mut loose = false;
        // Points qu'aucun numéro ne porte, une fois les questions commencées.
        let mut apart = false;
        // Points qui s'ajoutent sûrement à ceux des questions, titre reconnu ou non, et ceux
        // que la question ou l'exercice en cours peut contenir.
        let mut beside: Vec<(u32, bool)> = Vec::new();
        let mut within = 0_u32;
        // La ligne d'avant est l'un d'eux : ses points sont peut-être à la ligne.
        let mut heading = false;
        // L'exercice ou la question en cours est un bonus : rien n'en compte.
        let mut extra = None;
        // Prochaine question attendue dans cet exercice bonus. Aucune après un titre.
        let mut next = None;
        // Points de ce bonus, ceux de ses questions, et s'il y a autre chose dedans.
        let (mut room, mut drawn, mut stray) = (None, 0_u32, false);
        // « Exercice 1 » vient de s'ouvrir : la ligne qui suit est son titre.
        let mut fresh = false;
        // La ligne d'avant finit par « : ». Dans un exercice, « 1. » ouvre peut-être une liste.
        let mut lists = false;
        // Une ligne qui a l'air d'un titre, sans numéro : la somme n'est plus sûre.
        let mut strange = false;
        // « /20 » sous le titre de la leçon : le total, si la somme le confirme.
        let mut crown: Vec<(u32, bool)> = Vec::new();
        // « Bonus » seul sur sa ligne : ce qui suit en fait peut-être partie.
        let mut announced = false;
        // La ligne d'avant ressemble à un titre : « Compréhension ».
        let mut entitled = false;
        // Une partie nommée porte des points : dans l'exercice d'avant ou à côté ?
        let mut named_part = false;
        // Un exercice sans numéro ni points, puis sans question numérotée.
        let (mut unclear, mut open, mut uncounted) = (false, false, false);
        let mut maybe = Vec::new();
        let mut lasts = None;
        let mut prose = String::from(" ");
        // La ligne d'avant laisse des points seuls sur leur ligne sans équivoque.
        let mut leads = true;
        let mut opening = true;
        for raw in texts.iter().flat_map(|text| text.as_untrusted().lines()) {
            if raw.trim().is_empty() {
                continue;
            }
            let line = plain(raw);
            for word in words(&line) {
                // « Calculatrice autorisée » n'est pas une question.
                if !word.starts_with("calculatrice") {
                    prose.push_str(&word);
                    prose.push(' ');
                }
            }
            let spaced = line.contains(" /");
            let line = tokens(&line);
            let mut begins = start(&line);
            let bonus = is_bonus(&line);
            uncounted |= is_nested(raw);
            // « Exercice 1 : » n'annonce pas de liste, « Exercice 1 : Relier : » si.
            let colons = raw.matches(':').count();
            let ends = raw.trim_end().ends_with(':') && (begins.is_none() || colons > 1);
            uncounted |= std::mem::replace(&mut lists, ends)
                && begins == Some(Start::Number)
                && number_of(&line) == Some(1)
                && blocks
                    .iter()
                    .any(|block| matches!(block.start, Start::Exercise | Start::Part));
            if let Some(start) = begins {
                let wide = matches!(start, Start::Exercise | Start::Part);
                // « Compréhension », puis « 1. » : dans l'exercice d'avant, ou un autre ?
                let restarts = std::mem::take(&mut entitled) && number_of(&line) == Some(1);
                unclear |= restarts && !wide && !blocks.is_empty();
                uncounted |= restarts && !wide && !blocks.is_empty();
                if extra == Some(true) && !wide {
                    // Sans autre exercice, les questions du contrôle reprennent peut-être ici.
                    let points = marks(&line, spaced).iter().copied().max().unwrap_or(0);
                    // Une numérotation qui reprend à 1, dans la limite des points du bonus, est
                    // la sienne.
                    let anew = room.is_some() && points > 0;
                    let among = (blocks.iter()).any(|block| match block.start {
                        Start::Exercise | Start::Part => true,
                        _ => anew && block.first,
                    });
                    drawn = drawn.saturating_add(points);
                    // Plus de points que le bonus n'en porte : ce sont celles d'un autre.
                    let over = room.is_some_and(|room| drawn > room);
                    if among && !over && number_of(&line) == next {
                        // Une question de l'exercice bonus, ou de « Compréhension : » après lui.
                        next = next.map(|next| next + 1);
                        begins = None;
                        if stray {
                            (unclear, uncounted) = (true, true);
                            beside.push((points, true));
                        }
                    } else {
                        // Rien ne dit que la question soit encore dans le bonus.
                        (unclear, uncounted) = (true, true);
                        if !stray {
                            beside.push((drawn - points, true));
                        }
                        extra = None;
                    }
                }
                if begins.is_some() {
                    extra = bonus.then_some(wide);
                    next = Some(1);
                    room = marks(&line, spaced).first().copied();
                    (drawn, stray) = (0, false);
                    fresh = wide && !bonus;
                }
                if std::mem::take(&mut announced) && !wide && !bonus {
                    // Dans le bonus, ou après lui ?
                    (unclear, uncounted) = (true, true);
                }
                if begins.is_none() || extra.is_some() {
                    leads = true;
                    // Un exercice sans numéro s'arrête ici, avec ou sans questions.
                    uncounted |= wide && std::mem::take(&mut open);
                    within = 0;
                    continue;
                }
            }
            let ended = raw
                .trim_end()
                .ends_with(['.', '?', '!', ':', ',', ';', ')', ']']);
            let under = std::mem::take(&mut entitled);
            let given = line
                .iter()
                .any(|t| matches!(t, Token::Number(_) | Token::Sign('=')))
                || is_word(
                    line.first(),
                    &["document", "figure", "annexe", "tableau", "soit", "on"],
                );
            // « Le théorème de Thalès », juste sous « Exercice 1 », est son titre.
            let first = begins.is_none() && std::mem::take(&mut fresh);
            entitled = begins.is_none()
                && !first
                && !given
                && !ended
                && raw.trim_start().starts_with(char::is_uppercase)
                && words(raw).len() <= 4;
            let started = begins.is_some() || !blocks.is_empty();
            if lasts.is_none() && !started && labels_time(&line) {
                lasts = minutes(&line);
            }
            let notation = (line.windows(2))
                .any(|pair| is_word(pair.first(), &["on"]) && is_word(pair.get(1), &["note"]));
            let found = marks(&line, spaced);
            let bare = !line.iter().any(
                |token| matches!(token, Token::Word(word) if !["point", "points", "pt", "pts"].contains(&word.as_str())),
            );
            // « (10 points) » dès la première ligne est peut-être à l'exercice qui suit.
            let top = std::mem::take(&mut opening);
            let led = std::mem::replace(
                &mut leads,
                begins.is_some()
                    || carries_on(raw)
                    || (!started
                        && (is_title(&line)
                            || has(&line, &PAPERS)
                            || labels_total(&line, false)
                            || labels_time(&line))),
            );
            // Un « a) » se lit comme une question : « a) Placer 3 points. » n'y porte rien.
            let strict = begins.is_some() || is_small_part(raw, &line);
            let read = |strict| match found[..] {
                [] => hinted(&line, spaced, strict),
                _ => Vec::new(),
            };
            // La suite d'un bonus lui appartient, sauf un nouvel exercice.
            if extra.is_some()
                && begins.is_none()
                && ((bare && !under) || carries_on(raw) || is_small_part(raw, &line))
            {
                if bare {
                    room = room.or(found.first().copied());
                }
                continue;
            }
            // « Question bonus : trouver x. », puis « (1 point) ».
            if announced && bare && begins.is_none() {
                announced = false;
                continue;
            }
            // « Compréhension », après l'exercice bonus, ouvre peut-être un autre exercice.
            stray |= extra.is_some() && (!ended || next == Some(1));
            // « Compréhension » ou « Écriture : » : un titre, ou rien qui se comprenne.
            let count = words(raw).len();
            let capital = (raw.chars().find(|c| c.is_alphabetic())).is_some_and(char::is_uppercase);
            let closed = raw.trim_end().ends_with(['.', '?', '!']);
            let known = (is_title(&line) && !is_discipline(&line))
                || has(&line, &["calculatrice", "page", "annee"])
                || raw.trim_end().ends_with('!');
            strange |= begins.is_none()
                && started
                && !first
                && !given
                && !bare
                && !known
                && capital
                && (count <= 2 || (count <= 8 && !closed));
            if is_choice(&line) {
                (unclear, uncounted) = (true, true);
            }
            uncounted |= begins.is_some() && is_optional(&line);
            if !started
                && !heading
                && !bonus
                && !opens_section(&line)
                && !labels_total(&line, false)
            {
                let top = [&found[..], &read(true)].concat();
                let headed = has(&line, &PAPERS) || labels_time(&line);
                let known = !found.is_empty()
                    && (has(&line, &PAPERS) || (is_title(&line) && (!bare || led)));
                let unit = has(&line, &["point", "points", "pt", "pts", "p"]);
                if let (&[top @ 2000..=u32::MAX], false, true) = (&top[..], known, headed || !unit)
                {
                    crown.push((top, bare));
                    continue;
                }
            }
            announced |= bonus && begins.is_none() && found.is_empty();
            // « Date : 05/12 » n'est pas une note, « Maths /20 » en est une.
            let plainly = strict || (!started && (is_title(&line) || has(&line, &PAPERS)));
            // « Total : 20 » annonce un total sans que ses points se lisent.
            let mute = labels_total(&line, started)
                && found.is_empty()
                && line.iter().any(|token| matches!(token, Token::Number(_)));
            unclear |= !bonus && (mute || !read(plainly).is_empty());
            let named = begins.is_none() && !bonus && !carries_on(raw) && opens_section(&line);
            let mut points = [&found[..], &read(true)].concat();
            // « Dictée 10 », et non « Problème 2 ».
            if let (true, Some(Token::Number(last @ 500..))) =
                (named && points.is_empty(), line.last())
            {
                points.push(*last);
            }
            named_part |= is_named_part(&line) && !points.is_empty();
            let short = words(raw).len() <= 6 && !carries_on(raw);
            // « Problème : aménagement d'une piscine dans un jardin ».
            // Jamais « Rédaction soignée exigée. », une consigne.
            let titled = named
                && (!points.is_empty()
                    || (!raw.trim_end().ends_with(['.', '?', '!'])
                        && (short || line.contains(&Token::Sign(':')))));
            let most = points.iter().copied().max().unwrap_or(0);
            // Avant les questions, « Maths /20 » est un en-tête. Après, « Géographie /10 » est
            // un exercice, sauf si la ligne reprend l'en-tête d'une page.
            let header = has(&line, &PAPERS)
                || if started {
                    has(&line, &["nom", "prenom", "classe"])
                } else {
                    is_title(&line)
                };
            // « Citer (2 points) » peut être compris dans l'exercice, un problème non.
            let more = titled || most > within;
            let section = begins.is_none()
                && !bonus
                && (short || (more && !carries_on(raw)))
                && !has(&line, &["soin", "presentation", "total", "bareme", "note"])
                && (titled
                    || (!points.is_empty() && !bare && !header && !is_small_part(raw, &line)));
            match begins {
                Some(Start::Question | Start::Number) => open = false,
                Some(_) => uncounted |= std::mem::take(&mut open),
                None if section => {
                    uncounted |= std::mem::replace(&mut open, true);
                    unclear = true;
                }
                // « Géographie », puis aucune question numérotée.
                None if started && is_discipline(&line) => {
                    uncounted |= std::mem::replace(&mut open, true);
                }
                None => (),
            }
            // Avant les questions, « Raisonner : /5 » détaille plutôt le total.
            let unit = has(&line, &["point", "points", "pt", "pts", "p"]);
            let headed_by = std::mem::replace(&mut heading, titled && points.is_empty());
            let below = bare && begins.is_none() && most > 0;
            let own = below && (headed_by || (started && !led && most > within));
            // « Partie rédaction » après un exercice.
            let part = is_named_part(&line)
                && most > within
                && blocks.iter().any(|block| block.start == Start::Exercise);
            if own || part || (section && more && (titled || started || unit)) {
                beside.push((most, titled || headed_by));
                // Ses points sont à la ligne : ce qui la précède est un exercice de plus.
                uncounted |= own && !headed_by;
            }
            if begins.is_none() && labels_total(&line, started) {
                labelled.extend(found);
            } else if !started && bonus {
                // Hors du total.
            } else if !started {
                // « Présentation : 1 point » n'est pas le total. « On note M le milieu
                // (2 points) » est déjà une question.
                // « Géographie (10 points) » est peut-être un exercice, « Maths …/10 » non.
                let large = found.iter().all(|n| *n >= if unit { 2000 } else { 1000 });
                // « Géographie /6 » est peut-être un exercice.
                uncounted |= is_title(&line) && found.is_empty() && !points.is_empty();
                if has(&line, &PAPERS) && !notation {
                    heads.extend(found);
                } else if large
                    && !notation
                    && is_title(&line)
                    && (!bare || (led && !(unit && top)) || found == [10_000])
                {
                    // « Nom : … /20 », « Mathématiques …/20 », ou « 100 points » d'un brevet.
                    maybe.extend(found);
                } else {
                    // « Géographie (4 points) », ou « Étude de texte » et ses points à la ligne.
                    let own = if bare {
                        !led || !large
                    } else {
                        is_title(&line)
                    };
                    uncounted |= unit && own && !found.is_empty();
                    loose |= !found.is_empty();
                }
            } else if is_word(line.first(), &["total", "bareme"]) {
                // « Total exercice 1 : 5 points » répète ce qui est déjà compté.
            } else if let Some(start) = begins {
                // Plusieurs nombres sur une ligne : lequel compte ne se sait pas.
                let points = match found[..] {
                    // « 1. a) (2 points) » ne donne que ceux de « a) ».
                    [points] if !opens_part(&line) && !is_optional(&line) => Some(points),
                    _ => None,
                };
                let wide = matches!(start, Start::Exercise | Start::Part);
                within = points.unwrap_or(0).max(if wide { 0 } else { within });
                blocks.push(Block {
                    start,
                    named: is_named_part(&line),
                    first: line.first() == Some(&Token::Number(100)),
                    number: ordinal(start, &line),
                    points,
                    parts: 0,
                });
            } else if bonus {
                // Hors du total.
            } else if let (Some(block), [points]) = (blocks.last_mut(), &found[..]) {
                if is_small_part(raw, &line) {
                    // Compris dans ceux de la question, ou lui manquent.
                    block.parts = block.parts.saturating_add(*points);
                } else if block.points.is_none()
                    && block.parts == 0
                    && if bare { led } else { carries_on(raw) }
                {
                    // Les points d'un énoncé long finissent souvent à la ligne.
                    block.points = Some(*points);
                } else {
                    // « Problème (10 points) » : rien ne dit où ces points se comptent.
                    apart = true;
                    uncounted |= bare;
                    if carries_on(raw) && *points > within {
                        // La fin d'une consigne sans numéro.
                        beside.push((*points, false));
                        uncounted = true;
                    }
                }
            } else {
                apart |= !found.is_empty();
            }
        }
        uncounted |= open;
        // « Partie rédaction » qui porte des points, ou ne contient aucun exercice.
        let alone = blocks.iter().enumerate().any(|(at, block)| {
            block.named
                && (block.points.is_some()
                    || (blocks.get(at + 1)).is_none_or(|next| next.start != Start::Exercise))
        });
        let doubled =
            (named_part || alone) && blocks.iter().any(|block| block.start == Start::Exercise);
        unclear |= doubled;
        uncounted |= doubled;
        // « /20 » sous le titre de la leçon n'est un en-tête que confirmé par la somme.
        let alone = labelled.is_empty() && heads.is_empty() && maybe.is_empty();
        let understood = !strange && is_understood(&blocks);
        uncounted |= strange || !is_ordered(&blocks);
        let proved = alone
            && understood
            && !unclear
            && !apart
            && !loose
            && matches!(crown[..], [(top, _)] if summed(&blocks) == Some(top));
        uncounted |= !proved && crown.iter().any(|(_, bare)| !bare);
        // Ces points ne donnent jamais le total (#49) : ils disent seulement si une ligne
        // d'en-tête est un exercice sans numéro.
        let certain = !labelled.is_empty() || !heads.is_empty();
        let told: Vec<u32> = match (labelled.is_empty(), heads.is_empty()) {
            (false, _) => labelled,
            (true, false) => heads,
            (true, true) => maybe.clone(),
        };
        // « Géographie (10 points) » sous « Note : …/20 » est un exercice, pas l'en-tête.
        uncounted |= maybe.iter().any(|n| told.first() != Some(n));
        // Au-delà de 20 et du total, « Le nuage contient 25 points » est une donnée d'énoncé.
        let most = told.iter().copied().max().unwrap_or(0).max(2000);
        let beside = (beside.iter())
            .filter(|(points, titled)| *titled || *points <= most)
            .fold(0_u32, |sum, (points, _)| sum.saturating_add(*points));
        // « Maths …/20 » que la somme de tout ce qui se lit confirme.
        let read = summed(&blocks).map(|sum| sum.saturating_add(beside));
        let whole = understood && !doubled && read.is_some_and(|sum| told == [sum]);
        // « Géographie (10 points) » en tête, que la somme ne confirme pas.
        uncounted |= !certain && !maybe.is_empty() && !whole && read.is_some();
        // Des exercices avec questions et d'autres sans : combien en compter ne se sait pas.
        let holds: Vec<bool> = (blocks.iter().enumerate())
            .filter(|(_, block)| block.start == Start::Exercise)
            .map(|(at, _)| {
                (blocks[at + 1..].iter())
                    .take_while(|next| next.start != Start::Exercise)
                    .any(|next| matches!(next.start, Start::Question | Start::Number))
            })
            .collect();
        let before = (blocks.iter())
            .take_while(|block| block.start != Start::Exercise)
            .any(|block| matches!(block.start, Start::Question | Start::Number));
        uncounted |= (before || holds.contains(&true)) && holds.contains(&false);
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
            // Un exercice sans numéro n'est pas compté : le nombre manque.
            questions: questions.filter(|count| *count <= MAX_ASKED && !uncounted),
            total: None,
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
        assert_eq!((found.total, found.minutes), (None, Some(90)));
        let kinds = [
            QuestionKind::Recall,
            QuestionKind::Exercise,
            QuestionKind::Essay,
        ];
        assert_eq!(found.kinds, kinds);
    }

    /// Aucun total ne vient d'un texte, même annoncé (#49).
    #[test]
    fn a_text_never_gives_a_total() {
        for text in [
            "Note : …/20\n1. Citer",
            "Note : 14/20\n1. Citer",
            "Contrôle de maths sur 20\n1. Citer",
            "Brevet blanc\n100 points\n1. Citer",
            "1. Citer (2 pts)\n2. Tracer (2 pts)\nTotal : …/4",
            "Exercice 1 (8 points)\nExercice 2 (12 points)",
            "Barème : exercice 1 : 10 points, exercice 2 : 10 points\nExercice 1\nExercice 2",
        ] {
            let seen = read(text);
            assert_eq!(seen.total, None, "{text}");
            let found = Format::new(&[seen], Vec::new(), &Hints::default());
            assert_eq!(found.total[0].origin, Origin::Supposed, "{text}");
            assert_eq!(Some(found.total[0].value), scale(2000));
            assert!(found.asks().contains(&Ask::Total));
        }
    }

    #[test]
    fn a_number_and_a_duration_are_read_not_guessed() {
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
        // Un exercice sans numéro ne se compte pas, sauf par ses questions.
        for (text, questions) in [
            ("Exercice 1\nExercice 2\nProblème (10 points)", None),
            ("Problème (10 points)\n1. Citer\n2. Tracer", Some(2)),
            ("1. Citer\n2. Tracer\nPrésentation (1 point)", Some(2)),
        ] {
            assert_eq!(read(text).questions, questions, "{text}");
        }
        // Un exercice sans numéro, quelle que soit l'écriture de ses points.
        for title in [
            "Production écrite /10",
            "Production écrite/10",
            "Production écrite 8/10",
            "Tâche complexe /10",
            "Tâche complexe 10 points",
            "Tâche complexe : 10pts",
            "Tâche complexe (dix points)",
            "Développement construit 10 points",
            "Tâche complexe (sur 10)",
            "Tâche complexe sur 10",
            "Tâche complexe (10 pts max)",
            "Tâche complexe (10 points environ)",
            "Tâche complexe (10 p.)",
            "Étude d'un texte /10",
            "Étude d'un texte (sur 10)",
            "Problème : aménagement d'une piscine dans un jardin /10",
            "Problème : aménagement d'une piscine dans un jardin",
            "Problème (10 points dont 2 de bonus)",
            "Le problème",
            "Développement construit",
            "Étude de texte (10)",
            "Étude de texte [10]",
        ] {
            for text in [
                format!("Exercice 1 (5 points)\nExercice 2 (5 points)\n{title}"),
                format!("Exercice 1 /5\nExercice 2 /5\n{title}"),
                format!("{title}\nExercice 1 (5 points)\nExercice 2 (5 points)"),
            ] {
                assert_eq!(read(&text).questions, None, "{text}");
            }
        }
        // Un bonus n'entre pas dans le nombre.
        for bonus in [
            "Exercice bonus (2 points)",
            "Exercice bonus\n(2 points)",
            "Exercice bonus (2 points)\n1. Un (1 point)\n2. Deux (1 point)",
            "Exercice 3 (bonus, 2 points)",
            "Bonus (2 points)",
            "Question bonus (2 points)",
        ] {
            let text = format!("Exercice 1 (10 points)\nExercice 2 (10 points)\n{bonus}");
            for text in [format!("Note : …/20\n{text}"), text] {
                assert_eq!(read(&text).questions, Some(2), "{text}");
            }
        }
        for title in [
            "Géographie : 10 points",
            "Géographie /10",
            "B. Géographie (10 points)",
            "Étude de texte 10 points",
            "Étude du texte de cet auteur sur la vie à la campagne (10 points)",
        ] {
            for text in [
                format!("Exercice 1 (5 points)\nExercice 2 (5 points)\n{title}"),
                format!("1. Un (5 points)\n2. Deux (5 points)\n{title}"),
            ] {
                assert_eq!(read(&text).questions, None, "{text}");
            }
        }
        // Au-delà de 30 questions, le nombre manque.
        let long: String = (1..=40).map(|n| format!("{n}. Citer (0,5 pt)\n")).collect();
        assert_eq!(read(&long).questions, None);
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
        assert_eq!(partial.notice(), Some(TOTAL_SUPPOSED));
        let mut counted = samples.clone();
        counted
            .iter_mut()
            .for_each(|sample| sample.questions = None);
        let hints = Hints {
            total: scale(1000),
            ..Hints::default()
        };
        let partial = Format::new(&counted, Vec::new(), &hints);
        assert_eq!(partial.notice(), Some(PARTIAL));

        let generic = Format::new(&[], Vec::new(), &Hints::default());
        assert!(generic.is_generic());
        assert_eq!(generic.notice(), Some(GENERIC));
        assert_eq!(generic.kinds[0].origin, Origin::Supposed);
        assert_eq!(generic.frequency(&generic.kinds[0]), None);
        let all = [Ask::Kinds, Ask::Questions, Ask::Total, Ask::Minutes];
        assert_eq!(generic.asks(), all);
    }

    /// Chaque forme d'exercice sans numéro, dans chaque forme de contrôle : il n'est jamais
    /// oublié du nombre. Et une ligne sans points ne fait perdre aucun nombre juste.
    #[test]
    fn no_unnumbered_exercise_is_left_out_of_the_number() {
        let bodies = [
            "Exercice 1 (5 points)\nExercice 2 (5 points)",
            "Exercice 1 (5 points)\n1. Citer (2 pts)\n2. Tracer (3 pts)\nExercice 2 (5 points)\n1. Dire\n2. Lire",
            "1. Un (5 pts)\n2. Deux (5 pts)",
            "Exercice 1 : fonctions /5\nExercice 2 : suites /5",
            "Exercice 1 : fonctions (5 pts)\nSoit f la fonction définie sur 3 intervalles.\nCalculer f(x) / 2 et en déduire 3/4 de f.\nExercice 2 (5 points)\nOn lance un dé 10 fois sur 20. Que dire ?",
        ];
        let sections = [
            "Problème (10 points)",
            "Écriture (10 points)",
            "Géographie (10 pts)",
            "Rédaction : 10 points",
            "Étude de documents /10",
            "PRODUCTION ÉCRITE …/10",
            "III - Rédaction (10 points)",
            "III. Rédaction 10 pts",
            "C) Rédaction (10 points)",
            "Partie rédaction (10 points)",
            "Expression écrite : raconter un souvenir de vacances en dix lignes (10 points)",
            "EMC /10",
            "Sujet : la ville 10 points",
            "Exercice (10 points)",
            "Exercice au choix /10",
            "Problème ouvert (10 points, bonus 2)",
            "Dictée – 10 points",
            "Dictée 10",
            "→ Problème (10 points)",
            "* Problème (10 pts)",
            "10 points : Problème",
            "(10 points) Problème",
            "Problème\n/10",
            "Problème\n10 points",
            "Problème\n1. Un (4 pts)\n2. Deux (6 pts)",
        ];
        let harmless = [
            "Page 2",
            "Page 2/4",
            "2/4",
            "Bon courage !",
            "Tourner la page",
            "Calculatrice autorisée",
            "Bonus (1 point)",
            "Le barème est donné à titre indicatif.",
            "Nom : Prénom :",
            "Classe : 3e B",
            "Année 2025-2026",
            "Le 12/12/2025",
            "La présentation compte.",
            "Document 1 : carte de France",
            "Les trois points A, B et C sont alignés.",
        ];
        for body in bodies {
            let alone = read(body).questions;
            for section in sections {
                for text in [
                    format!("{body}\n{section}"),
                    format!("Note : …/10\n{body}\n{section}"),
                    format!("Note : …/20\n{body}\n{section}"),
                    format!("{section}\n{body}"),
                ] {
                    let seen = read(&text).questions;
                    // « Problème (10 points) », puis « 1. » : les questions sont les siennes.
                    let its_own = text.starts_with(section) && body.starts_with("1.");
                    assert!(seen.is_none() || seen != alone || its_own, "{text}");
                }
            }
            for line in harmless {
                for text in [
                    format!("{body}\n{line}"),
                    format!("{line}\n{body}"),
                    format!("Note : …/10\n{body}\n{line}"),
                    format!("Mathématiques …/10\n{line}\n{body}"),
                ] {
                    assert_eq!(read(&text).questions, alone, "{text}");
                }
            }
        }
    }

    /// Textes trouvés en relecture : nombre de questions attendu.
    #[test]
    fn a_bonus_a_choice_and_a_header_are_told_apart() {
        for (text, questions) in [
            // Un titre qui parle de bonus n'en est pas un.
            (
                "Exercice 1 : Fonctions (7 points)\nExercice 2 : Géométrie (7 points)\nExercice 3 : Bonus-malus (6 points)",
                Some(3),
            ),
            (
                "1. Un (10 points)\n2. Un bonus de 5 % est versé. Calculer le salaire. (5 points)\n3. Trois (5 points)",
                Some(3),
            ),
            // Après un bonus, ce qui n'en fait pas sûrement partie rend le nombre douteux.
            (
                "Exercice 1 (5 pts)\nExercice 2 (5 pts)\nExercice bonus (2 pts)\nCompréhension\n1. Un (5 pts)\n2. Deux (5 pts)",
                None,
            ),
            (
                "Note : …/10\nExercice 1 (5 pts)\nExercice 2 (5 pts)\nExercice bonus (2 pts)\nCompréhension\n1. Un (5 pts)\n2. Deux (5 pts)",
                None,
            ),
            (
                "1. Un (5 pts)\n2. Deux (5 pts)\nExercice bonus (2 pts)\n3. Trois (10 pts)",
                None,
            ),
            (
                "Exercice 1 (10 pts)\nExercice 2 (10 pts)\nExercice 3 facultatif (2 points)",
                None,
            ),
            (
                "Exercice 1 (10 pts)\nExercice 2 (10 pts)\nExercice 3 (+2 points)",
                None,
            ),
            // Tout n'est pas à traiter.
            (
                "Traiter 3 exercices au choix parmi les 4.\nExercice 1 (7 pts)\nExercice 2 (7 pts)",
                None,
            ),
            (
                "Exercice 1 (10 pts)\nExercice A ou B\nExercice 2 (10 pts)",
                None,
            ),
            // Relevés à la cinquième relecture.
            (
                "Traite un seul des deux exercices.\nExercice 1 (10 pts)\nExercice 2 (10 pts)",
                None,
            ),
            (
                "Traiter l'exercice 1 ou l'exercice 2.\nExercice 1 (10 pts)\nExercice 2 (10 pts)",
                None,
            ),
            (
                "Tu feras soit l'exercice 1, soit l'exercice 2.\nExercice 1 (10 pts)\nExercice 2 (10 pts)",
                None,
            ),
            (
                "Traiter deux exercices de votre choix.\nExercice 1 (10 pts)\nExercice 2 (10 pts)",
                None,
            ),
            ("Exercice 1 (10 pts)\nOu bien\nExercice 2 (10 pts)", None),
            (
                "Exercice 1 (8 points)\nExercice 2 (7 points)\nExpression écrite.\n1. Un (1 pt)\n2. Deux (4 pts)",
                None,
            ),
            (
                "Exercice 1 (8 points)\nExercice 2 (7 points)\nExpression écrite\n1. Un (1 pt)\n2. Deux (4 pts)",
                None,
            ),
            (
                "Exercice 1 (8 points)\nExercice 2 (7 points)\nCompréhension :\n1. Un (1 pt)\n2. Deux (4 pts)",
                None,
            ),
            ("(10 points)\nExercice 1\n(10 points)\nExercice 2", None),
            (
                "Exercice 1 (5 pts)\nExercice 2 : Conjuguer avoir au futur. (5 pts)\nÉcriture\n1. Un (2 pts)\n2. Deux (2 pts)",
                None,
            ),
            // Relevés à la quatrième relecture.
            (
                "Exercice 1 (4 pts)\nExercice 2 (6 pts)\nExercice bonus (2 pts)\nCompréhension de l'écrit :\n1. Citer (4 pts)\n2. Expliquer (6 pts)",
                None,
            ),
            (
                "Note : …/10\nExercice 1 (4 pts)\nExercice 2 (6 pts)\nExercice bonus (2 pts)\nCompréhension de l'écrit :\n1. Citer (4 pts)\n2. Expliquer (6 pts)",
                None,
            ),
            (
                "Exercice 1 (4 pts)\nExercice 2 (6 pts)\nExercice bonus (2 pts)\nÉtude de la langue.\n1. Citer (4 pts)\n2. Expliquer (6 pts)",
                None,
            ),
            (
                "Note : …/10\nExercice 1 (4 pts)\nExercice 2 (6 pts)\nExercice bonus (2 pts)\nÉtude de la langue.\n1. Citer (4 pts)\n2. Expliquer (6 pts)",
                None,
            ),
            (
                "Exercice 1 (4 pts)\nExercice 2 (6 pts)\nExercice bonus (2 pts)\nLire le texte suivant et répondre aux questions.\n1. Citer (4 pts)\n2. Expliquer (6 pts)",
                None,
            ),
            (
                "Note : …/10\nExercice 1 (4 pts)\nExercice 2 (6 pts)\nExercice bonus (2 pts)\nLire le texte suivant et répondre aux questions.\n1. Citer (4 pts)\n2. Expliquer (6 pts)",
                None,
            ),
            (
                "Exercice 1 (4 pts)\nExercice 2 (6 pts)\nExercice bonus (2 pts)\n1. Un (1 pt)\n2. Deux (1 pt)",
                Some(2),
            ),
            (
                "Exercice 1 (8 points)\nLe théorème de Thalès\n1. Citer.\n2. Calculer AB.\nExercice 2 (12 points)\n1. Tracer.\n2. Lire.",
                Some(4),
            ),
            (
                "Exercice 1 (8 points)\nDocument 1\n1. Citer.\n2. Calculer AB.\nExercice 2 (12 points)\n1. Tracer.\n2. Lire.",
                Some(4),
            ),
            (
                "Exercice 1 (8 points)\nFigure\n1. Citer.\n2. Calculer AB.\nExercice 2 (12 points)\n1. Tracer.\n2. Lire.",
                Some(4),
            ),
            (
                "Exercice 1 (8 points)\nAB = 5 cm\n1. Citer.\n2. Calculer AB.\nExercice 2 (12 points)\n1. Tracer.\n2. Lire.",
                Some(4),
            ),
            (
                "Exercice 1 (8 points)\nSoit ABC un triangle\n1. Citer.\n2. Calculer AB.\nExercice 2 (12 points)\n1. Tracer.\n2. Lire.",
                Some(4),
            ),
            (
                "Contrôle de mathématiques\nFractions et décimaux\n/20\nExercice 1 (8 points)\nExercice 2 (12 points)",
                Some(2),
            ),
            (
                "Chapitre 3 : Les fractions /20\nExercice 1 (8 points)\nExercice 2 (12 points)",
                Some(2),
            ),
            (
                "Devoir surveillé n°3 (1 heure) /20\nExercice 1 (8 points)\nExercice 2 (12 points)",
                Some(2),
            ),
            (
                "Durée de l'épreuve : 2 h 00     20 points\nExercice 1 (8 points)\nExercice 2 (12 points)",
                Some(2),
            ),
            (
                "Le candidat choisit 3 exercices parmi les 4 exercices suivants.\nExercice 1 (7 pts)\nExercice 2 (7 pts)\nExercice 3 (7 pts)\nExercice 4 (7 pts)",
                None,
            ),
            (
                "Traiter l'un des deux exercices suivants.\nExercice 1 (7 pts)\nExercice 2 (7 pts)\nExercice 3 (7 pts)\nExercice 4 (7 pts)",
                None,
            ),
            (
                "Exercice 1 (10 pts)\nExercice 2 (10 pts)\nOU\nExercice 3 (10 pts)",
                None,
            ),
            (
                "1. Choisir la bonne réponse. (5 pts)\n2. Deux (5 pts)",
                Some(2),
            ),
            (
                "Exercice 1 (10 pts)\nExercice 2 (10 pts)\nExercice 3 (hors barème, 2 points)",
                None,
            ),
            (
                "Exercice 1 (10 pts)\nExercice 2 (10 pts)\nExercice 3 optionnel (2 points)",
                None,
            ),
            (
                "Exercice 1 (10 pts)\nExercice 2 (10 pts)\nQuestion bonus : trouver x.\n(1 point)",
                Some(2),
            ),
            (
                "Exercice 1 (10 pts)\nExercice 2 (10 pts)\nQuestion bonus pour les plus rapides (2 points)",
                Some(2),
            ),
            (
                "Rédaction soignée exigée.\nExercice 1 (10 pts)\nExercice 2 (10 pts)\nProblème : Paul achète 3 kg de pommes.",
                Some(2),
            ),
            ("Contrôle n°2 sur 6\n1. Citer", Some(1)),
            // Des points seuls sur leur ligne, sous l'en-tête, ne sont pas un exercice.
            ("Note :\n/20\n1. Citer", Some(1)),
            ("Contrôle de maths\n/20\n1. Citer", Some(1)),
            (
                "Contrôle n°3 : Théorème de Pythagore\n…/20\nExercice 1 (12 pts)\nExercice 2 (8 pts)",
                Some(2),
            ),
            ("Durée : 1 h\n/20\n1. Citer", Some(1)),
            ("Brevet blanc\n100 points\n1. Citer", Some(1)),
            ("Contrôle de maths sur 20\n1. Citer", Some(1)),
            ("Devoir surveillé sur 20\n1. Citer", Some(1)),
            ("Interro n°2 /20\n1. Citer", Some(1)),
            ("EPS /20\n1. Citer", Some(1)),
            ("Musique …/20\n1. Citer", Some(1)),
            ("Sciences économiques et sociales …/20\n1. Citer", Some(1)),
            ("DS n°2/6\n1. Citer", Some(1)),
            // Une donnée d'énoncé n'est pas un barème.
            (
                "Note : …/20\nExercice 1\nCompléter : 2/3 = …/12\n3/5 = …/25",
                Some(1),
            ),
            (
                "Note : …/20\n1. Lire\nLe nuage contient 25 points\nScore final : 80 points",
                None,
            ),
            (
                "Note : …/20\nExercice 1 (10 pts)\nPaul a 45 points, Marie 30 points\nLongueur (50)\nExercice 2 (10 pts)",
                None,
            ),
            // Le nombre manque s'il ne couvre pas tous les exercices.
            (
                "Exercice 1 (5 pts)\n1. Un\n2. Deux\nExercice 2 (5 pts)",
                None,
            ),
            (
                "1. Un (5 pts)\n2. Deux (5 pts)\nRédige un texte\ndans lequel tu racontes un souvenir. (10 points)",
                None,
            ),
        ] {
            assert_eq!(read(text).questions, questions, "{text}");
        }
    }

    /// Mieux vaut aucun nombre qu'un nombre faux.
    #[test]
    fn a_nested_number_or_a_list_gives_no_number() {
        for text in [
            "Exercice 1\n1.1. Calculer A.\n1.2. Calculer B.\nExercice 2\n2.1. Tracer.\n2.2. Lire.\n2.3. Dire.",
            "Exercice 1\n1.1 Calculer A.\n1.2 Calculer B.\nExercice 2\n2.1 Tracer.",
            "Exercice 1\nQuestion 1.1 : citer.\nQuestion 1.2 : tracer.\nExercice 2\nQ2.1) Lire.",
            "Partie A\n1.1. Citer.\nPartie B\n2.1. Tracer.",
            "1. Lire le texte.\n1.1. Citer.\n1.2. Tracer.\n2. Conclure.",
            "Exercice 1 (10 points)\nCompléter la liste :\n1. un\n2. deux\n3. trois\nExercice 2 (10 points)\nRelier :\n1. A\n2. B\n3. C",
            "Exercice 1 : Relier :\n1. A\n2. B\nExercice 2 : Tracer :\n1. C\n2. D",
            // Absent à tort : rien ne le distingue d'une liste.
            "Exercice 1\nRépondre aux questions :\n1. Citer.\n2. Tracer.",
        ] {
            assert_eq!(read(text).questions, None, "{text}");
        }
        for (text, questions) in [
            ("Le 12.12.2025\n1. Citer.\n2. Tracer.", 2),
            ("12.12.2025\n1. Citer.\n2. Tracer.", 2),
            ("Répondre aux questions :\n1. Citer.\n2. Tracer.", 2),
            (
                "Exercice 1 :\n1. Citer.\n2. Tracer.\nExercice 2 :\n1. Lire.",
                3,
            ),
            ("1. Calculer :\n2. Tracer 2.5 cm.", 2),
        ] {
            assert_eq!(read(text).questions, Some(questions), "{text}");
        }
    }

    /// Des contrôles composés au hasard, dont le vrai nombre de questions est connu : il
    /// est juste ou manque, et un contrôle sans surprise est toujours lu.
    #[test]
    fn a_composed_paper_is_read_right_or_not_at_all() {
        let mut seed = 7_u64;
        let mut pick = |n: usize| {
            seed = (seed.wrapping_mul(6_364_136_223_846_793_005))
                .wrapping_add(1_442_695_040_888_963_407);
            usize::try_from(seed >> 33).unwrap() % n
        };
        let mark = |points: usize, form: usize| match form {
            0 => format!(" ({points} points)"),
            1 => format!(" ({points} pts)"),
            2 => format!(" /{points}"),
            3 => format!(" : {points} points"),
            _ => format!(" – {points} pts"),
        };
        for _ in 0..4000 {
            let (style, form) = (pick(4), pick(5));
            // Texte, points et questions de chaque élément.
            let mut parts: Vec<(String, usize, usize)> = Vec::new();
            for at in 1..=2 + pick(3) {
                let points = 2 + pick(7);
                let lesson = ["", "\nLe théorème de Thalès", "\nDocument 1 : une carte"][pick(3)];
                let title = format!("Exercice {at}{}{lesson}", mark(points, form));
                parts.push(match style {
                    0 => (format!("{title}\nTracer la figure."), points, 1),
                    1 => (format!("{title}\n1. Citer.\n2. Tracer."), points, 2),
                    2 => {
                        let rest = mark(points - 1, 0);
                        let text = format!("{title}\n1. Citer. (1 pt)\n2. Tracer.{rest}");
                        (text, points, 2)
                    }
                    _ => (format!("{at}. Citer.{}", mark(points, form % 2)), points, 1),
                });
            }
            let mut plain = pick(2) == 0;
            if !plain {
                let titles = [
                    "Problème",
                    "Étude de texte",
                    "Compréhension",
                    "Questions de cours",
                    "Partie rédaction",
                    "II. Écriture",
                    "Problème : la piscine",
                    "Géographie",
                    "EMC",
                    "Expression écrite.",
                    "Écriture :",
                    "Partie B : écriture",
                ];
                let (title, points) = (titles[pick(titles.len())], 4 + pick(7));
                let form = pick(10);
                // Sans aucun point ni numéro, en tête, rien ne le distingue d'un titre.
                let at = if form < 8 {
                    pick(parts.len() + 1)
                } else {
                    1 + pick(parts.len())
                };
                parts.insert(
                    at,
                    match form {
                        8 => (title.to_owned(), points, 1),
                        9 => (format!("{title}\nRaconter un souvenir."), points, 1),
                        5 => (format!("{title}\n({points} points)"), points, 1),
                        6 => (
                            format!("{title}{}\n1. Lire.\n2. Dire.", mark(points, 0)),
                            points,
                            2,
                        ),
                        7 => {
                            let first = points - 1;
                            let text = format!("{title}\n1. Lire. ({first} pts)\n2. Dire. (1 pt)");
                            (text, points, 2)
                        }
                        form => (format!("{title}{}", mark(points, form)), points, 1),
                    },
                );
            }
            if pick(4) == 0 {
                let bonus = [
                    "Bonus (1 point)",
                    "Exercice bonus (2 points)",
                    "Question bonus : tracer (1 point)",
                    "Exercice bonus (2 points)\n1. Un. (1 pt)\n2. Deux. (1 pt)",
                ][pick(4)];
                let at = if pick(2) == 0 {
                    parts.len()
                } else {
                    pick(parts.len() + 1)
                };
                // Au milieu, les questions qui suivent peuvent être les siennes.
                plain &= at == parts.len();
                parts.insert(at, (bonus.to_owned(), 0, 0));
            }
            let total: usize = parts.iter().map(|part| part.1).sum();
            let questions: usize = parts.iter().map(|part| part.2).sum();
            let head = [
                "",
                "Contrôle de maths\n",
                "Nom :   Prénom :\nClasse : 3e B\n",
                "Lycée fictif – année 2025/2026\nLe 05/12/2025\n",
            ][pick(4)];
            let told = match pick(4) {
                0 => format!("Note : …/{total}\n"),
                1 => format!("Devoir de maths /{total}\n"),
                2 if total >= 20 => format!("Fractions et décimaux\n/{total}\n"),
                _ => String::new(),
            };
            let body: Vec<&str> = parts.iter().map(|part| part.0.as_str()).collect();
            let text = format!("{head}{told}{}", body.join("\n"));
            let seen = read(&text);
            // « II. Écriture », puis « 1. » : la question peut en faire partie, ou la suivre.
            let either = !plain && style == 3;
            let counted = either || seen.questions == Some(questions);
            assert!(
                counted || (!plain && seen.questions.is_none()),
                "{text}\n{seen:?}"
            );
        }
    }
}
