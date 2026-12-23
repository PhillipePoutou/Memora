//! Copie corrigée (#30) : ce que l'on sait de chaque question, et l'écart avec ce que
//! l'élève disait savoir.
//!
//! Tout ce qui vient de la copie est une donnée : rien ne l'interprète. Une note ne
//! devient jamais un score de J, et rien ici n'écrit la note de l'évaluation.
use super::{
    course::{ChapterId, CourseId, NotionId},
    cycle::{CycleId, Target},
    document::{Certainty, DocumentId, MAX_TEXT_BYTES, PageId, Untrusted},
    engine::Score,
    exam::{Exam, ExamDetails, Outcome, Scale},
    extraction::Assessed,
    history::Entry,
    planning::french,
    profile::Invalid,
    reschedule,
};
use chrono::NaiveDate;
use std::{collections::HashMap, fmt};

/// Bornes et seuils provisoires (docs/decisions.md).
pub const MAX_QUESTIONS: usize = 60;
/// Points de pourcentage entre l'auto-évaluation et la copie.
pub const GAP_POINTS: u8 = 30;
/// Questions comparables sans lesquelles rien n'est conclu.
pub const MIN_QUESTIONS: usize = 2;
/// Une auto-évaluation plus ancienne que cela avant le contrôle n'est pas comparée.
pub const RECENT_DAYS: i64 = 30;
/// Le message de l'écart.
pub const ADVICE: &str = "Essaie de mieux t'évaluer lors de ta prochaine révision";

/// Ce qui a coûté des points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// Le cours manquait.
    Memory,
    /// Le cours était su, mal appliqué ou mal rédigé.
    Method,
    /// Étourderie, consigne mal lue, manque de temps.
    Other,
}

impl Fault {
    pub(crate) const ALL: [Self; 3] = [Self::Memory, Self::Method, Self::Other];

    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Memory => "memory",
            Self::Method => "method",
            Self::Other => "other",
        }
    }
}

/// Une question de la copie, lue par une analyse ou saisie par l'élève.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub label: Untrusted,
    /// Réponse de l'élève.
    pub answer: Untrusted,
    /// Annotation du correcteur.
    pub comment: Untrusted,
    pub explanation: Untrusted,
    /// Au centième, comme le barème. Absents s'ils ne sont pas connus.
    pub points: Option<u32>,
    pub scale: Option<Scale>,
    /// Notions des chapitres de l'évaluation.
    pub notions: Vec<NotionId>,
    pub fault: Option<Fault>,
    /// Celle de la lecture. Une confirmation de l'élève ne l'efface pas.
    pub certainty: Certainty,
    /// Relue par l'élève.
    pub confirmed: bool,
}

/// Ce qui reste à vérifier dans une question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Doubt {
    Uncertain,
    Illegible,
    NoPoints,
    NoScale,
    NoNotion,
    /// Des points perdus sans cause connue.
    NoFault,
    /// Des points perdus sans explication.
    NoExplanation,
}

impl Question {
    /// Points et barème, seulement s'ils sont sûrs ou relus.
    pub fn mark(&self) -> Option<(u32, Scale)> {
        let sure = self.confirmed || self.certainty == Certainty::Sure;
        (self.points.zip(self.scale))
            .filter(|(points, scale)| sure && *points <= scale.hundredths())
    }

    pub fn doubts(&self) -> Vec<Doubt> {
        let lost = (self.points.zip(self.scale)).is_some_and(|(p, s)| p < s.hundredths());
        let read = |certainty| !self.confirmed && self.certainty == certainty;
        [
            (read(Certainty::Uncertain), Doubt::Uncertain),
            (read(Certainty::Illegible), Doubt::Illegible),
            (self.points.is_none(), Doubt::NoPoints),
            (self.scale.is_none(), Doubt::NoScale),
            (self.notions.is_empty(), Doubt::NoNotion),
            (lost && self.fault.is_none(), Doubt::NoFault),
            (lost && self.explanation.is_blank(), Doubt::NoExplanation),
        ]
        .into_iter()
        .filter_map(|(present, doubt)| present.then_some(doubt))
        .collect()
    }

