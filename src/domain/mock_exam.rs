//! Sujet blanc (#31) : ce qui est demandé, ce que le code vérifie d'une réponse, les deux
//! PDF, puis la correction de la copie remplie.
//!
//! La note est indicative. Elle ne rejoint ni une évaluation, ni une moyenne, ni un J.
use super::{
    course::{ChapterId, NotionId},
    document::{Certainty, DocumentId, MAX_TEXT_BYTES, Untrusted},
    exam::Scale,
    exam_format::{DISCLAIMER, Format, GENERIC, MAX_ASKED, QuestionKind, plain, words},
    marked_copy::{Author, Fault, Seen},
    pdf::{BODY, Pdf, SMALL, STRONG, Style, TITLE, printable},
    profile::Invalid,
    subject::SubjectId,
};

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
            Length::Light => (usual * 3 / 4).max(1),
            Length::Usual => usual,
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

    pub(crate) fn brief(&self) -> Brief {
        Brief {
            kinds: self.format.kinds.iter().map(|f| f.value).collect(),
            questions: self.questions,
            total: self.total,
            minutes: self.minutes,
            level: self.level,
        }
    }
}

/// Consigne envoyée pour produire un sujet. Aucun texte libre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Brief {
    /// Du plus fréquent au moins fréquent.
    pub kinds: Vec<QuestionKind>,
    pub questions: usize,
    pub total: Scale,
    pub minutes: Option<u32>,
    pub level: Level,
}

/// Question proposée par une analyse. Jamais crue sur parole : [`composed`] la contrôle.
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

fn contains(text: &[String], run: &[String]) -> bool {
    !run.is_empty() && text.windows(run.len()).any(|window| window == run)
}

/// Un texte imprimé qui annonce la solution : « Réponse : 4 », une coche, « (correct) ».
/// « Réponse : ____ » n'annonce rien.
fn announces(text: &str) -> bool {
    let text = plain(text);
    let label = |word: &str| {
        text.match_indices(word).any(|(at, _)| {
            let after = text[at + word.len()..].trim_start();
            let line = after.strip_prefix(':').and_then(|rest| rest.lines().next());
            line.is_some_and(|line| line.contains(char::is_alphanumeric))
        })
    };
    let ends = [
        "(vrai)",
        "(juste)",
        "(correct)",
        "(correcte)",
        "(bonne reponse)",
    ];
    text.contains(['✓', '✔', '☑', '✅'])
        || ends.iter().any(|end| text.trim_end().ends_with(end))
        || [
            "reponse",
            "reponses",
            "reponse attendue",
            "solution",
            "corrige",
            "correction",
        ]
        .into_iter()
        .any(label)
}

/// Vrai si une réponse ou une explication se lit dans ce qui est imprimé pour l'élève.
/// Une solution reformulée ou très courte ne se reconnaît pas.
fn leaks(questions: &[MockQuestion]) -> bool {
    let printed: Vec<Vec<Vec<String>>> = (questions.iter())
        .map(|q| q.printed().map(words).collect())
        .collect();
    let shown = |own: usize, secret: &Untrusted, spare_own: bool| {
        let secret = words(secret.as_untrusted());
        secret.len() >= TELLING_WORDS
            && (printed.iter().enumerate())
                .filter(|(index, _)| !(spare_own && *index == own))
                .flat_map(|(_, texts)| texts)
                .any(|text| contains(text, &secret))
    };
    questions.iter().enumerate().any(|(index, q)| {
        q.printed().any(announces)
            || shown(index, &q.answer, q.kind == QuestionKind::Choice)
            || shown(index, &q.explanation, false)
    })
}

/// Vrai si la moitié au moins de l'énoncé se retrouve mot pour mot dans un exemple.
fn copied(statement: &Untrusted, examples: &[Vec<String>]) -> bool {
    let statement = words(statement.as_untrusted());
    let runs = statement.windows(RUN);
    let count = runs.len();
    let found = runs.filter(|run| examples.iter().any(|text| contains(text, run)));
    count > 0 && found.count() * 2 >= count
}

