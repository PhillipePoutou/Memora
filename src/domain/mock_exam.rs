//! Sujet blanc (#31) : ce qui est demandé, ce que le code vérifie d'une réponse, les deux
//! PDF, puis la correction de la copie remplie.
//!
//! La note est indicative. Elle ne rejoint ni une évaluation, ni une moyenne, ni un J.
use super::{
    course::{ChapterId, NotionId},
    document::{Certainty, DocumentId, MAX_TEXT_BYTES, Untrusted},
    exam::Scale,
    exam_format::{DISCLAIMER, Format, MAX_ASKED, QuestionKind, plain, terms, words},
    extraction::Cause,
    marked_copy::{Author, Fault, Seen},
    pdf::{BODY, Pdf, SMALL, STRONG, Style, TITLE, printable, prints},
    profile::Invalid,
    subject::SubjectId,
};

use std::collections::HashSet;

pub const MAX_CHOICES: usize = 8;
/// En dessous de ce nombre de mots, une réponse retrouvée dans un énoncé ne prouve rien.
const TELLING_WORDS: usize = 4;
/// Suite de mots comparée aux exemples.
const RUN: usize = 6;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MockExamId(String);

impl MockExamId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Par rapport aux exemples.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Level {
    Easier,
    #[default]
    Same,
    Harder,
}

impl Level {
    pub(crate) const ALL: [Self; 3] = [Self::Easier, Self::Same, Self::Harder];

    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Easier => "easier",
            Self::Same => "same",
            Self::Harder => "harder",
        }
    }
}

/// Nombre de questions, donné ou tiré du format.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Length {
    Questions(usize),
    /// Un quart de moins que d'habitude.
    Light,
    #[default]
    Usual,
    /// Un quart de plus.
    Dense,
}

/// Les deux seuls réglages d'un sujet.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Settings {
    pub level: Level,
    pub length: Length,
}

/// Commande d'un sujet, figée à sa préparation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub subject: SubjectId,
    pub chapters: Vec<ChapterId>,
    /// Notions de ces chapitres.
    pub notions: Vec<NotionId>,
    pub level: Level,
    pub questions: usize,
    pub total: Scale,
    pub minutes: Option<u32>,
    /// Le format retenu ce jour-là, avec ce qui était vu, dit ou supposé.
    pub format: Format,
}

impl Plan {
    pub(crate) fn new(
        subject: SubjectId,
        chapters: Vec<ChapterId>,
        notions: Vec<NotionId>,
        settings: Settings,
        format: Format,
    ) -> Result<Self, Invalid> {
        let usual = format.questions.first().ok_or(Invalid::MockSettings)?.value;
        let questions = match settings.length {
            Length::Questions(count) => count,
            // Une copie corrigée peut avoir plus de questions qu'un sujet n'en admet.
            Length::Light => (usual * 3 / 4).clamp(1, MAX_ASKED),
            Length::Usual => usual.min(MAX_ASKED),
            Length::Dense => (usual * 5).div_ceil(4).min(MAX_ASKED),
        };
        if !(1..=MAX_ASKED).contains(&questions) {
            return Err(Invalid::MockSettings);
        }
        Ok(Self {
            subject,
            chapters,
            notions,
            level: settings.level,
            questions,
            total: format.total.first().ok_or(Invalid::MockSettings)?.value,
            minutes: format.minutes.first().map(|f| f.value),
            format,
        })
    }

    /// Avec les noms actuels de la matière et des chapitres.
    pub(crate) fn brief(&self, subject: String, chapters: Vec<String>) -> Brief {
        Brief {
            subject,
            chapters,
            kinds: self.format.kinds.iter().map(|f| f.value).collect(),
            questions: self.questions,
            total: self.total,
            minutes: self.minutes,
            level: self.level,
        }
    }
}

/// Consigne envoyée pour produire un sujet. Seuls textes : les noms que l'élève a donnés à
/// la matière et aux chapitres. Sans eux, un sujet sans exemple ne porterait sur rien.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Brief {
    pub subject: String,
    pub chapters: Vec<String>,
    /// Du plus fréquent au moins fréquent.
    pub kinds: Vec<QuestionKind>,
    pub questions: usize,
    pub total: Scale,
    pub minutes: Option<u32>,
    pub level: Level,
}

/// Question proposée par une analyse. Jamais crue sur parole : [`composed`] la contrôle, et
/// refuse tout le sujet si un caractère ne s'imprime pas (« ∥ », « ⇌ », flèche de vecteur…).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drafted {
    pub kind: QuestionKind,
    pub statement: Untrusted,
    /// Pour [`QuestionKind::Choice`] seulement.
    pub choices: Vec<Untrusted>,
    /// Réponse attendue. Pour un choix multiple, les bons choix, un par ligne.
    pub answer: Untrusted,
    pub explanation: Untrusted,
    /// Au centième.
    pub points: u32,
    /// Rangs dans les notions de la demande, depuis 0.
    pub notions: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MockQuestion {
    pub kind: QuestionKind,
    pub statement: Untrusted,
    pub choices: Vec<Untrusted>,
    pub answer: Untrusted,
    pub explanation: Untrusted,
    pub points: Scale,
    pub notions: Vec<NotionId>,
}

impl MockQuestion {
    /// Tout ce que l'élève verra de la question.
    fn printed(&self) -> impl Iterator<Item = &str> {
        (std::iter::once(&self.statement).chain(&self.choices)).map(Untrusted::as_untrusted)
    }
}

/// Un énoncé ou un choix plus long n'est pas une question. Les contrôles de texte restent
/// ainsi rapides sur n'importe quelle réponse.
const LONGEST: usize = 10_000;
/// Distance, en octets, où une étiquette cherche sa phrase et sa réponse.
const NEAR: usize = 400;

/// Suite de termes en un seul texte, où une recherche ne coûte que sa longueur.
fn flat(terms: &[String]) -> String {
    terms
        .iter()
        .map(|term| format!("\u{1e}{term}\u{1f}"))
        .collect()
}

fn end_of(text: &str) -> &str {
    let mut at = text.len().saturating_sub(NEAR);
    while !text.is_char_boundary(at) {
        at += 1;
    }
    &text[at..]
}

