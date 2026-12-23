//! Objets échangés avec Swift et Kotlin. Dates civiles au format AAAA-MM-JJ, instants en
//! secondes Unix, identifiants en texte.
use crate::error::{InvalidInput, MemoraError};
use chrono::NaiveDate;
use memora::domain::{
    course::{self, ChapterId, CourseDetails, NotionDetails},
    cycle, engine, group,
    new_course::{self, RequestKey},
    planning, priority, profile, review,
    subject::{self, Coefficient, Difficulty, SubjectId},
};

// Énumérations du cœur, exposées telles quelles : un cas ajouté ou renommé là-bas ne
// compile plus ici.
pub use memora::domain::{
    engine::Reason,
    preferences::{CardSize, Preferences, Theme},
    program::{CollegeGrade, LyceeGrade, LyceeTrack, MedicineStage, Program},
};

#[uniffi::remote(Enum)]
pub enum CollegeGrade {
    Sixieme,
    Cinquieme,
    Quatrieme,
    Troisieme,
}

#[uniffi::remote(Enum)]
pub enum LyceeGrade {
    Seconde,
    Premiere,
    Terminale,
}

#[uniffi::remote(Enum)]
pub enum LyceeTrack {
    Generale,
    Technologique,
    Professionnelle,
}

#[uniffi::remote(Enum)]
pub enum MedicineStage {
    Pass,
    Las,
    /// Année d'études, à partir de 1.
    Year(u8),
}

/// Niveau et filière déclarés.
#[uniffi::remote(Enum)]
pub enum Program {
    College(CollegeGrade),
    Lycee {
        grade: LyceeGrade,
        track: Option<LyceeTrack>,
        specialties: Vec<String>,
    },
    Medicine(MedicineStage),
    Other {
        course: String,
        year: Option<String>,
        modules: Vec<String>,
    },
}

#[uniffi::remote(Enum)]
pub enum CardSize {
    Compact,
    Standard,
    Large,
}

#[uniffi::remote(Enum)]
pub enum Theme {
    Dark,
    Light,
}

#[uniffi::remote(Record)]
pub struct Preferences {
    pub card_size: CardSize,
    pub theme: Theme,
}

// `View` serait ambigu dans tout écran SwiftUI.
pub type PlanningView = planning::View;

/// Étendue du planning autour d'un jour.
#[uniffi::remote(Enum)]
pub enum PlanningView {
    Day,
    /// Du lundi au dimanche.
    Week,
    /// Mois civil.
    Month,
}

/// Motif de la suite décidée ou simulée.
#[uniffi::remote(Enum)]
pub enum Reason {
    /// J0 fait, quel que soit son score.
    Learned,
    /// Zéro : tout est à reprendre depuis J1.
    Forgotten,
    /// Sous le seuil : même palier demain.
    BelowThreshold,
    /// Réussite pendant une reprise, avant le palier perdu : le suivant demain.
    Recovering,
    /// Palier validé : le suivant à son intervalle.
    Passed,
    /// Dernier palier validé.
    Finished,
}

/// Date reçue d'un client, sous la seule forme AAAA-MM-JJ.
pub(crate) fn date(text: &str) -> Result<NaiveDate, MemoraError> {
    let date = text.parse::<NaiveDate>().ok();
    date.filter(|date| date.to_string() == text)
        .ok_or_else(|| profile::Invalid::Date.into())
}

/// Ce que l'élève renseigne de son profil.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ProfileDetails {
    pub name: String,
    /// Demandé à la création. Absent d'un ancien profil.
    pub program: Option<Program>,
    pub establishment: Option<String>,
    /// Nom IANA, comme `Europe/Paris`.
    pub time_zone: String,
    pub preferences: Preferences,
}

