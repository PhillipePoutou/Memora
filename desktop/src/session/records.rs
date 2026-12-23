//! J finis, entretien, historique et moyennes. Comme le reste de la session, seuls des
//! appels aux cas d'usage.
use super::{Problem, Session};
use chrono::NaiveDate;
use memora::{
    domain::{
        archive::{Archive, ArchivedCycle, Filter, Reactivation},
        average::{ComputedAverages, Period},
        course::{Chapter, ChapterId, Course, CourseId, Notion},
        cycle::CycleId,
        exam::Exam,
        history::History,
        review::Review,
        subject::{Subject, SubjectId},
    },
    usecases::{
        archives, averages, courses, exams, history,
        maintenance::{self, Relearning},
        review,
    },
};

/// Matières du profil, avec leurs chapitres et leurs cours : de quoi nommer un J.
pub type Catalog = Vec<(Subject, Vec<(Chapter, Vec<Course>)>)>;

/// Le dossier « J finis ».
pub struct ArchiveBoard {
    pub today: NaiveDate,
    pub catalog: Catalog,
    /// Tout le dossier : les filtres proposés en viennent.
    pub all: Vec<ArchivedCycle>,
    /// Ce que le filtre retient.
    pub entries: Vec<ArchivedCycle>,
    /// Anciens cours proposés aujourd'hui.
    pub suggestions: Vec<ArchivedCycle>,
}

/// Un J fini ouvert en lecture.
pub struct Opened {
    pub archive: Archive,
    pub reviews: Vec<Review>,
    /// Notions du cours suivi ou contenant la notion suivie.
    pub notions: Vec<Notion>,
}

pub struct HistoryBoard {
    pub catalog: Catalog,
    /// Matière affichée, absente tant que le profil n'en a aucune.
    pub subject: Option<SubjectId>,
    pub history: History,
}

pub struct Statistics {
    pub today: NaiveDate,
    pub averages: ComputedAverages,
    pub subjects: Vec<Subject>,
    pub exams: Vec<Exam>,
}

impl Session {
    pub fn catalog(&self) -> Result<Catalog, Problem> {
        let owner = self.owner()?;
        let mut catalog = Vec::new();
        for subject in self.subjects()? {
            let mut chapters = Vec::new();
            for chapter in self.chapters(&subject.id)? {
                let courses = courses::courses(&self.store, owner, &chapter.id)?;
                chapters.push((chapter, courses));
            }
            catalog.push((subject, chapters));
        }
        Ok(catalog)
    }

    pub fn archive_board(
        &self,
        filter: &Filter,
        on_holiday: bool,
    ) -> Result<ArchiveBoard, Problem> {
        let owner = self.owner()?;
        Ok(ArchiveBoard {
            today: self.today()?,
            catalog: self.catalog()?,
            all: archives::list(&self.store, owner, &Filter::default())?,
            entries: archives::list(&self.store, owner, filter)?,
            suggestions: maintenance::suggestions(&self.store, owner, self.now(), on_holiday)?,
        })
    }

    pub fn open_archive(&self, id: &CycleId) -> Result<Opened, Problem> {
        let owner = self.owner()?;
        let archive = archives::open(&self.store, owner, id)?;
        let reviews = archive.reviews.iter();
        let reviews = reviews.map(|id| review::review(&self.store, owner, id));
        let reviews = reviews.collect::<Result<_, _>>()?;
        let notions = match &archive.entry.course_id {
            Some(course) => self.notions(course)?,
            None => Vec::new(),
        };
        Ok(Opened {
            archive,
            reviews,
            notions,
        })
    }

    fn notions(&self, course: &CourseId) -> Result<Vec<Notion>, Problem> {
        courses::notions(&self.store, self.owner()?, course)
    }

    /// Rien n'est écrit : la demande est seulement vérifiée.
    pub fn prepare_reactivation(&self, id: &CycleId) -> Result<Reactivation, Problem> {
        archives::prepare_reactivation(&self.store, self.owner()?, id)
    }

    pub fn reactivate(&self, request: &Reactivation) -> Result<(), Problem> {
        maintenance::reactivate(&self.store, self.owner()?, request, self.now()).map(drop)
    }

    pub fn relearning(&self, cycle: &CycleId) -> Result<Option<Relearning>, Problem> {
        maintenance::relearning(&self.store, self.owner()?, cycle)
    }

    pub fn relearn(&self, offer: &Relearning) -> Result<(), Problem> {
        maintenance::relearn(&self.store, self.owner()?, offer, self.now()).map(drop)
    }

    /// Sans matière demandée, ou si elle n'est pas de ce profil, la première.
    pub fn history_board(
        &self,
        subject: Option<&SubjectId>,
        chapter: Option<&ChapterId>,
    ) -> Result<HistoryBoard, Problem> {
        let owner = self.owner()?;
        let catalog = self.catalog()?;
        let found = catalog.iter().find(|(s, _)| Some(&s.id) == subject);
        let subject = found.or(catalog.first()).map(|(s, _)| s.id.clone());
        let history = match &subject {
            Some(subject) => history::read(&self.store, owner, subject, chapter)?,
            None => History::default(),
        };
        Ok(HistoryBoard {
            catalog,
            subject,
            history,
        })
    }

    pub fn statistics(
        &self,
        period: Period,
        until: Option<NaiveDate>,
    ) -> Result<Statistics, Problem> {
        let owner = self.owner()?;
        let averages = averages::averages(&self.store, owner, period, until, self.now())?;
        let window = averages.window;
        Ok(Statistics {
            today: self.today()?,
            exams: exams::agenda(&self.store, owner, window.from, window.to)?,
            subjects: self.subjects()?,
            averages,
        })
    }
}