fn start_of(text: &str) -> &str {
    let mut at = text.len().min(NEAR);
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    &text[..at]
}

/// Mots qui introduisent une solution, sans accents. Les derniers sont aussi des mots
/// ordinaires : ils ne comptent qu'en début de phrase.
const LABELS: [(&str, bool); 11] = [
    ("reponse", false),
    ("reponses", false),
    ("rep.", false),
    ("rep", false),
    ("reponse attendue", false),
    ("reponse correcte", false),
    ("reponse exacte", false),
    ("solution", true),
    ("solutions", true),
    ("correction", true),
    ("corrige", true),
];
/// Entre parenthèses ou crochets, ces mots désignent le bon choix.
const VERDICTS: [&str; 10] = [
    "vrai",
    "juste",
    "exact",
    "correct",
    "correcte",
    "reponse",
    "bonne reponse",
    "reponse correcte",
    "reponse exacte",
    "reponse attendue",
];
/// Débuts des verbes d'une consigne qui propose des réponses ou en décrit la forme.
const OFFERS: [&str; 10] = [
    "coche", "entour", "choisi", "souligne", "barrer", "barrez", "parmi", "redige", "ecrire",
    "ecrivez",
];
/// Mise en forme qu'une analyse peut laisser dans un texte.
const EMPHASIS: [char; 3] = ['*', '_', '`'];

fn trimmed(text: &str) -> &str {
    text.trim_matches(|c: char| !c.is_alphanumeric())
}

/// Une ligne qui commence une partie, « b) » ou « - », et non une réponse.
fn is_part(line: &str) -> bool {
    let line = line.trim_start();
    let mark = line.trim_start_matches(|c: char| c.is_ascii_alphanumeric());
    line.starts_with(['-', '•', '–'])
        || ((1..=2).contains(&(line.len() - mark.len())) && mark.starts_with([')', '.']))
            && mark[1..].starts_with(' ')
}

/// Une case cochée au début d'une ligne.
fn is_ticked(line: &str) -> bool {
    (["[x] ", "(x) "].iter()).any(|tick| line.trim_start().starts_with(tick))
}

/// Un texte imprimé qui annonce la solution : « Réponse : 4 », y compris à la ligne ou en
/// gras, « (correct) » en fin de ligne, une coche. Un blanc à remplir n'annonce rien.
fn announces(text: &str) -> bool {
    let text = plain(text);
    let label = |(word, first): (&str, bool)| {
        text.match_indices(word).any(|(at, _)| {
            let line = end_of(&text[..at]).rsplit('\n').next().unwrap_or("");
            let before =
                line.trim_end_matches(|c: char| c.is_whitespace() || EMPHASIS.contains(&c));
            let placed = if first {
                before.is_empty()
                    || before
                        .ends_with(['.', '?', '!', ':', ';', ')', '(', '[', '-', '–', '—', '#'])
            } else {
                // « Entourer la bonne réponse : 3 ; 4 ; 5 » propose, sans répondre. Seule la
                // phrase de l'étiquette compte : « Écrire 3/4. Réponse : 0,75 » répond.
                let phrase = line.rsplit(['.', '?', '!', ':']).next().unwrap_or("");
                let phrase = words(phrase);
                // « Barre la mauvaise réponse », mais « la barre » est un nom.
                let object = phrase
                    .get(1)
                    .is_some_and(|word| ["la", "le", "les"].contains(&&**word));
                let offers = (object && phrase[0] == "barre")
                    || (phrase.iter()).any(|word| OFFERS.iter().any(|verb| word.starts_with(verb)));
                !line.ends_with(char::is_alphanumeric) && !offers
            };
            let after = start_of(&text[at + word.len()..])
                .trim_start_matches(|c: char| c.is_whitespace() || EMPHASIS.contains(&c));
            let Some(rest) = after.strip_prefix([':', '=']) else {
                return false;
            };
            let here = rest.lines().next().unwrap_or("");
            let given = if here.trim_matches(EMPHASIS).trim().is_empty() {
                (rest.lines().skip(1))
                    .find(|line| !line.trim().is_empty())
                    .filter(|line| !is_part(line))
                    .unwrap_or("")
            } else {
                here
            };
            let blank = ["__", "...", "…", "□"]
                .iter()
                .any(|gap| given.contains(gap));
            placed && !blank && given.contains(char::is_alphanumeric)
        })
    };
    let verdict = |line: &str| {
        let line = line.trim_end_matches(|c: char| !c.is_alphanumeric());
        (line.rsplit_once(['(', '['])).is_some_and(|(_, last)| VERDICTS.contains(&trimmed(last)))
    };
    text.contains(['✓', '✔', '☑', '✅', '☒'])
        || text.lines().any(|line| verdict(line) || is_ticked(line))
        || LABELS.into_iter().any(label)
}

/// Un choix qui se dit bon : « (correct) » à n'importe quelle place, « ← bonne réponse ».
fn boasts(choice: &str) -> bool {
    let text = plain(choice);
    let told = (text.split(['(', '[']).skip(1))
        .filter_map(|rest| rest.split([')', ']']).next())
        .any(|inner| VERDICTS.contains(&trimmed(inner)));
    let named = ["bonne reponse", "reponse correcte", "reponse exacte"];
    // « Aucune bonne réponse » est un choix comme un autre.
    let denied = ["aucune", "toutes", "pas ", "plusieurs"];
    let any = |known: &[&str]| known.iter().any(|word| text.contains(word));
    told || (any(&named) && !any(&denied))
}

/// Un choix mis en forme quand les autres ne le sont pas désigne la réponse. `__init__` et
/// l'opérateur `*` ne sont pas de la mise en forme.
fn stands_out(choices: &[Untrusted]) -> bool {
    let marked = |choice: &Untrusted| {
        let text = choice.as_untrusted().trim();
        // « B. **Quatre**. »
        let text = if is_part(text) {
            text.split_once(' ').map_or(text, |(_, rest)| rest.trim())
        } else {
            text
        };
        let text = text.trim_end_matches(['.', ',', ';']);
        let around = |open: &str, close: &str| {
            text.strip_prefix(open)
                .and_then(|rest| rest.strip_suffix(close))
                .is_some_and(|inner| inner.contains(char::is_alphanumeric))
        };
        let name = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
        around("*", "*")
            || (around("_", "_") && !(text.starts_with("__") && text.chars().all(name)))
            || (["b", "strong", "u", "em", "i", "mark"].iter())
                .any(|tag| around(&format!("<{tag}>"), &format!("</{tag}>")))
    };
    choices.iter().any(marked) && !choices.iter().all(marked)
}

