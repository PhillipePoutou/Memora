//! Import scolaire (MJ-SYNC-002) : lot lu et mis au propre, questions, bilan.
//! Aucun accès au réseau ni à la base.
//!
//! Tout ce qui vient de la source est une saisie non fiable. Ce que Memora ne sait
//! pas représenter sans le déformer est compté, jamais deviné.
use super::{
    exam::{ExamDetails, ExamId, Outcome, Scale},
    subject::{Coefficient, SubjectId, name_key, spaced},
    timetable::{ClockTime, Hours, SlotId},
};
use crate::school::{self, ReadError, Reading, SchoolSource, Unavailable};
use chrono::{Datelike, Days, NaiveDate};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

/// Bornes d'un lot. Au-delà, la source est incomprise.
const MAX_ROWS: usize = 5_000;
const MAX_KEY: usize = 400;
const MAX_LABEL: usize = 120;

/// Référence locale d'un établissement. Elle ne dit rien de son nom ni de son adresse.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SchoolId(String);

impl SchoolId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Établissement déjà relié à un profil, connecté ou non.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct School {
    pub id: SchoolId,
    pub created_utc: i64,
    /// Accord d'un parent déclaré par l'élève, effacé à la déconnexion.
    pub consent_utc: Option<i64>,
    pub connected: bool,
    /// Dernier import enregistré en entier.
    pub last_success_utc: Option<i64>,
}

/// Cours daté, lu et vérifié.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Lesson {
    pub remote: String,
    pub subject: String,
    pub day: NaiveDate,
    pub hours: Hours,
    pub place: Option<String>,
    pub cancelled: Option<bool>,
}

/// Ce que la source donne d'une note.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Received {
    pub outcome: Outcome,
    /// Présent avec des points seulement.
    pub scale: Option<Scale>,
    /// Absent pour un bonus ou une note facultative : Memora ne sait pas les peser,
    /// et les laisse hors des moyennes.
    pub coefficient: Option<Coefficient>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Grade {
    pub remote: String,
    pub subject: String,
    pub day: NaiveDate,
    pub received: Received,
}

/// Tout ce qui a été lu d'un coup. Une lecture ratée ne donne aucun lot.
#[derive(Clone, PartialEq, Eq)]
pub struct Batch {
    pub(crate) lessons: Vec<Lesson>,
    pub(crate) grades: Vec<Grade>,
    /// Libellés des matières citées, par identifiant distant.
    pub(crate) subjects: BTreeMap<String, String>,
    /// Pourquoi l'emploi du temps ou les notes manquent, le cas échéant.
    pub no_lessons: Option<Unavailable>,
    pub no_grades: Option<Unavailable>,
    /// Éléments sans matière ou impossibles à représenter, comme une note au-dessus
    /// de son barème.
    pub skipped: usize,
}

/// Les notes d'un élève restent hors des mises au point.
impl std::fmt::Debug for Batch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Batch(…)")
    }
}

/// Lit la source autour d'aujourd'hui : l'emploi du temps de deux semaines avant à
/// quatre semaines après, les notes depuis un an. Appel bloquant, sans la base. La
/// première erreur arrête tout : aucun lot partiel.
pub fn fetch(source: &dyn SchoolSource, today: NaiveDate) -> Result<Batch, ReadError> {
    let monday = super::timetable::monday_of(today);
    let (from, to) = (monday - Days::new(14), monday + Days::new(34));
    let lessons = source.lessons(&from.to_string(), &to.to_string())?;
    let from = today - Days::new(365);
    let grades = source.grades(&from.to_string(), &today.to_string())?;
    // En dernier : la source peut ne connaître que les matières déjà rencontrées.
    let subjects = source.subjects()?;
    Batch::new(lessons, grades, subjects)
}

fn split<T>(reading: Reading<T>) -> Result<(Vec<T>, Option<Unavailable>), ReadError> {
    match reading {
        Reading::Available(items) if items.len() > MAX_ROWS => Err(ReadError::Incompatible),
        Reading::Available(items) => Ok((items, None)),
        Reading::Unavailable(cause) => Ok((Vec::new(), Some(cause))),
    }
}