/// Contrôle un sujet reçu, en entier ou pas du tout. Le total est recompté ici : la
/// somme des points doit faire celui du barème demandé, au centième près.
pub(crate) fn composed(
    raw: Vec<Drafted>,
    brief: &Brief,
    notions: &[NotionId],
    examples: &[Untrusted],
) -> Option<Vec<MockQuestion>> {
    if raw.len() != brief.questions {
        return None;
    }
    let mut questions: Vec<MockQuestion> = Vec::new();
    for item in raw {
        let choices: Vec<String> = (item.choices.iter())
            .map(|choice| plain(choice.as_untrusted().trim()))
            .collect();
        let distinct = (choices.iter().enumerate())
            .all(|(at, choice)| !choice.is_empty() && !choices[..at].contains(choice));
        let offered = if item.kind == QuestionKind::Choice {
            (2..=MAX_CHOICES).contains(&choices.len())
                && (item.answer.as_untrusted().lines())
                    .all(|line| choices.contains(&plain(line.trim())))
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
    let size: usize = (questions.iter())
        .map(|q| {
            q.printed().map(str::len).sum::<usize>()
                + q.answer.as_untrusted().len()
                + q.explanation.as_untrusted().len()
        })
        .sum();
    let examples: Vec<_> = examples.iter().map(|t| words(t.as_untrusted())).collect();
    let statements: Vec<_> = (questions.iter())
        .map(|q| words(q.statement.as_untrusted()))
        .collect();
    let repeated = (statements.iter().enumerate()).any(|(at, one)| statements[..at].contains(one));
    let sound = sum == brief.total.hundredths()
        && size <= MAX_TEXT_BYTES
        && !repeated
        && !leaks(&questions)
        && !questions.iter().any(|q| copied(&q.statement, &examples));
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
        if self.plan.format.is_generic() {
            pdf.text(GENERIC, SMALL)?;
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

/// Une correction par question du sujet, dans l'ordre. `None` si la réponse cite une
/// question inconnue, la même deux fois, ou est démesurée. Restent à vérifier : une
/// question oubliée, des points au-dessus du barème, une citation absente de la copie,
/// et des points donnés à une réponse vide.
pub(crate) fn graded(raw: Vec<Graded>, asked: &[Asked], copy: &[Untrusted]) -> Option<Vec<Mark>> {
    let copy: Vec<String> = copy.iter().flat_map(|t| words(t.as_untrusted())).collect();
    let mut marks: Vec<Option<Mark>> = vec![None; asked.len()];
    for item in raw {
        let place = marks.get_mut(item.question)?;
        if place.is_some() {
            return None;
        }
        let limit = asked[item.question].points.hundredths();
        let legible = item.certainty != Certainty::Illegible;
        let points = item.points.filter(|points| legible && *points <= limit);
        let quoted = words(item.answer.as_untrusted());
        let proven = if item.answer.is_blank() {
            points.is_none_or(|points| points == 0)
        } else {
            contains(&copy, &quoted)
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
    (marks.iter().map(Mark::size).sum::<usize>() <= MAX_TEXT_BYTES).then_some(marks)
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
            kinds: vec![QuestionKind::Recall, QuestionKind::Choice],
            questions: raw.len(),
            total: Scale::from_hundredths(1000).unwrap(),
            minutes: None,
            level: Level::Same,
        };
        let examples: Vec<_> = examples.iter().map(|text| Untrusted::new(text)).collect();
        composed(raw, &brief, &[NotionId::new("n")], &examples)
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
        ] {
            assert_eq!(check(pair(statement, answer), &[]), None, "{statement}");
        }
        // La réponse d'une question dans l'énoncé de l'autre.
        let other = pair("Moins par moins donne plus : commenter.", answer);
        assert_eq!(check(other, &[]), None);
        assert!(check(pair("Donner la raison. Réponse : ____", answer), &[]).is_some());
        let mut explained = pair("Diviser deux termes qui se suivent.", answer);
        explained[1].explanation = Untrusted::new("Diviser deux termes qui se suivent");
        assert_eq!(check(explained, &[]), None);
    }

    #[test]
    fn a_question_taken_from_an_example_is_refused() {
        let statement = "Calculer la somme des dix premiers termes de la suite géométrique";
        let source = format!("1. {}. (4 points)", statement.to_uppercase());
        assert_eq!(check(pair(statement, "1023"), &[&source]), None);
        assert!(check(pair(statement, "1023"), &["Un autre sujet, sans rapport"]).is_some());
        let twice = vec![
            drafted("Citer un pays.", "a", 500),
            drafted("Citer un PAYS", "b", 500),
        ];
        assert_eq!(check(twice, &[]), None);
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
        assert!(!ask(&["Quatre", "quatre"], "Quatre"));
        assert!(!ask(&["Trois", "Quatre (correct)"], "Quatre (correct)"));
        assert!(!ask(&[], "Quatre"));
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
        let copy = [Untrusted::new("1. Une suite, c'est une fonction\n2.")];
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