/// Passages entre guillemets, s'ils se referment : un relevé s'y fait, sa réponse y est
/// donc. Le signe des pouces, après un nombre, n'ouvre rien.
fn quotations(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut open: Option<(char, usize)> = None;
    let mut last = ' ';
    for (at, c) in text.char_indices() {
        open = match (open, c) {
            (Some((end, from)), c) if c == end => {
                found.push(&text[from..at]);
                None
            }
            // Un « jamais refermé n'excuse pas ce qui le suit.
            (None | Some(('»', _)), '«') => Some(('»', at + c.len_utf8())),
            (None, '“') => Some(('”', at + c.len_utf8())),
            (None, '"') if !last.is_alphanumeric() => Some(('"', at + 1)),
            (open, _) => open,
        };
        last = c;
    }
    found
}

/// Termes d'un texte sans sa mise en forme. Une étoile collée à un seul mot en est une.
fn unformatted(text: &str) -> Vec<String> {
    let chars: Vec<char> = (text.replace("**", "").replace("__", "")).chars().collect();
    let word =
        |at: Option<usize>| (at.and_then(|at| chars.get(at))).is_some_and(|c| c.is_alphanumeric());
    let kept: String = (chars.iter().enumerate())
        .filter(|(at, c)| match c {
            '`' => false,
            '*' => word(at.checked_sub(1)) == word(Some(at + 1)),
            _ => true,
        })
        .map(|(_, c)| c)
        .collect();
    terms(&kept)
}

fn occurrences(text: &str, run: &str) -> usize {
    text.matches(run).count()
}

/// Vrai si une réponse ou une explication se lit dans un énoncé. Une solution reformulée,
/// citée entre guillemets ou très courte ne se reconnaît pas. Les choix ne comptent pas :
/// le bon y est toujours, et deux questions peuvent proposer les mêmes.
fn leaks(questions: &[MockQuestion]) -> bool {
    let statements: Vec<(String, Vec<String>)> = (questions.iter())
        .map(|q| {
            let text = q.statement.as_untrusted();
            let quoted = quotations(text).into_iter();
            let quoted = quoted.map(|text| flat(&unformatted(text)));
            (flat(&unformatted(text)), quoted.collect())
        })
        .collect();
    // Excusée seulement si elle ne se lit que dans des citations.
    let given = |(text, quoted): &(String, Vec<String>), run: &str| {
        let excused: usize = quoted.iter().map(|text| occurrences(text, run)).sum();
        occurrences(text, run) > excused
    };
    let shown = |secret: &str, spared: Option<usize>| {
        let run = flat(&unformatted(secret));
        words(secret).len() >= TELLING_WORDS
            && (statements.iter().enumerate())
                .any(|(at, text)| Some(at) != spared && given(text, &run))
    };
    questions.iter().enumerate().any(|(index, q)| {
        let answer = q.answer.as_untrusted();
        let given = if q.kind == QuestionKind::Choice {
            answer.lines().any(|line| shown(line, None))
        } else {
            shown(answer, None)
        };
        // Expliquer une affirmation vraie, c'est souvent la redire.
        let own = (q.kind == QuestionKind::TrueFalse).then_some(index);
        given
            || q.printed().any(announces)
            || q.choices.iter().any(|choice| boasts(choice.as_untrusted()))
            || stands_out(&q.choices)
            || shown(q.explanation.as_untrusted(), own)
    })
}