impl TryFrom<ProfileDetails> for profile::ProfileDetails {
    type Error = MemoraError;
    fn try_from(details: ProfileDetails) -> Result<Self, MemoraError> {
        let time_zone = details.time_zone.parse();
        Ok(Self {
            name: details.name,
            program: details.program,
            establishment: details.establishment,
            time_zone: time_zone.map_err(|cause| MemoraError::Invalid {
                input: InvalidInput::TimeZone,
                detail: format!("{cause}"),
            })?,
            preferences: details.preferences,
        })
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Profile {
    pub id: String,
    pub version: i64,
    pub details: ProfileDetails,
}

impl From<profile::Profile> for Profile {
    fn from(profile: profile::Profile) -> Self {
        let details = profile.details;
        Self {
            id: profile.id.as_str().to_owned(),
            version: profile.version,
            details: ProfileDetails {
                name: details.name,
                program: details.program,
                establishment: details.establishment,
                time_zone: details.time_zone.name().to_owned(),
                preferences: details.preferences,
            },
        }
    }
}

/// De quoi choisir un profil.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ProfileSummary {
    pub id: String,
    pub name: String,
}

impl From<profile::ProfileSummary> for ProfileSummary {
    fn from(profile: profile::ProfileSummary) -> Self {
        Self {
            id: profile.id.as_str().to_owned(),
            name: profile.name,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SubjectDetails {
    pub name: String,
    /// `#RRVVBB`.
    pub color: String,
    /// Identifiant du catalogue de pictogrammes, `generic` à défaut.
    pub icon: String,
    pub teacher: Option<String>,
    /// En centièmes : 150 vaut un coefficient de 1,5.
    pub coefficient_hundredths: u32,
    /// De 1 à 5.
    pub difficulty: Option<u8>,
}

impl TryFrom<SubjectDetails> for subject::SubjectDetails {
    type Error = MemoraError;
    fn try_from(details: SubjectDetails) -> Result<Self, MemoraError> {
        Ok(Self {
            name: details.name,
            color: details.color.parse()?,
            icon: details.icon.parse()?,
            teacher: details.teacher,
            coefficient: Coefficient::from_hundredths(details.coefficient_hundredths)?,
            difficulty: details.difficulty.map(Difficulty::new).transpose()?,
        })
    }
}

impl From<subject::SubjectDetails> for SubjectDetails {
    fn from(details: subject::SubjectDetails) -> Self {
        Self {
            name: details.name,
            color: details.color.to_string(),
            icon: details.icon.as_str().to_owned(),
            teacher: details.teacher,
            coefficient_hundredths: details.coefficient.hundredths(),
            difficulty: details.difficulty.map(Difficulty::level),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Subject {
    pub id: String,
    pub version: i64,
    pub details: SubjectDetails,
}

impl From<subject::Subject> for Subject {
    fn from(subject: subject::Subject) -> Self {
        Self {
            id: subject.id.as_str().to_owned(),
            version: subject.version,
            details: subject.details.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Chapter {
    pub id: String,
    pub title: String,
}

impl From<course::Chapter> for Chapter {
    fn from(chapter: course::Chapter) -> Self {
        Self {
            id: chapter.id.as_str().to_owned(),
            title: chapter.details.title,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum ChapterChoice {
    Existing {
        id: String,
    },
    /// Le chapitre de la matière qui porte ce titre, sinon un nouveau.
    Titled {
        title: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct NewNotion {
    pub title: String,
    pub difficult: bool,
}

/// Formulaire « Nouveau J ». Rien n'est enregistré avant `create_course`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct NewCourse {
    /// Donnée par `draft_course`. Soumettre deux fois la même clé ne crée rien de plus.
    pub key: String,
    pub subject_id: Option<String>,
    pub chapter: ChapterChoice,
    /// Absent, le cours reprend le titre de son chapitre.
    pub title: Option<String>,
    pub description: Option<String>,
    /// Aussi le jour J0.
    pub date: String,
    pub deadline: Option<String>,
    pub notions: Vec<NewNotion>,
}

impl TryFrom<NewCourse> for new_course::NewCourse {
    type Error = MemoraError;
    fn try_from(form: NewCourse) -> Result<Self, MemoraError> {
        Ok(Self {
            key: RequestKey::new(form.key),
            subject: form.subject_id.map(SubjectId::new),
            chapter: match form.chapter {
                ChapterChoice::Existing { id } => {
                    new_course::ChapterChoice::Existing(ChapterId::new(id))
                }
                ChapterChoice::Titled { title } => new_course::ChapterChoice::Titled(title),
            },
            course: CourseDetails {
                title: form.title,
                description: form.description,
                date: date(&form.date)?,
                deadline: form.deadline.as_deref().map(date).transpose()?,
            },
            notions: form
                .notions
                .into_iter()
                .map(|notion| NotionDetails {
                    title: notion.title,
                    difficult: notion.difficult,
                })
                .collect(),
        })
    }
}

impl From<new_course::NewCourse> for NewCourse {
    fn from(form: new_course::NewCourse) -> Self {
        Self {
            key: form.key.as_str().to_owned(),
            subject_id: form.subject.map(|id| id.as_str().to_owned()),
            chapter: match form.chapter {
                new_course::ChapterChoice::Existing(id) => ChapterChoice::Existing {
                    id: id.as_str().to_owned(),
                },
                new_course::ChapterChoice::Titled(title) => ChapterChoice::Titled { title },
            },
            title: form.course.title,
            description: form.course.description,
            date: form.course.date.to_string(),
            deadline: form.course.deadline.map(|date| date.to_string()),
            notions: form
                .notions
                .into_iter()
                .map(|notion| NewNotion {
                    title: notion.title,
                    difficult: notion.difficult,
                })
                .collect(),
        }
    }
}

/// Palier d'un cycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct Step {
    /// 3 pour J3.
    pub day: i32,
    /// Score minimal pour le valider.
    pub threshold: i32,
    /// Palier d'entretien d'un J fini, à annoncer comme tel.
    pub maintenance: bool,
}

impl From<engine::Step> for Step {
    fn from(step: engine::Step) -> Self {
        Self {
            day: step.day().into(),
            threshold: step.threshold().percent().into(),
            maintenance: step.rules().is_maintenance(),
        }
    }
}

/// Le cours et son J0, créés ensemble.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CreatedCourse {
    pub course_id: String,
    pub chapter_id: String,
    pub cycle: Cycle,
}

impl From<new_course::CreatedCourse> for CreatedCourse {
    fn from(created: new_course::CreatedCourse) -> Self {
        Self {
            course_id: created.course.id.as_str().to_owned(),
            chapter_id: created.course.chapter_id.as_str().to_owned(),
            cycle: created.cycle.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Cycle {
    pub id: String,
    /// Jour J0.
    pub start: String,
    /// Palier visé, ou dernier palier validé d'un cycle fini.
    pub step: Step,
    /// Absente d'un cycle fini.
    pub due: Option<String>,
}

impl From<cycle::Cycle> for Cycle {
    fn from(cycle: cycle::Cycle) -> Self {
        Self {
            id: cycle.id.as_str().to_owned(),
            start: cycle.start.to_string(),
            step: cycle.step.into(),
            due: cycle.due.map(|date| date.to_string()),
        }
    }
}

/// De quoi reconnaître un J sans rien révéler du cours avant l'auto-évaluation.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Card {
    pub cycle_id: String,
    pub subject_name: String,
    pub subject_icon: String,
    pub subject_color: String,
    pub chapter_title: String,
    /// Absente d'un cycle de chapitre.
    pub course_date: Option<String>,
}

impl From<planning::Card> for Card {
    fn from(card: planning::Card) -> Self {
        Self {
            cycle_id: card.cycle_id.as_str().to_owned(),
            subject_name: card.subject_name,
            subject_icon: card.subject_icon.as_str().to_owned(),
            subject_color: card.subject_color.to_string(),
            chapter_title: card.chapter_title,
            course_date: card.course_date.map(|date| date.to_string()),
        }
    }
}

/// Un J à faire aujourd'hui.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DueReview {
    pub card: Card,
    pub step: Step,
    /// Date prévue, passée si le J est en retard.
    pub due: String,
    /// Palier déjà tenté, ou remontée après un zéro. Un simple retard n'en est pas un.
    pub retry: bool,
}

impl From<priority::Item> for DueReview {
    fn from(item: priority::Item) -> Self {
        Self {
            card: item.card.into(),
            step: item.step.into(),
            due: item.due.to_string(),
            retry: item.retry,
        }
    }
}

/// Une bulle : les J d'un même chapitre à faire aujourd'hui.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DueGroup {
    pub chapter_id: String,
    /// Jamais vide, le plus prioritaire en tête.
    pub reviews: Vec<DueReview>,
}

impl From<group::Group> for DueGroup {
    fn from(group: group::Group) -> Self {
        Self {
            chapter_id: group.chapter.as_str().to_owned(),
            reviews: group.items.into_iter().map(Into::into).collect(),
        }
    }
}

/// Ce que l'élève voit avant de s'évaluer.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Sheet {
    pub subject_name: String,
    pub subject_icon: String,
    pub subject_color: String,
    pub chapter_title: String,
    pub description: Option<String>,
    pub step: Step,
    /// Zéro le jour prévu.
    pub late_days: i64,
    /// Un palier perdu après un zéro est à reconquérir.
    pub recovering: bool,
}

impl From<review::Sheet> for Sheet {
    fn from(sheet: review::Sheet) -> Self {
        Self {
            subject_name: sheet.subject_name,
            subject_icon: sheet.subject_icon.as_str().to_owned(),
            subject_color: sheet.subject_color.to_string(),
            chapter_title: sheet.chapter_title,
            description: sheet.description,
            step: sheet.step.into(),
            late_days: match sheet.status {
                review::Status::Due => 0,
                review::Status::Late { days } => days,
            },
            recovering: sheet.recovering,
        }
    }
}

/// Notion de la checklist.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ReviewItem {
    pub notion_id: String,
    pub title: String,
    pub checked: bool,
    pub difficult: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Review {
    pub id: String,
    pub cycle_id: String,
    /// À donner à `finish_review`. Augmente avec le score et les cases.
    pub version: i64,
    /// Absent tant que l'élève ne s'est pas évalué.
    pub score: Option<i32>,
    /// Vide tant qu'un score de la bulle manque dans une `GroupSession`. `check_notion` et
    /// `flag_notion` rendent celle de leur seule séance : l'écran suit `all_scored`.
    pub items: Vec<ReviewItem>,
    /// Part des cases cochées, en pourcentage. Absente sans checklist.
    pub progress: Option<i32>,
}

impl From<review::Review> for Review {
    fn from(review: review::Review) -> Self {
        Self {
            progress: review.progress().map(Into::into),
            id: review.id.as_str().to_owned(),
            cycle_id: review.cycle_id.as_str().to_owned(),
            version: review.version,
            score: review.score.map(|score| score.percent().into()),
            items: review
                .items
                .into_iter()
                .map(|item| ReviewItem {
                    notion_id: item.notion_id.as_str().to_owned(),
                    title: item.title,
                    checked: item.checked,
                    difficult: item.difficult,
                })
                .collect(),
        }
    }
}

/// Séance d'un J, ouverte ou reprise.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Session {
    pub sheet: Sheet,
    pub review: Review,
    /// À donner à `finish_review`, la même si la validation est répétée.
    pub key: String,
}

/// Séances d'une bulle.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct GroupSession {
    pub chapter_id: String,
    /// Tous les scores sont donnés : les checklists sont là.
    pub all_scored: bool,
    /// Une par J, jamais vide.
    pub sessions: Vec<Session>,
}

impl From<group::GroupSession> for GroupSession {
    fn from(group: group::GroupSession) -> Self {
        Self {
            chapter_id: group.chapter.as_str().to_owned(),
            all_scored: group.all_scored(),
            sessions: group
                .sections
                .into_iter()
                .map(|session| Session {
                    sheet: session.sheet.into(),
                    review: session.review.into(),
                    key: session.key.as_str().to_owned(),
                })
                .collect(),
        }
    }
}

/// Résultat d'une séance, avec le palier visé alors.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Attempt {
    /// Date civile réelle.
    pub date: String,
    pub step: Step,
    pub score: i32,
    /// Score au moins égal au seuil.
    pub passed: bool,
}

impl From<engine::Attempt> for Attempt {
    fn from(attempt: engine::Attempt) -> Self {
        Self {
            date: attempt.date.to_string(),
            step: attempt.step.into(),
            score: attempt.score.percent().into(),
            passed: attempt.passed(),
        }
    }
}

/// Prochaine révision d'un cycle.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct NextReview {
    pub step: Step,
    pub due: String,
    /// Palier perdu à reconquérir, pendant une reprise.
    pub lost: Option<Step>,
}

impl From<engine::NextReview> for NextReview {
    fn from(next: engine::NextReview) -> Self {
        Self {
            step: next.step.into(),
            due: next.due.to_string(),
            lost: next.lost.map(Into::into),
        }
    }
}

/// Pourquoi l'intervalle d'un palier validé a cette longueur.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct Adjustment {
    /// Essais antérieurs retenus.
    pub observed: i32,
    /// Coefficient appliqué au délai nominal, en pour cent.
    pub percent: i32,
    /// Jours possibles après l'intervalle ajusté.
    pub window: i32,
    /// Jours retenus entre la séance et la suite.
    pub days: i32,
}

impl From<engine::Adjustment> for Adjustment {
    fn from(adjustment: engine::Adjustment) -> Self {
        Self {
            observed: adjustment.observed.into(),
            percent: adjustment.percent.into(),
            window: adjustment.window.into(),
            days: adjustment.days.into(),
        }
    }
}

/// Ce qu'une séance décide, réelle ou simulée.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Outcome {
    pub attempt: Attempt,
    pub reason: Reason,
    /// Absente quand le cycle est fini.
    pub next: Option<NextReview>,
    /// Seulement pour un palier validé.
    pub adjustment: Option<Adjustment>,
}

impl From<engine::Transition> for Outcome {
    fn from(transition: engine::Transition) -> Self {
        Self {
            attempt: transition.attempt.into(),
            reason: transition.reason,
            next: transition.next.map(Into::into),
            adjustment: transition.adjustment.map(Into::into),
        }
    }
}

/// Sans la checklist : les autres scores de la bulle peuvent encore manquer.
impl From<review::Finished> for Outcome {
    fn from(finished: review::Finished) -> Self {
        Self {
            attempt: finished.attempt.into(),
            reason: finished.reason,
            next: finished.next.map(Into::into),
            adjustment: finished.adjustment.map(Into::into),
        }
    }
}

/// Révision supposée si chaque seuil est atteint. Elle n'a pas de score.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ProjectedReview {
    pub date: String,
    pub step: Step,
}

/// Résultat supposé, jamais enregistré.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Simulation {
    pub outcome: Outcome,
    pub projection: Vec<ProjectedReview>,
    /// Équivalent lu, en français, pour un lecteur d'écran.
    pub text: String,
}

impl From<planning::Simulation> for Simulation {
    fn from(simulation: planning::Simulation) -> Self {
        Self {
            text: simulation.to_string(),
            outcome: simulation.transition.into(),
            projection: simulation
                .projection
                .into_iter()
                .map(|projected| ProjectedReview {
                    date: projected.date.to_string(),
                    step: projected.step.into(),
                })
                .collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum PlanningMark {
    /// Séance faite ce jour-là.
    Done { score: i32 },
    /// Prochaine révision du cycle.
    Planned { recovering: bool },
    /// Prévue plus tôt et pas faite : montrée aujourd'hui.
    Late {
        due: String,
        days: i64,
        recovering: bool,
    },
}

impl From<planning::Mark> for PlanningMark {
    fn from(mark: planning::Mark) -> Self {
        match mark {
            planning::Mark::Done { score } => Self::Done {
                score: score.percent().into(),
            },
            planning::Mark::Planned { recovering } => Self::Planned { recovering },
            planning::Mark::Late {
                due,
                days,
                recovering,
            } => Self::Late {
                due: due.to_string(),
                days,
                recovering,
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PlanningEntry {
    pub card: Card,
    pub step: Step,
    pub mark: PlanningMark,
}

/// Une journée du planning. Vide, elle figure quand même. Les préparations de contrôle
/// ne sont pas encore exposées.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PlanningDay {
    pub date: String,
    pub entries: Vec<PlanningEntry>,
}

impl From<planning::Day> for PlanningDay {
    fn from(day: planning::Day) -> Self {
        Self {
            date: day.date.to_string(),
            entries: day
                .entries
                .into_iter()
                .map(|entry| PlanningEntry {
                    card: entry.card.into(),
                    step: entry.step.into(),
                    mark: entry.mark.into(),
                })
                .collect(),
        }
    }
}