fn key(id: &str) -> Option<String> {
    (!id.is_empty() && id.len() <= MAX_KEY).then(|| id.to_owned())
}

fn label(text: &str) -> Option<String> {
    let text: String = spaced(text).chars().take(MAX_LABEL).collect();
    // La coupe peut ne laisser que des signes invisibles.
    let text = spaced(&text);
    (!text.is_empty()).then_some(text)
}

fn date(text: &str) -> Option<NaiveDate> {
    let day: NaiveDate = text.parse().ok()?;
    ((1..=9999).contains(&day.year()) && day.to_string() == text).then_some(day)
}

fn hundredths(value: f64) -> Option<u32> {
    (0.0..=1_000.0)
        .contains(&value)
        .then(|| (value * 100.0).round() as u32)
}

impl Received {
    fn new(grade: &school::Grade) -> Option<Self> {
        let (outcome, scale) = match grade.mark {
            school::Mark::Points { value, out_of } => {
                let scale = Scale::from_hundredths(hundredths(out_of)?).ok()?;
                let points = hundredths(value)?;
                if points > scale.hundredths() {
                    return None;
                }
                (Outcome::Score(points), Some(scale))
            }
            school::Mark::Absent => (Outcome::Absent, None),
            school::Mark::NotGraded => (Outcome::NotGraded, None),
        };
        let weighed = !grade.bonus && !grade.optional;
        let coefficient = grade
            .coefficient
            .filter(|_| weighed)
            .and_then(hundredths)
            .and_then(|value| Coefficient::from_hundredths(value).ok());
        Some(Self {
            outcome,
            scale,
            coefficient,
        })
    }

    fn mark(self) -> (Outcome, Option<Scale>) {
        (self.outcome, self.scale)
    }
}

/// Le résultat d'une évaluation, avec son barème s'il s'agit de points.
fn mark(details: &ExamDetails) -> Option<(Outcome, Option<Scale>)> {
    details.outcome.map(|outcome| {
        let scored = matches!(outcome, Outcome::Score(_));
        (outcome, details.scale.filter(|_| scored))
    })
}

impl Batch {
    fn new(
        lessons: Reading<school::Lesson>,
        grades: Reading<school::Grade>,
        subjects: Reading<school::Subject>,
    ) -> Result<Self, ReadError> {
        let (lessons, no_lessons) = split(lessons)?;
        let (grades, no_grades) = split(grades)?;
        let labels: BTreeMap<String, String> = split(subjects)?
            .0
            .into_iter()
            .filter_map(|s| Some((key(&s.external_id)?, label(&s.label)?)))
            .collect();
        let known = |id: &Option<String>| id.clone().filter(|id| labels.contains_key(id));
        let total = lessons.len() + grades.len();
        let mut seen = BTreeSet::new();
        let lessons: Vec<Lesson> = lessons
            .into_iter()
            .filter_map(|l| {
                let time = |text: &str| text.parse::<ClockTime>().ok();
                Some(Lesson {
                    remote: key(&l.external_id)?,
                    subject: known(&l.subject_id)?,
                    day: date(&l.date)?,
                    hours: Hours::new(time(&l.start)?, time(&l.end)?).ok()?,
                    place: l.place.as_deref().and_then(label),
                    cancelled: l.cancelled,
                })
            })
            .filter(|l| seen.insert(l.remote.clone()))
            .collect();
        let mut seen = BTreeSet::new();
        let grades: Vec<Grade> = grades
            .into_iter()
            .filter_map(|g| {
                Some(Grade {
                    remote: key(&g.external_id)?,
                    subject: known(&g.subject_id)?,
                    day: date(&g.date)?,
                    received: Received::new(&g)?,
                })
            })
            .filter(|g| seen.insert(g.remote.clone()))
            .collect();
        let cited: BTreeSet<&String> = lessons
            .iter()
            .map(|l| &l.subject)
            .chain(grades.iter().map(|g| &g.subject))
            .collect();
        let subjects = labels
            .iter()
            .filter(|(id, _)| cited.contains(id))
            .map(|(id, label)| (id.clone(), label.clone()))
            .collect();
        Ok(Self {
            skipped: total - lessons.len() - grades.len(),
            subjects,
            lessons,
            grades,
            no_lessons,
            no_grades,
        })
    }
}