/// Aux espaces près. Signes, accents et majuscules comptent : « 3 + 4 » n'est pas
/// « 3 × 4 », ni « a » « à ».
fn exact(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// La réponse désigne un seul des choix, à la lettre ou sinon aux majuscules et accents près.
fn picks(choices: &[String], answer: &str) -> bool {
    let answer = exact(answer);
    let close = |choice: &&String| plain(choice) == plain(&answer);
    choices.contains(&answer) || choices.iter().filter(close).count() == 1
}

/// Vrai si la moitié au moins de l'énoncé se retrouve mot pour mot dans un exemple.
fn copied(statement: &Untrusted, examples: &HashSet<&[String]>) -> bool {
    let statement = words(statement.as_untrusted());
    let runs = statement.windows(RUN);
    let count = runs.len();
    let found = runs.filter(|run| examples.contains(run));
    count > 0 && found.count() * 2 >= count
}

/// Mots retrouvés sans lesquels un texte n'est pas attribué à un sujet blanc.
const RECOGNIZED: usize = 12;

/// Le texte reprend ce sujet : au moins la moitié de ses énoncés, en mots. Un énoncé de moins
/// de six mots ne prouve rien. Les exemples d'un sujet n'y ressemblent jamais autant : il
/// aurait été refusé.
pub(crate) fn reprints(questions: &[MockQuestion], text: &[String]) -> bool {
    let runs: HashSet<&[String]> = text.windows(RUN).collect();
    let (mut found, mut all) = (0, 0);
    for question in questions {
        let length = words(question.statement.as_untrusted()).len();
        if length >= RUN {
            all += length;
            found += if copied(&question.statement, &runs) {
                length
            } else {
                0
            };
        }
    }
    found >= RECOGNIZED && found * 2 >= all
}

/// Contrôle un sujet reçu, en entier ou pas du tout. Le total est recompté ici : la
/// somme des points doit faire celui du barème demandé, au centième près. Un sujet accepté
/// s'imprime toujours.
pub(crate) fn composed(
    raw: Vec<Drafted>,
    brief: &Brief,
    notions: &[NotionId],
    examples: &[Untrusted],
) -> Result<Vec<MockQuestion>, Cause> {
    let questions = sound(raw, brief, notions, examples).ok_or(Cause::Incompatible)?;
    let all = |q: &MockQuestion| {
        q.printed().all(prints)
            && prints(q.answer.as_untrusted())
            && prints(q.explanation.as_untrusted())
    };
    if questions.iter().all(all) {
        Ok(questions)
    } else {
        Err(Cause::Unprintable)
    }
}

fn sound(
    raw: Vec<Drafted>,
    brief: &Brief,
    notions: &[NotionId],
    examples: &[Untrusted],
) -> Option<Vec<MockQuestion>> {
    if raw.len() != brief.questions {
        return None;
    }
    let length = |text: &Untrusted| text.as_untrusted().len();
    let long = |item: &Drafted| {
        length(&item.statement) > LONGEST || item.choices.iter().any(|c| length(c) > LONGEST)
    };
    let size: usize = (raw.iter())
        .map(|item| {
            let choices: usize = item.choices.iter().map(length).sum();
            length(&item.statement) + choices + length(&item.answer) + length(&item.explanation)
        })
        .sum();
    // D'abord la taille : la suite relit chaque texte plusieurs fois.
    if size > MAX_TEXT_BYTES || raw.iter().any(long) {
        return None;
    }
    let mut questions: Vec<MockQuestion> = Vec::new();
    for item in raw {
        let choices: Vec<String> = (item.choices.iter())
            .map(|choice| exact(choice.as_untrusted()))
            .collect();
        let distinct = (choices.iter().enumerate())
            .all(|(at, choice)| !choice.is_empty() && !choices[..at].contains(choice));
        let offered = if item.kind == QuestionKind::Choice {
            (2..=MAX_CHOICES).contains(&choices.len())
                && (item.answer.as_untrusted().lines()).all(|line| picks(&choices, line))
        } else {
            choices.is_empty()
        };
        let known = brief.kinds.contains(&item.kind);
        let blank = item.statement.is_blank() || item.answer.is_blank();
        if !known || blank || !offered || !distinct {
            return None;
        }
        let mut linked = Vec::new();
        for index in item.notions {
            let notion = notions.get(index)?;
            if !linked.contains(notion) {
                linked.push(notion.clone());
            }
        }
        questions.push(MockQuestion {
            kind: item.kind,
            statement: item.statement,
            choices: item.choices,
            answer: item.answer,
            explanation: item.explanation,
            points: Scale::from_hundredths(item.points).ok()?,
            notions: linked,
        });
    }
    let sum: u32 = questions.iter().map(|q| q.points.hundredths()).sum();
    let examples: Vec<_> = examples.iter().map(|t| words(t.as_untrusted())).collect();
    let runs: HashSet<&[String]> = examples.iter().flat_map(|text| text.windows(RUN)).collect();
    let statements: Vec<Vec<String>> = (questions.iter())
        .map(|q| q.printed().map(exact).collect())
        .collect();
    let repeated = (statements.iter().enumerate()).any(|(at, one)| statements[..at].contains(one));
    let sound = sum == brief.total.hundredths()
        && !repeated
        && !leaks(&questions)
        && !questions.iter().any(|q| copied(&q.statement, &runs));
    sound.then_some(questions)
}

/// Un sujet, vide tant qu'aucune analyse ne l'a rempli. Il ne change plus ensuite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MockExam {
    pub id: MockExamId,
    pub created_utc: i64,
    /// Nom actuel de la matière.
    pub subject: String,
    pub plan: Plan,
    pub questions: Vec<MockQuestion>,
}

/// « 2,5 points ».
fn points(hundredths: u32) -> String {
    let (whole, rest) = (hundredths / 100, hundredths % 100);
    let number = match rest {
        0 => whole.to_string(),
        rest if rest % 10 == 0 => format!("{whole},{}", rest / 10),
        rest => format!("{whole},{rest:02}"),
    };
    let unit = if hundredths < 200 { "point" } else { "points" };
    format!("{number} {unit}")
}

/// Une question telle que l'élève la reçoit : ce type n'a pas de place pour la réponse.
struct Item<'a> {
    kind: QuestionKind,
    points: Scale,
    statement: &'a str,
    choices: Vec<&'a str>,
}

impl Item<'_> {
    /// Lignes à remplir, selon le type et les points seulement : leur nombre ne dit rien
    /// de la réponse.
    fn lines(&self) -> usize {
        let points = usize::try_from(self.points.hundredths().div_ceil(100)).unwrap_or(0);
        match self.kind {
            QuestionKind::Choice | QuestionKind::TrueFalse => 0,
            QuestionKind::Recall => (1 + points).clamp(2, 10),
            QuestionKind::Exercise => (2 + 2 * points).clamp(4, 24),
            QuestionKind::Essay => (6 + 2 * points).clamp(10, 40),
        }
    }
}

struct Paper<'a> {
    subject: String,
    plan: &'a Plan,
    items: Vec<Item<'a>>,
}

impl Paper<'_> {
    fn heading(&self, pdf: &mut Pdf, title: &str) -> Result<(), Invalid> {
        pdf.text(&format!("{title} – {}", self.subject), TITLE)?;
        pdf.gap(2.0);
        let mut facts = format!("Total : {}", points(self.plan.total.hundredths()));
        if let Some(minutes) = self.plan.minutes {
            facts.push_str(&format!(" · Durée : {minutes} min"));
        }
        pdf.text(&facts, BODY)?;
        if let Some(notice) = self.plan.format.notice() {
            pdf.text(notice, SMALL)?;
        }
        pdf.gap(5.0);
        Ok(())
    }

    fn pdf(&self) -> Result<Vec<u8>, Invalid> {
        let mut pdf = Pdf::new("Sujet blanc", DISCLAIMER);
        self.heading(&mut pdf, "Sujet blanc")?;
        for (index, item) in self.items.iter().enumerate() {
            let label = format!("Question {}", index + 1);
            let worth = points(item.points.hundredths());
            pdf.heading(&format!("{label} ({worth})"), STRONG)?;
            pdf.text(item.statement, BODY)?;
            pdf.gap(1.0);
            for choice in &item.choices {
                pdf.choice(choice)?;
            }
            if item.kind == QuestionKind::TrueFalse {
                pdf.choice("Vrai")?;
                pdf.choice("Faux")?;
            }
            pdf.rules(item.lines(), &format!("{label} (suite)"))?;
            pdf.gap(6.0);
        }
        pdf.finish()
    }
}