    /// Ce que la question dit de la mémoire : tout juste, ou des points perdus faute de
    /// savoir. Une erreur de méthode, ou sans cause connue, n'en dit rien.
    fn recall(&self) -> Option<(u32, u32)> {
        let (points, scale) = self.mark()?;
        let scale = scale.hundredths();
        (points == scale || self.fault == Some(Fault::Memory)).then_some((points, scale))
    }
}

/// Contrôle les questions de l'élève. Leurs notions se vérifient à l'écriture.
pub fn checked(questions: &[Question]) -> Result<(), Invalid> {
    if questions.is_empty() {
        return Err(Invalid::NoQuestion);
    }
    if !within_bounds(questions) {
        return Err(Invalid::TooManyQuestions);
    }
    let over = |q: &Question| (q.points.zip(q.scale)).is_some_and(|(p, s)| p > s.hundredths());
    if questions.iter().any(over) {
        return Err(Invalid::Score);
    }
    Ok(())
}

fn within_bounds(questions: &[Question]) -> bool {
    let size = |q: &Question| {
        [&q.label, &q.answer, &q.comment, &q.explanation]
            .map(|text| text.as_untrusted().len())
            .iter()
            .sum::<usize>()
    };
    questions.len() <= MAX_QUESTIONS && questions.iter().map(size).sum::<usize>() <= MAX_TEXT_BYTES
}

/// Un nombre écrit à la main, au centième.
pub(crate) fn hundredths(raw: &str) -> Option<u32> {
    let (whole, part) = raw.split_once([',', '.']).unwrap_or((raw, ""));
    if part.len() > 2 || !part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let part: u32 = format!("{part:0<2}").parse().ok()?;
    (whole.parse::<u32>().ok()?.checked_mul(100)?).checked_add(part)
}

/// Notes « points/barème » écrites dans la copie, autant de fois qu'elles y sont. Un
/// nombre isolé, comme un numéro d'exercice, n'en est pas une. Une date non plus.
fn written_marks(texts: &[Untrusted]) -> HashMap<(u32, u32), usize> {
    let mut found = HashMap::new();
    let number = |c: char| c.is_ascii_digit() || matches!(c, ',' | '.');
    for text in texts {
        let mut text = text.as_untrusted().to_lowercase().replace('\u{2044}', "/");
        for unit in ["points", "point", "pts", "pt"] {
            text = text.replace(&format!(" {unit} "), " ");
        }
        let text = text.replace(" sur ", "/");
        let parts: Vec<&str> = text.split('/').map(str::trim).collect();
        // Ce qui suit une barre n'est un barème que s'il n'en précède pas une autre.
        let whole = |part: &str| !part.is_empty() && part.chars().all(number);
        for (index, pair) in parts.windows(2).enumerate() {
            let chained =
                (index > 0 && whole(pair[0])) || (index + 2 < parts.len() && whole(pair[1]));
            let start = pair[0].trim_end_matches(number).len();
            let end = pair[1].len() - pair[1].trim_start_matches(number).len();
            let points = hundredths(&pair[0][start..]);
            let scale = hundredths(pair[1][..end].trim_end_matches([',', '.']));
            if let (false, Some(points), Some(scale)) = (chained, points, scale) {
                *found.entry((points, scale)).or_default() += 1;
            }
        }
    }
    found
}

/// Contrôle une réponse d'analyse, qui peut contenir n'importe quoi. `None` si elle est
/// vide, démesurée ou cite une notion inconnue. Des points ou un barème absents de la
/// copie, ou incohérents, laissent la question à vérifier.
pub(crate) fn questions(
    raw: Vec<Assessed>,
    notions: &[NotionId],
    copy: &[Untrusted],
) -> Option<Vec<Question>> {
    if raw.is_empty() || raw.len() > MAX_QUESTIONS {
        return None;
    }
    let mut questions = Vec::new();
    for item in raw {
        let scale = item.out_of.and_then(|s| Scale::from_hundredths(s).ok());
        let legible = item.certainty != Certainty::Illegible;
        let points =
            (item.points).filter(|p| legible && scale.is_none_or(|scale| *p <= scale.hundredths()));
        let scale = scale.filter(|_| legible);
        let kept = points == item.points && scale.map(Scale::hundredths) == item.out_of;
        let mut linked = Vec::new();
        for index in item.notions {
            let notion = notions.get(index)?;
            if !linked.contains(notion) {
                linked.push(notion.clone());
            }
        }
        questions.push(Question {
            label: item.label,
            answer: item.answer,
            comment: item.comment,
            explanation: item.explanation,
            points,
            scale,
            notions: linked,
            fault: item.fault,
            certainty: match item.certainty {
                Certainty::Sure if !kept => Certainty::Uncertain,
                other => other,
            },
            confirmed: false,
        });
    }
    within_bounds(&questions).then(|| cautious(&questions, copy))
}