/// Même matière à la casse, aux accents et à la ponctuation près.
pub(crate) fn same_subject(a: &str, b: &str) -> bool {
    let folded = |name: &str| -> String {
        let plain: String = name
            .nfkd()
            .filter(|c| !is_combining_mark(*c))
            .flat_map(char::to_lowercase)
            .map(|c| if c.is_alphanumeric() { c } else { ' ' })
            .collect();
        plain.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    let key = folded(a);
    name_key(a) == name_key(b) || (!key.is_empty() && key == folded(b))
}

/// Même mention, ou même note rapportée au barème : 7,5 sur 10 vaut 15 sur 20.
pub(crate) fn same_result(details: &ExamDetails, received: Received) -> bool {
    match (details.outcome, received.outcome) {
        (Some(Outcome::Score(a)), Outcome::Score(b)) => {
            let scale = |s: Option<Scale>| s.map_or(0, |s| u64::from(s.hundredths()));
            u64::from(a) * scale(received.scale) == u64::from(b) * scale(details.scale)
        }
        (local, received) => local == Some(received),
    }
}

/// Valeur à garder : celle reçue, sauf si l'élève a changé la précédente. `true` si
/// sa correction empêche une nouveauté.
pub(crate) fn merged<T: PartialEq + Clone>(local: &T, before: &T, after: &T) -> (T, bool) {
    if local == before {
        (after.clone(), false)
    } else {
        (local.clone(), after != before && after != local)
    }
}

/// Reporte une note sur une évaluation, sans toucher à ce que l'élève a corrigé.
/// `before` est la valeur du dernier import, absente à la première association.
pub(crate) fn merge_grade(
    details: &ExamDetails,
    before: Option<(NaiveDate, Received)>,
    day: NaiveDate,
    after: Received,
) -> (ExamDetails, bool) {
    let mut details = details.clone();
    let received = before.map(|(_, received)| received);
    let local = mark(&details);
    let (new, mut kept) = merged(&local, &received.map(Received::mark), &Some(after.mark()));
    if details.state == super::exam::ExamState::Cancelled {
        kept = received.map(Received::mark) != Some(after.mark());
    } else if new != local
        && let Some((outcome, scale)) = new
    {
        details.outcome = Some(outcome);
        details.scale = scale.or(details.scale);
    }
    let (coefficient, corrected) = merged(
        &details.coefficient,
        &received.and_then(|r| r.coefficient),
        &after.coefficient,
    );
    details.coefficient = coefficient;
    // La date saisie par l'élève pour sa propre évaluation reste la sienne.
    if let Some((before, _)) = before {
        details.date = merged(&details.date, &before, &day).0;
    }
    (details, kept || corrected)
}

/// Ce que l'élève doit trancher avant que l'import écrive quoi que ce soit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Question {
    /// Matière sans équivalent évident : l'associer à une matière du profil, la créer
    /// ou l'écarter.
    Subject { remote: String, label: String },
    /// Note qui ressemble à une évaluation déjà là, ou qui remplace peut-être une
    /// autre note du même jour.
    Grade {
        remote: String,
        subject: SubjectId,
        day: NaiveDate,
        received: Received,
        /// Évaluations possibles. Peut être vide.
        candidates: Vec<ExamId>,
    },
    /// Créneau saisi que des cours lus chevauchent sans avoir les mêmes heures.
    Slot {
        slot: SlotId,
        /// Premier cours concerné.
        day: NaiveDate,
        hours: Hours,
        lessons: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubjectChoice {
    Link(SubjectId),
    Create,
    /// Ni ses cours ni ses notes ne sont importés. Un autre choix, plus tard, la
    /// reprend.
    Ignore,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GradeChoice {
    /// C'est cette évaluation, parmi celles proposées.
    Same(ExamId),
    New,
    Ignore,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotChoice {
    /// Ce sont les mêmes cours : le créneau saisi reste tel quel et ne reçoit que
    /// les annulations.
    Follow,
    /// Les cours lus s'ajoutent à côté.
    Separate,
}

/// Réponses, par identifiant distant ou par créneau. Une réponse devenue sans objet
/// est ignorée.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choices {
    pub subjects: HashMap<String, SubjectChoice>,
    pub grades: HashMap<String, GradeChoice>,
    pub slots: HashMap<SlotId, SlotChoice>,
}

/// Matière reliée par cet import, à montrer pour confirmation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Matched {
    pub label: String,
    pub subject: SubjectId,
    pub name: String,
    pub created: bool,
}

/// Ce que l'import change. Un second import identique ne compte rien, sauf
/// `ignored_subjects`, `uncertain`, `skipped` et les indisponibilités.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    pub subjects: Vec<Matched>,
    /// Identifiant distant et libellé des matières écartées par l'élève.
    pub ignored_subjects: Vec<(String, String)>,
    pub lessons_added: usize,
    /// Cours lus reconnus dans un créneau saisi par l'élève.
    pub lessons_linked: usize,
    pub lessons_updated: usize,
    pub cancelled: usize,
    pub restored: usize,
    pub grades_added: usize,
    /// Notes reportées sur une évaluation saisie par l'élève.
    pub grades_linked: usize,
    pub grades_updated: usize,
    /// Nouveautés laissées de côté au profit d'une correction de l'élève.
    pub kept: usize,
    /// À vérifier : cours dont la source ne dit pas s'ils ont lieu, qui ont changé de
    /// jour, ou qu'elle annule alors qu'un autre établissement du profil les maintient.
    pub uncertain: usize,
    pub skipped: usize,
    pub no_lessons: Option<Unavailable>,
    pub no_grades: Option<Unavailable>,
}

/// Essai complet de l'import. Il n'est enregistré que sans aucune question.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Trial {
    pub report: Report,
    /// D'autres peuvent suivre une fois les matières choisies.
    pub questions: Vec<Question>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subjects_match_across_case_accents_and_punctuation() {
        assert!(same_subject("HISTOIRE-GEOGRAPHIE", "Histoire géographie"));
        assert!(same_subject("++", "++"));
        assert!(!same_subject("++", "--"));
        assert!(!same_subject("MATHS", "Mathématiques"));
    }

    #[test]
    fn only_a_grade_memora_can_hold_is_kept() {
        let grade = |value, out_of, coefficient, bonus| school::Grade {
            external_id: "g".into(),
            subject_id: None,
            date: "2030-01-07".into(),
            mark: school::Mark::Points { value, out_of },
            coefficient,
            bonus,
            optional: false,
        };
        let read = Received::new(&grade(14.255, 20.0, Some(0.5), false)).unwrap();
        assert_eq!(read.scale.unwrap().hundredths(), 2000);
        assert_eq!(read.coefficient.unwrap().hundredths(), 50);
        assert!(matches!(read.outcome, Outcome::Score(1425 | 1426)));
        for coefficient in [Some(0.0), Some(-1.0), Some(f64::NAN), Some(1e300), None] {
            let read = Received::new(&grade(14.0, 20.0, coefficient, false)).unwrap();
            assert_eq!(read.coefficient, None);
        }
        let bonus = Received::new(&grade(2.0, 20.0, Some(1.0), true)).unwrap();
        assert_eq!(bonus.coefficient, None);
        for (value, out_of) in [
            (21.0, 20.0),
            (-1.0, 20.0),
            (f64::NAN, 20.0),
            (0.0, 0.0),
            (1.0, f64::INFINITY),
        ] {
            assert_eq!(Received::new(&grade(value, out_of, None, false)), None);
        }
    }
}