impl MockExam {
    fn paper(&self) -> Result<Paper<'_>, Invalid> {
        if self.questions.is_empty() {
            return Err(Invalid::NoQuestion);
        }
        Ok(Paper {
            subject: printable(&self.subject),
            plan: &self.plan,
            items: (self.questions.iter())
                .map(|q| Item {
                    kind: q.kind,
                    points: q.points,
                    statement: q.statement.as_untrusted(),
                    choices: q.choices.iter().map(Untrusted::as_untrusted).collect(),
                })
                .collect(),
        })
    }

    /// Sujet à imprimer, avec ses espaces de réponse. Aucune réponse n'y est, ni dans le
    /// texte ni dans les métadonnées. `Unprintable` si un caractère ne s'imprime pas.
    pub fn student_pdf(&self) -> Result<Vec<u8>, Invalid> {
        self.paper()?.pdf()
    }

    /// Corrigé, dans un fichier à part.
    pub fn answer_pdf(&self) -> Result<Vec<u8>, Invalid> {
        let mut pdf = Pdf::new("Corrigé du sujet blanc", DISCLAIMER);
        self.paper()?.heading(&mut pdf, "Corrigé")?;
        let inner = Style {
            indent: 12.0,
            ..BODY
        };
        for (index, q) in self.questions.iter().enumerate() {
            let worth = points(q.points.hundredths());
            pdf.heading(&format!("Question {} ({worth})", index + 1), STRONG)?;
            pdf.text(q.statement.as_untrusted(), BODY)?;
            pdf.gap(1.0);
            pdf.text(
                "Réponse attendue",
                Style {
                    bold: true,
                    ..inner
                },
            )?;
            pdf.text(q.answer.as_untrusted(), inner)?;
            if !q.explanation.is_blank() {
                pdf.text(
                    "Explication",
                    Style {
                        bold: true,
                        ..inner
                    },
                )?;
                pdf.text(q.explanation.as_untrusted(), inner)?;
            }
            pdf.gap(5.0);
        }
        pdf.finish()
    }
}

/// Question et réponse attendue, envoyées avec la copie à corriger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    pub statement: Untrusted,
    pub choices: Vec<Untrusted>,
    pub answer: Untrusted,
    pub points: Scale,
}

impl From<&MockQuestion> for Asked {
    fn from(q: &MockQuestion) -> Self {
        Self {
            statement: q.statement.clone(),
            choices: q.choices.clone(),
            answer: q.answer.clone(),
            points: q.points,
        }
    }
}

/// Correction d'une question par une analyse. Jamais crue sur parole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Graded {
    /// Rang de la question, depuis 0.
    pub question: usize,
    /// Réponse de l'élève, citée de sa copie. Vide s'il n'a rien écrit.
    pub answer: Untrusted,
    pub points: Option<u32>,
    pub explanation: Untrusted,
    pub fault: Option<Fault>,
    pub certainty: Certainty,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mark {
    pub answer: Untrusted,
    /// Au centième. Absents s'ils ne sont pas connus.
    pub points: Option<u32>,
    pub explanation: Untrusted,
    pub fault: Option<Fault>,
    pub certainty: Certainty,
    /// Relue par l'élève.
    pub confirmed: bool,
}

impl Mark {
    /// À remplir par l'élève, ou question que la correction a oubliée.
    pub fn blank() -> Self {
        Self {
            answer: Untrusted::new(""),
            points: None,
            explanation: Untrusted::new(""),
            fault: None,
            certainty: Certainty::Uncertain,
            confirmed: false,
        }
    }

    /// Points comptés dans le total : sûrs, ou confirmés par l'élève.
    pub fn counted(&self) -> Option<u32> {
        (self.points).filter(|_| self.confirmed || self.certainty == Certainty::Sure)
    }

    fn size(&self) -> usize {
        self.answer.as_untrusted().len() + self.explanation.as_untrusted().len()
    }
}

/// Termes d'une copie ou d'une citation, sans les numéros de question en tête de ligne :
/// « 3. » n'est pas la réponse 3.
fn answered(text: &str) -> Vec<String> {
    let bare = |line: &str| {
        let line = line.trim_start().to_owned();
        let rest = line.trim_start_matches(|c: char| c.is_ascii_digit());
        let after = (rest.strip_prefix("°)"))
            .or_else(|| rest.strip_prefix("°."))
            .or_else(|| rest.strip_prefix(['.', ')']));
        match after {
            Some(after) if rest.len() < line.len() && !after.starts_with(char::is_numeric) => {
                after.to_owned()
            }
            _ => line,
        }
    };
    text.lines().flat_map(|line| terms(&bare(line))).collect()
}

/// La citation se lit dans la copie, signes compris. « 3 » n'y est pas si l'élève a écrit
/// « −3 », « 3/4 », « 3° », « 3,5 » ou « ≠ 3 », ni « 10 » s'il a écrit « 10 000 ».
fn cites(copy: &[String], quoted: &[String]) -> bool {
    let value = |term: Option<&String>| {
        term.is_some_and(|term| {
            term.starts_with(|c: char| c.is_numeric()) || term.chars().count() == 1
        })
    };
    let tied =
        |term: Option<&String>, signs: &str| term.is_some_and(|term| signs.contains(term.as_str()));
    (copy.windows(quoted.len().max(1)).enumerate()).any(|(at, window)| {
        let next = copy.get(at + quoted.len());
        let before = at.checked_sub(1).and_then(|at| copy.get(at));
        window == quoted
            && !(value(quoted.first()) && tied(before, "-/^√+×÷<>≤≥≈\u{338}"))
            && !(value(quoted.last()) && tied(next, "/^×÷+-%°"))
    })
}