/// Une note reste à vérifier tant que l'élève ne l'a pas confirmée, même s'il l'a changée
/// lui-même, si la copie ne la porte pas, ou la porte moins de fois qu'il n'y a de
/// questions pour s'en réclamer.
pub(crate) fn cautious(questions: &[Question], copy: &[Untrusted]) -> Vec<Question> {
    let written = written_marks(copy);
    let mark = |q: &Question| q.points.zip(q.scale.map(Scale::hundredths));
    let mut claimed: HashMap<_, usize> = HashMap::new();
    for claim in questions.iter().filter_map(mark) {
        *claimed.entry(claim).or_default() += 1;
    }
    let mut questions = questions.to_vec();
    for question in &mut questions {
        let shown = mark(question).is_none_or(|mark| {
            written
                .get(&mark)
                .is_some_and(|found| *found >= claimed[&mark])
        });
        if !question.confirmed && question.certainty == Certainty::Sure && !shown {
            question.certainty = Certainty::Uncertain;
        }
    }
    questions
}

/// État de la copie tel que l'élève l'a vu, à joindre à sa correction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    /// Propre à chaque rattachement.
    pub(crate) key: String,
    /// Version des questions de l'élève, 0 sans elles.
    pub(crate) version: i64,
    /// Version des questions de l'analyse, 0 sans elles.
    pub(crate) analysis: i64,
    /// `content_version` du document.
    pub(crate) pages: i64,
    /// Version du texte de l'élève, s'il est à jour.
    pub(crate) text: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Author {
    Analysis,
    Student,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Breakdown {
    pub author: Author,
    /// Les pages ou le texte ont changé depuis : rien n'en est déduit.
    pub outdated: bool,
    pub questions: Vec<Question>,
}

/// Total des questions. Il reste à côté de l'évaluation, sans jamais la noter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Total {
    Certain { points: u32, scale: Scale },
    ToVerify,
}

/// Document rattaché à une évaluation, et donc à ses chapitres.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkedCopy {
    pub document: DocumentId,
    pub exam: Exam,
    pub seen: Seen,
    /// Les questions de l'élève si elles sont à jour, sinon celles de l'analyse.
    pub breakdown: Option<Breakdown>,
    /// L'autre liste, s'il y en a une : l'analyse derrière les questions de l'élève,
    /// ou une liste dépassée. Rien n'en est déduit.
    pub hidden: Option<Breakdown>,
    /// L'analyse masquée est arrivée après les questions de l'élève : à signaler.
    pub new_analysis: bool,
    /// Pages sans texte relu par l'élève.
    pub silent_pages: Vec<PageId>,
}

impl MarkedCopy {
    /// Questions dont il est permis de déduire quelque chose.
    pub fn current(&self) -> &[Question] {
        match &self.breakdown {
            Some(found) if !found.outdated => &found.questions,
            _ => &[],
        }
    }

    /// L'élève a enregistré ces questions, à jour, et aucune lecture n'y reste douteuse.
    pub fn is_validated(&self) -> bool {
        let read = |q: &Question| q.confirmed || q.certainty == Certainty::Sure;
        (self.breakdown.as_ref()).is_some_and(|found| found.author == Author::Student)
            && !self.current().is_empty()
            && self.current().iter().all(read)
    }

    /// Certain seulement si chaque question l'est, que leurs barèmes font celui de
    /// l'évaluation, et que rien ne contredit la note déjà reçue.
    pub fn total(&self) -> Total {
        let questions = self.current();
        let read = self.silent_pages.is_empty() || questions.iter().all(|q| q.confirmed);
        let marks: Option<Vec<_>> = questions.iter().map(Question::mark).collect();
        let (Some(marks), Some(scale), true) = (marks, self.exam.details.scale, read) else {
            return Total::ToVerify;
        };
        let points = marks.iter().map(|(points, _)| points).sum();
        let out_of: u32 = marks.iter().map(|(_, scale)| scale.hundredths()).sum();
        let agrees = match self.exam.details.outcome {
            None => true,
            Some(Outcome::Score(received)) => received == points,
            Some(_) => false,
        };
        if out_of == scale.hundredths() && agrees {
            Total::Certain { points, scale }
        } else {
            Total::ToVerify
        }
    }
}

/// Où se range une notion.
pub(crate) struct Place {
    pub notion: NotionId,
    pub course: CourseId,
    pub chapter: ChapterId,
}

impl Place {
    fn is_in(&self, target: &Target) -> bool {
        match target {
            Target::Chapter(id) => self.chapter == *id,
            Target::Course(id) => self.course == *id,
            Target::Notion(id) => self.notion == *id,
        }
    }
}

/// Écart entre la dernière auto-évaluation avant le contrôle et les questions qui
/// portent sur les mêmes notions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gap {
    pub target: Target,
    /// Cycle de l'auto-évaluation.
    pub cycle: CycleId,
    pub declared: Score,
    pub declared_on: NaiveDate,
    /// Questions comparées.
    pub questions: Vec<Untrusted>,
    pub points: u32,
    pub out_of: u32,
    /// Questions sur ces notions laissées de côté : douteuses, ou perdues pour une
    /// autre raison que la mémoire.
    pub set_aside: usize,
}

impl Gap {
    /// Part des points obtenus, arrondie par défaut. Ce n'est pas un score de J.
    pub fn percent(&self) -> u8 {
        let percent = (u64::from(self.points) * 100).checked_div(self.out_of.into());
        percent.and_then(|p| u8::try_from(p).ok()).unwrap_or(0)
    }
}

/// L'explication à montrer avec [`ADVICE`].
impl fmt::Display for Gap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Le {}, tu estimais savoir {} % du cours. Les {} questions comparables de la \
             copie donnent {} % des points.",
            french(self.declared_on),
            self.declared.percent(),
            self.questions.len(),
            self.percent()
        )?;
        match self.set_aside {
            0 => Ok(()),
            1 => f.write_str(" Une question est laissée de côté."),
            many => write!(f, " {many} questions sont laissées de côté."),
        }
    }
}

/// Écarts importants. `entries` sont les séances des chapitres de l'évaluation, par
/// date, et `places` leurs notions.
pub(crate) fn gaps(
    exam: &ExamDetails,
    questions: &[Question],
    places: &[Place],
    entries: &[Entry],
) -> Vec<Gap> {
    let recent = |entry: &&Entry| {
        !entry.is_learning()
            && (1..=RECENT_DAYS).contains(&(exam.date - entry.attempt.date).num_days())
    };
    let mut last: Vec<&Entry> = Vec::new();
    for entry in entries.iter().filter(recent) {
        last.retain(|other| other.target != entry.target);
        last.push(entry);
    }
    (last.into_iter())
        .filter_map(|entry| {
            // Une question à cheval sur une autre partie du cours ne se compare pas.
            let inside =
                |id: &NotionId| (places.iter()).any(|p| p.notion == *id && p.is_in(&entry.target));
            let about: Vec<&Question> = (questions.iter())
                .filter(|q| !q.notions.is_empty() && q.notions.iter().all(inside))
                .collect();
            let compared: Vec<_> = (about.iter())
                .filter_map(|q| q.recall().map(|mark| (q.label.clone(), mark)))
                .collect();
            let points: u32 = compared.iter().map(|(_, (points, _))| points).sum();
            let out_of: u32 = compared.iter().map(|(_, (_, out_of))| out_of).sum();
            let declared = entry.attempt.score;
            let wanted = u64::from(points) * 100 + u64::from(out_of) * u64::from(GAP_POINTS);
            let wide = u64::from(declared.percent()) * u64::from(out_of) >= wanted;
            (compared.len() >= MIN_QUESTIONS && wide).then(|| Gap {
                target: entry.target.clone(),
                cycle: entry.cycle.clone(),
                declared,
                declared_on: entry.attempt.date,
                set_aside: about.len() - compared.len(),
                questions: compared.into_iter().map(|(label, _)| label).collect(),
                points,
                out_of,
            })
        })
        .collect()
}