/// Une correction par question du sujet, dans l'ordre. `None` si la réponse cite une
/// question inconnue, la même deux fois, ou est démesurée. Restent à vérifier : une
/// question oubliée, des points au-dessus du barème, une citation absente de la copie,
/// et des points donnés à une réponse vide.
pub(crate) fn graded(raw: Vec<Graded>, asked: &[Asked], copy: &[Untrusted]) -> Option<Vec<Mark>> {
    let size =
        |item: &Graded| item.answer.as_untrusted().len() + item.explanation.as_untrusted().len();
    if raw.iter().map(size).sum::<usize>() > MAX_TEXT_BYTES {
        return None;
    }
    let copy: Vec<String> = copy
        .iter()
        .flat_map(|t| answered(t.as_untrusted()))
        .collect();
    let mut marks: Vec<Option<Mark>> = vec![None; asked.len()];
    for item in raw {
        let place = marks.get_mut(item.question)?;
        if place.is_some() {
            return None;
        }
        let limit = asked[item.question].points.hundredths();
        let legible = item.certainty != Certainty::Illegible;
        let points = item.points.filter(|points| legible && *points <= limit);
        let quoted = answered(item.answer.as_untrusted());
        let proven = if item.answer.is_blank() {
            points.is_none_or(|points| points == 0)
        } else {
            cites(&copy, &quoted)
        };
        *place = Some(Mark {
            answer: item.answer,
            points,
            explanation: item.explanation,
            fault: item.fault,
            certainty: match item.certainty {
                Certainty::Sure if !proven || points.is_none() => Certainty::Uncertain,
                other => other,
            },
            confirmed: false,
        });
    }
    let marks: Vec<Mark> = (marks.into_iter())
        .map(|mark| mark.unwrap_or_else(Mark::blank))
        .collect();
    Some(marks)
}

/// Contrôle les corrections de l'élève, une par question. Ce qu'il change sans le
/// confirmer reste à vérifier.
pub(crate) fn corrected(
    marks: &[Mark],
    shown: Option<&[Mark]>,
    questions: &[MockQuestion],
) -> Result<Vec<Mark>, Invalid> {
    if marks.len() != questions.len() {
        return Err(Invalid::NoQuestion);
    }
    if marks.iter().map(Mark::size).sum::<usize>() > MAX_TEXT_BYTES {
        return Err(Invalid::TooManyQuestions);
    }
    let over = |(mark, q): (&Mark, &MockQuestion)| mark.points > Some(q.points.hundredths());
    if marks.iter().zip(questions).any(over) {
        return Err(Invalid::Score);
    }
    let kept =
        |index: usize, mark: &Mark| shown.is_some_and(|shown| shown.get(index) == Some(mark));
    Ok((marks.iter().enumerate())
        .map(|(index, mark)| {
            let mut mark = mark.clone();
            if !mark.confirmed && mark.certainty == Certainty::Sure && !kept(index, &mark) {
                mark.certainty = Certainty::Uncertain;
            }
            mark
        })
        .collect())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grading {
    pub author: Author,
    /// Les pages ou le texte ont changé depuis : aucun total n'en est tiré.
    pub outdated: bool,
    /// Une par question du sujet, dans l'ordre.
    pub marks: Vec<Mark>,
}

/// Total indicatif : la somme, refaite ici, des points montrés question par question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Indicative {
    Complete {
        points: u32,
        out_of: Scale,
    },
    /// Rangs des questions à vérifier d'abord. Aucun total partiel n'est donné.
    ToVerify(Vec<usize>),
}

/// Photo d'un sujet blanc rempli.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilledCopy {
    pub document: DocumentId,
    pub mock: MockExam,
    /// À joindre à une correction.
    pub seen: Seen,
    /// Corrections de l'élève, gardées à part de celles de l'analyse.
    pub written: Option<Grading>,
    pub proposed: Option<Grading>,
}

impl FilledCopy {
    /// Les corrections de l'élève si elles sont à jour, sinon celles de l'analyse.
    pub fn current(&self) -> Option<&Grading> {
        [&self.written, &self.proposed]
            .into_iter()
            .flatten()
            .find(|grading| !grading.outdated)
    }

    pub fn total(&self) -> Indicative {
        let marks = self.current().map(|grading| &grading.marks[..]);
        let counted: Vec<Option<u32>> = (0..self.mock.questions.len())
            .map(|index| marks?.get(index)?.counted())
            .collect();
        let missing: Vec<usize> = (counted.iter().enumerate())
            .filter_map(|(index, points)| points.is_none().then_some(index))
            .collect();
        if missing.is_empty() {
            Indicative::Complete {
                points: counted.into_iter().flatten().sum(),
                out_of: self.mock.plan.total,
            }
        } else {
            Indicative::ToVerify(missing)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drafted(statement: &str, answer: &str, points: u32) -> Drafted {
        Drafted {
            kind: QuestionKind::Recall,
            statement: Untrusted::new(statement),
            choices: Vec::new(),
            answer: Untrusted::new(answer),
            explanation: Untrusted::new(""),
            points,
            notions: vec![0],
        }
    }

    fn check(raw: Vec<Drafted>, examples: &[&str]) -> Option<Vec<MockQuestion>> {
        let brief = Brief {
            subject: "Maths".into(),
            chapters: vec!["Suites".into()],
            kinds: vec![QuestionKind::Recall, QuestionKind::Choice],
            questions: raw.len(),
            total: Scale::from_hundredths(1000).unwrap(),
            minutes: None,
            level: Level::Same,
        };
        let examples: Vec<_> = examples.iter().map(|text| Untrusted::new(text)).collect();
        composed(raw, &brief, &[NotionId::new("n")], &examples).ok()
    }

    fn pair(statement: &str, answer: &str) -> Vec<Drafted> {
        vec![
            drafted(statement, answer, 400),
            drafted(
                "Énoncer la règle des signes.",
                "Moins par moins donne plus",
                600,
            ),
        ]
    }

    /// Le total vient d'une addition, pas de ce que l'analyse annonce.
    #[test]
    fn the_points_must_add_up_exactly() {
        assert!(check(pair("Définir une suite.", "Une fonction de N"), &[]).is_some());
        for points in [399, 401, 0, 100_001] {
            let mut raw = pair("Définir une suite.", "Une fonction de N");
            raw[0].points = points;
            assert_eq!(check(raw, &[]), None, "{points}");
        }
    }

    #[test]
    fn a_statement_that_gives_the_answer_is_refused() {
        let answer = "la raison vaut trois cinquièmes";
        for statement in [
            "Sachant que la raison vaut trois cinquièmes, la donner.",
            "Donner la raison. Réponse : 3/5",
            "Donner la raison. (correct)",
            "Donner la raison ✓",
            "Corrigé : multiplier",
            "Donner la raison. Réponse :\n4",
            "Donner la raison. **Réponse** : 4",
            "Donner la raison. **Réponse :** 4",
            "Donner la raison. Réponse = 4",
            "Donner la raison. Rép. : 4",
            "Donner la raison [correct].\nJustifier.",
            "Donner la raison.\nSolution : 4",
            "Donner la raison.\n[x] trois cinquièmes",
            "Écrire 3/4 sous forme décimale. Réponse : 0,75",
            "Barre de 3 m, réponse : 9",
            "Décrire l'expérience. Réponse : elle se trouble.",
            "Rédiger une phrase. Réponse : oui",
            "Calculer le barreau. Réponse : 4",
            "La raison vaut *trois* cinquièmes. Commenter.",
            "Lire « ceci. La raison vaut trois cinquièmes. Puis « cela ».",
            "Calculer 2 + 2. (Solution : 4)",
            "Calculer 2 + 2. [Corrigé : 4]",
            "Résoudre x² = 4. Solutions : -2 et 2",
            "La raison vaut **trois** cinquièmes. Commenter.",
            "Un écran de 15\" existe. La raison vaut trois cinquièmes.",
            "Lire « ceci. La raison vaut trois cinquièmes.",
            "« La raison vaut trois cinquièmes » : la raison vaut trois cinquièmes.",
        ] {
            assert_eq!(check(pair(statement, answer), &[]), None, "{statement}");
        }
        // La réponse d'une question dans l'énoncé de l'autre.
        let other = pair("Moins par moins donne plus : commenter.", answer);
        assert_eq!(check(other, &[]), None);
        assert!(check(pair("Donner la raison. Réponse : ____", answer), &[]).is_some());
        // Énoncés ordinaires, qui ne donnent rien.
        for statement in [
            "On prépare une solution : on dissout 5 g de sel. Quelle est sa masse ?",
            "Concentration de la solution : c = 0,1 mol/L. En déduire n.",
            "Calculer l'aire. Réponse : ____ cm²",
            "Isoler x. Solution : x = ____",
            "a) Calculer f(2). Réponse :\nb) En déduire le signe.",
            "Proposer une correction : « les enfants joue dehors »",
            "Entourer la bonne réponse : 3 ; 4 ; 5",
            "Rédiger la réponse : 5 lignes au maximum",
            "Barre la mauvaise réponse : 3 ; 4 ; 5",
            "Relever le groupe sujet : « la raison vaut trois cinquièmes »",
        ] {
            assert!(check(pair(statement, answer), &[]).is_some(), "{statement}");
        }
        let cited = "Le mot « suite » désigne une fonction";
        assert_eq!(check(pair(&format!("{cited}. Définir."), cited), &[]), None);
        let signs = vec![
            drafted("Développer (x + 2)(x + 3).", "x² + 5x + 6", 500),
            drafted("Factoriser x² − 5x + 6.", "(x − 2)(x − 3)", 500),
        ];
        assert!(check(signs, &[]).is_some());
        let mut explained = pair("Diviser deux termes qui se suivent.", answer);
        explained[1].explanation = Untrusted::new("Diviser deux termes qui se suivent");
        assert_eq!(check(explained, &[]), None);
    }

    /// Une réponse démesurée ou répétitive est jugée sans délai. Un contrôle dont le coût
    /// croît comme le carré du texte prendrait ici plusieurs minutes.
    #[test]
    fn a_huge_text_is_judged_at_once() {
        let spaces = format!("1{}", " ".repeat(MAX_TEXT_BYTES - 2));
        assert_eq!(terms(&spaces), ["1"]);
        assert_eq!(check(pair(&spaces, "a"), &[]), None);
        for text in ["rep:", "reponse ", "a ", "( ", "« "] {
            let text = text.repeat(LONGEST / text.len());
            let example = text.repeat(20);
            let _ = check(pair(&text, &text), &[&example]);
        }
        let asked = Asked::from(&check(pair("Définir.", "R"), &[]).unwrap()[0]);
        let mark = Graded {
            question: 0,
            answer: Untrusted::new(&"a".repeat(MAX_TEXT_BYTES + 1)),
            points: None,
            explanation: Untrusted::new(""),
            fault: None,
            certainty: Certainty::Sure,
        };
        assert_eq!(graded(vec![mark], &[asked], &[]), None);
    }

    #[test]
    fn a_question_taken_from_an_example_is_refused() {
        let statement = "Calculer la somme des dix premiers termes de la suite géométrique";
        let source = format!("1. {}. (4 points)", statement.to_uppercase());
        assert_eq!(check(pair(statement, "1023"), &[&source]), None);
        assert!(check(pair(statement, "1023"), &["Un autre sujet, sans rapport"]).is_some());
        let twice = vec![
            drafted("Citer un pays.", "a", 500),
            drafted("Citer  un pays.", "b", 500),
        ];
        assert_eq!(check(twice, &[]), None);
        // Un signe ou une majuscule change la question.
        for (one, other) in [
            ("Calculer 3 + 4.", "Calculer 3 × 4."),
            ("Résoudre x + 3 = 0.", "Résoudre x − 3 = 0."),
            ("Que vaut m ?", "Que vaut M ?"),
        ] {
            let both = vec![drafted(one, "a", 500), drafted(other, "b", 500)];
            assert!(check(both, &[]).is_some(), "{one}");
        }
    }

    #[test]
    fn choices_hold_the_right_answer() {
        let ask = |choices: &[&str], answer: &str| {
            let mut raw = drafted("Combien font deux et deux ?", answer, 1000);
            raw.kind = QuestionKind::Choice;
            raw.choices = choices.iter().map(|c| Untrusted::new(c)).collect();
            check(vec![raw], &[]).is_some()
        };
        assert!(ask(&["Trois", "Quatre"], "quatre"));
        assert!(ask(&["Trois", "Quatre", "4"], "Quatre\n4"));
        assert!(!ask(&["Trois", "Quatre"], "Cinq"));
        assert!(!ask(&["Quatre"], "Quatre"));
        assert!(!ask(&["Quatre", "Quatre "], "Quatre"));
        assert!(ask(&["a", "à"], "à") && ask(&["m", "M"], "M"));
        assert!(!ask(&["ou", "où"], "OU"));
        for told in [
            "Quatre (correct).",
            "Quatre [correct]",
            "**Quatre**",
            "Quatre ✓",
            "[x] Quatre",
            "Quatre (réponse correcte)",
            "(correct) Quatre",
            "Quatre ← bonne réponse",
            "<b>Quatre</b>",
            "**Quatre**.",
            "__Quatre__",
            "B. **Quatre**",
        ] {
            assert!(!ask(&["Trois", told], told), "{told}");
        }
        assert!(ask(&["**Trois**", "**Quatre**"], "**Quatre**"));
        assert!(ask(&["*", "+", "/"], "*"));
        assert!(ask(&["__init__", "init", "new"], "__init__"));
        assert!(ask(&["Quatre", "Aucune bonne réponse"], "Quatre"));
        // Deux questions peuvent proposer les mêmes choix.
        let same = |statement: &str, answer: &str| {
            let mut raw = drafted(statement, answer, 500);
            raw.kind = QuestionKind::Choice;
            raw.choices = [
                "La suite est strictement croissante",
                "La suite est strictement décroissante",
            ]
            .map(Untrusted::new)
            .into();
            raw
        };
        let twice = vec![
            same("Que dire de u ?", "La suite est strictement croissante"),
            same("Que dire de v ?", "La suite est strictement décroissante"),
        ];
        assert!(check(twice, &[]).is_some());
        assert!(!ask(&["Trois", "Quatre (correct)"], "Quatre (correct)"));
        assert!(!ask(&[], "Quatre"));
        // Le bon choix ne se lit pas non plus dans l'énoncé.
        let mut raw = drafted(
            "La raison vaut trois cinquièmes. Combien ?",
            "la raison vaut trois cinquièmes",
            1000,
        );
        raw.kind = QuestionKind::Choice;
        raw.choices = ["un", "la raison vaut trois cinquièmes"]
            .map(Untrusted::new)
            .into();
        assert_eq!(check(vec![raw.clone()], &[]), None);
        raw.statement = Untrusted::new("Combien ?");
        assert!(check(vec![raw], &[]).is_some());
    }

    #[test]
    fn a_quote_keeps_its_signs() {
        let copy = answered(
            "x = −3 et y ≠ 5, soit 7 + 2\n8. a = 3,5\nb = 3/4\n12) c = 12.5 ; 40\n15°C\n1°) d ≠ 6, 10 000 m\n7° Paris\n1) 72\n2) 725 ; {1 ; 135}\n5° nord\n20  000 ; 30\u{2009}000",
        );
        for (quote, found) in [
            ("x = −3", true),
            ("x = -3", true),
            ("x = 3", false),
            ("3", false),
            ("y = 5", false),
            ("Y ≠ 5", true),
            ("7 × 2", false),
            ("soit 7", false),
            ("soit 7 + 2", true),
            ("a = 3", false),
            ("8. a = 3.5", true),
            ("b = 3", false),
            ("b = 3/4", true),
            ("8", false),
            ("12", false),
            ("40", true),
            ("15°C", true),
            ("25°C", false),
            ("d ≠ 6", true),
            ("6", false),
            ("10", false),
            ("000", false),
            ("10 000 m", true),
            ("7", false),
            ("7° Paris", true),
            ("72", true),
            ("725", true),
            ("135", true),
            ("5° nord", true),
            ("6° nord", false),
            ("20", false),
            ("30 000", true),
            ("", false),
        ] {
            assert_eq!(cites(&copy, &answered(quote)), found, "{quote}");
        }
    }

    #[test]
    fn a_mark_counts_only_if_the_copy_supports_it() {
        let asked = Asked {
            statement: Untrusted::new("Q"),
            choices: Vec::new(),
            answer: Untrusted::new("R"),
            points: Scale::from_hundredths(400).unwrap(),
        };
        let asked = [asked.clone(), asked];
        let copy = [Untrusted::new(
            "1. Une suite, c'est une fonction\n2. x = −3",
        )];
        let raw = |question, answer: &str, points, certainty| Graded {
            question,
            answer: Untrusted::new(answer),
            points,
            explanation: Untrusted::new(""),
            fault: None,
            certainty,
        };
        let sure = Certainty::Sure;
        for (answer, points, certainty, counted) in [
            ("une suite c'est une FONCTION", Some(300), sure, Some(300)),
            ("une limite", Some(300), sure, None),
            ("x = 3", Some(300), sure, None),
            ("x = −3", Some(300), sure, Some(300)),
            ("", Some(0), sure, Some(0)),
            ("", Some(100), sure, None),
            ("une suite", Some(500), sure, None),
            ("une suite", Some(300), Certainty::Uncertain, None),
            ("une suite", Some(300), Certainty::Illegible, None),
        ] {
            let found = graded(vec![raw(0, answer, points, certainty)], &asked, &copy).unwrap();
            assert_eq!(found[0].counted(), counted, "{answer} {points:?}");
            assert_eq!(found[1], Mark::blank());
        }
        let one = || raw(1, "", None, sure);
        assert_eq!(graded(vec![one(), one()], &asked, &copy), None);
        assert_eq!(graded(vec![raw(2, "", None, sure)], &asked, &copy), None);
    }

    #[test]
    fn points_are_written_in_french() {
        for (value, text) in [
            (50, "0,5 point"),
            (100, "1 point"),
            (225, "2,25 points"),
            (1205, "12,05 points"),
            (2000, "20 points"),
        ] {
            assert_eq!(points(value), text);
        }
    }
}