/// Réponse de l'élève à une proposition. Elle vaut pour le cycle, avec cette copie ou une
/// autre de la même évaluation, tant que le document existe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Refused,
    /// Le J a été avancé, une seule fois.
    Accepted {
        from: NaiveDate,
        to: NaiveDate,
    },
}

/// Un écart, et ce qui est proposé. Deux propositions égales reposent sur les mêmes
/// données : la réponse la recalcule et la compare.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    pub(crate) seen: Seen,
    pub gap: Gap,
    /// Prochain J avancé au premier jour libre, sans changer ni palier ni score. Absent
    /// s'il est déjà proche, commencé, fini ou sans place, ou une fois la réponse donnée.
    pub adaptation: Option<reschedule::Preview>,
    pub decision: Option<Decision>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(points: Option<u32>, out_of: Option<u32>, certainty: Certainty) -> Assessed {
        Assessed {
            label: Untrusted::new("1"),
            answer: Untrusted::new(""),
            comment: Untrusted::new(""),
            explanation: Untrusted::new(""),
            points,
            out_of,
            notions: vec![0, 0],
            fault: None,
            certainty,
        }
    }

    /// T20 : un nombre que la copie ne porte pas n'est jamais une note certaine.
    #[test]
    fn a_mark_is_certain_only_if_the_copy_shows_it() {
        let copy = [Untrusted::new("Ex 1 : 1,5/4. Ex 2 : 2.25 pts sur 3,")];
        let known = [NotionId::new("n")];
        for (points, out_of, certainty, certain) in [
            (Some(150), Some(400), Certainty::Sure, true),
            (Some(225), Some(300), Certainty::Sure, true),
            (Some(150), Some(400), Certainty::Uncertain, false),
            (Some(150), Some(400), Certainty::Illegible, false),
            (Some(175), Some(400), Certainty::Sure, false),
            (Some(100), Some(400), Certainty::Sure, false),
            (Some(200), Some(300), Certainty::Sure, false),
            (Some(150), Some(500), Certainty::Sure, false),
            (Some(400), Some(150), Certainty::Sure, false),
            (Some(150), None, Certainty::Sure, false),
            (Some(150), Some(0), Certainty::Sure, false),
            (None, Some(400), Certainty::Sure, false),
        ] {
            let found = questions(vec![raw(points, out_of, certainty)], &known, &copy).unwrap();
            assert_eq!(found[0].mark().is_some(), certain, "{points:?}/{out_of:?}");
            assert_eq!(found[0].notions, known);
            assert!(certain || !found[0].doubts().is_empty());
        }
    }

    /// Un numéro d'exercice ou une date n'est pas une note, et une note écrite une fois ne
    /// sert pas à deux questions.
    #[test]
    fn each_written_mark_serves_one_question() {
        let marks = |text| written_marks(&[Untrusted::new(text)]);
        assert_eq!(marks("Ex 1 : cours non su, 3 fautes"), HashMap::new());
        assert_eq!(marks("Le 12/01/2026, page 4"), HashMap::new());
        let twice = HashMap::from([((100, 500), 2), ((50, 400), 1)]);
        assert_eq!(marks("a) 1/5, b) 1 / 5. c) 0,5\u{2044}4"), twice);

        let known = [NotionId::new("n")];
        let one = || raw(Some(100), Some(500), Certainty::Sure);
        let certain = |count: usize, text| {
            let found = questions(vec![one(); count], &known, &[Untrusted::new(text)]).unwrap();
            found.iter().filter(|q| q.mark().is_some()).count()
        };
        let once = "Ex 1 : cours non su\nEx 2 : 1/5 faux";
        assert_eq!((certain(1, once), certain(2, once)), (1, 0));
        assert_eq!(certain(2, "1/5 puis 1/5"), 2);
    }

    #[test]
    fn an_impossible_answer_is_refused_whole() {
        let one = || raw(None, None, Certainty::Sure);
        assert_eq!(questions(Vec::new(), &[], &[]), None);
        assert_eq!(questions(vec![one()], &[], &[]), None);
        let known = [NotionId::new("n")];
        let many = vec![one(); MAX_QUESTIONS + 1];
        assert_eq!(questions(many, &known, &[]), None);
        let mut long = one();
        long.explanation = Untrusted::new(&"a".repeat(MAX_TEXT_BYTES));
        assert_eq!(questions(vec![long], &known, &[]), None);
    }
}
