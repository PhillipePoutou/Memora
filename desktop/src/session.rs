//! Accès aux données : la base ouverte et le profil actif. Seul module à toucher
//! le disque. Les règles restent dans les cas d'usage du cœur.
use chrono::NaiveDate;
use memora::{
    domain::{
        capacity::{Capacity, DayLoad, Task, TaskKind},
        course::{Chapter, ChapterId, NotionId},
        cycle::CycleId,
        engine::{Score, Step},
        exam::{Exam, ExamDetails, ExamId},
        group::{Group, GroupSession},
        help::Help,
        new_course::{CreatedCourse, NewCourse},
        planning::{Day, Entry, Mark, View},
        preferences::Preferences,
        preparation::{self, Preparation, PreparationId, Scheduled},
        profile::{Invalid, Profile, ProfileDetails, ProfileId, ProfileSummary},
        redistribution::Proposal,
        reminder::{Kind, Setting, Settings},
        reschedule::{Postponement, Preview},
        review::{self as reviewing, Finished, Review, ReviewId},
        sound::SoundSettings,
        subject::IconId,
        subject::{Subject, SubjectDetails, SubjectId},
    },
    storage::{Store, StoreError},
    usecases::{
        self,
        capacity::{self, CapacitySettings},
        courses, exams, group, help,
        maintenance::Relearning,
        mascot, new_course, planning, preparations,
        profiles::{self, Profiles},
        redistribution::{self, Outcome},
        reminders, reschedule, review, sounds, subjects,
    },
};
use std::{
    fmt, fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

pub mod backup;
pub mod books;
mod records;
mod school;
mod sheets;
mod supports;
pub use records::{ArchiveBoard, Catalog, HistoryBoard, Opened, Statistics};
pub use school::{BatchCause, TimetableBoard};
pub use supports::Library;

pub const FILE: &str = "memora.sqlite3";

pub type Problem = usecases::Error<StoreError>;

/// Secondes Unix. Les tests donnent la leur pour passer d'un jour à l'autre.
pub type Clock = fn() -> i64;

pub fn system_clock() -> i64 {
    let elapsed = SystemTime::now().duration_since(UNIX_EPOCH);
    elapsed.map_or(0, |t| i64::try_from(t.as_secs()).unwrap_or(i64::MAX))
}

/// Les J du profil, vus du jour courant.
pub struct Agenda {
    pub today: NaiveDate,
    /// J à faire, retards compris : une bulle par chapitre, la plus prioritaire en tête.
    pub groups: Vec<Group>,
    pub done: Vec<Entry>,
    pub upcoming: Vec<Day>,
    /// Préparations du jour, faites ou à faire.
    pub preparations: Vec<DayPreparation>,
    pub has_subject: bool,
}

/// Une préparation d'un jour, et le palier des J du chapitre prévus ce jour : eux seuls
/// font avancer leur cycle.
pub struct DayPreparation {
    pub scheduled: Scheduled,
    pub advancing: Vec<Step>,
}

pub fn day_preparations(day: &Day) -> Vec<DayPreparation> {
    let found = day.preparations.iter().map(|scheduled| DayPreparation {
        advancing: day
            .advancing(scheduled)
            .filter(|entry| !matches!(entry.mark, Mark::Done { .. }))
            .map(|entry| entry.step)
            .collect(),
        scheduled: scheduled.clone(),
    });
    found.collect()
}

/// Les contrôles à venir, et de quoi en saisir un.
pub struct ExamBoard {
    pub today: NaiveDate,
    pub subjects: Vec<(Subject, Vec<Chapter>)>,
    /// Tous, annulés compris, par date, avec leurs préparations.
    pub exams: Vec<(Exam, Vec<Preparation>)>,
}

/// Suite d'une modification de contrôle.
pub enum Saved {
    Done(Exam),
    /// Elle retirerait ces préparations, que l'élève n'a pas encore vues : rien n'est écrit.
    Confirm(Vec<Preparation>),
}

/// La prochaine révision d'un cycle et son dernier déplacement.
pub struct PlannedReview {
    pub today: NaiveDate,
    pub entry: Entry,
    /// Date prévue, passée pour un J en retard.
    pub due: NaiveDate,
    pub moved: Option<Postponement>,
}

/// Une période du planning, vue du jour courant.
pub struct Calendar {
    pub today: NaiveDate,
    pub days: Vec<PlannedDay>,
    /// Vide sans surcharge dans les prochains jours.
    pub overload: Proposal,
}

pub struct PlannedDay {
    pub day: Day,
    /// J à faire et plafond. Absent d'un jour passé, qui n'attend plus rien.
    pub load: Option<DayLoad>,
}

/// Plafonds enregistrés, et de quoi mesurer l'effet d'un changement.
pub struct Limits {
    pub settings: CapacitySettings,
    /// Prochaine révision de chaque cycle.
    pub tasks: Vec<Task>,
    pub today: NaiveDate,
}

/// Séances des J d'un chapitre. Tant qu'un score manque, aucune n'a sa liste ni son aide.
pub struct Bubble {
    pub chapter: ChapterId,
    pub sections: Vec<Section>,
}

/// La séance d'un J dans sa bulle.
pub struct Section {
    pub session: reviewing::Session,
    pub course_date: Option<NaiveDate>,
    /// Proposée au troisième échec de suite.
    pub help: Option<Help>,
    /// Reprise en apprentissage proposée à un entretien en difficulté.
    pub relearning: Option<Relearning>,
}

pub struct Session {
    folder: PathBuf,
    clock: Clock,
    store: Store,
    profiles: Vec<ProfileSummary>,
    current: Option<Profile>,
}

#[derive(Debug)]
pub enum OpenError {
    NoHome,
    Folder(PathBuf, io::Error),
    Store(PathBuf, StoreError),
}

impl Session {
    /// Ouvre ou crée la base, puis le dernier profil utilisé. S'il est illisible,
    /// les autres restent accessibles et l'erreur est rendue à côté.
    pub fn open(folder: Option<&Path>, clock: Clock) -> Result<(Self, Option<Problem>), OpenError> {
        let folder = folder.ok_or(OpenError::NoHome)?;
        create_private(folder).map_err(|e| OpenError::Folder(folder.into(), e))?;
        let file = folder.join(FILE);
        #[cfg(unix)]
        keep_private(&file).map_err(|e| OpenError::Folder(file.clone(), e))?;
        let failed = |e| OpenError::Store(file.clone(), e);
        let store = Store::open(&file).map_err(failed)?;
        let profiles = store.list().map_err(failed)?;
        let active = store.active().map_err(failed)?;
        let (current, problem) = match active.map(|id| store.load(&id)) {
            Some(Ok(profile)) => (profile, None),
            Some(Err(e)) => (None, Some(Problem::Storage(e))),
            None => (None, None),
        };
        let session = Self {
            folder: folder.into(),
            clock,
            store,
            profiles,
            current,
        };
        Ok((session, problem))
    }

    pub fn profiles(&self) -> &[ProfileSummary] {
        &self.profiles
    }

    /// Relit la liste, qu'une autre fenêtre de Memora a pu compléter.
    pub fn refresh(&mut self) -> Result<(), Problem> {
        self.profiles = self.store.list().map_err(Problem::Storage)?;
        Ok(())
    }

    pub fn current(&self) -> Option<&Profile> {
        self.current.as_ref()
    }

    /// Crée un profil puis l'ouvre. Un problème rendu dans `Ok` signifie qu'il est
    /// bien créé, mais pas ouvert : il ne faut pas recommencer.
    pub fn create(&mut self, details: ProfileDetails) -> Result<Option<Problem>, Problem> {
        let created = profiles::create(&self.store, details)?;
        self.profiles.push(ProfileSummary {
            id: created.id.clone(),
            name: created.details.name.clone(),
        });
        Ok(self.switch(&created.id).err())
    }

    /// En cas d'échec, le profil ouvert le reste.
    pub fn switch(&mut self, id: &ProfileId) -> Result<(), Problem> {
        self.current = Some(profiles::switch(&self.store, id)?);
        Ok(())
    }

    /// Sans effet si aucun profil n'est ouvert.
    pub fn set_preferences(&mut self, preferences: Preferences) -> Result<(), Problem> {
        let Some(current) = &self.current else {
            return Ok(());
        };
        let details = ProfileDetails {
            preferences,
            ..current.details.clone()
        };
        match profiles::update(&self.store, &current.id, current.version, details) {
            Ok(saved) => {
                self.current = Some(saved);
                Ok(())
            }
            Err(Problem::Conflict) => {
                // Modifié par une autre fenêtre : montrer l'état enregistré.
                if let Some(latest) = self.store.load(&current.id).map_err(Problem::Storage)? {
                    self.current = Some(latest);
                }
                Err(Problem::Conflict)
            }
            Err(other) => Err(other),
        }
    }

    fn owner(&self) -> Result<&ProfileId, Problem> {
        self.current().map(|p| &p.id).ok_or(Problem::NotFound)
    }

    fn now(&self) -> i64 {
        (self.clock)()
    }

    pub fn subjects(&self) -> Result<Vec<Subject>, Problem> {
        subjects::list(&self.store, self.owner()?)
    }

    pub fn suggested_subjects(&self) -> Result<Vec<SubjectDetails>, Problem> {
        subjects::suggestions(&self.store, self.owner()?)
    }

    pub fn add_subject(&self, details: SubjectDetails) -> Result<Subject, Problem> {
        subjects::create(&self.store, self.owner()?, details)
    }

    /// Seul le pictogramme change. `version` est celle de la matière lue.
    pub fn change_icon(
        &self,
        id: &SubjectId,
        version: i64,
        icon: &IconId,
    ) -> Result<Subject, Problem> {
        let owner = self.owner()?;
        subjects::change_icon(&self.store, owner, id, version, icon.as_str())
    }

    pub fn reminders(&self) -> Result<Settings, Problem> {
        reminders::settings(&self.store, self.owner()?)
    }

    pub fn set_reminder(&self, kind: Kind, setting: Setting) -> Result<(), Problem> {
        reminders::set(&self.store, self.owner()?, kind, setting)
    }

    pub fn sounds(&self) -> Result<SoundSettings, Problem> {
        sounds::settings(&self.store, self.owner()?)
    }

    pub fn set_sounds(&self, settings: SoundSettings) -> Result<(), Problem> {
        sounds::set(&self.store, self.owner()?, settings)
    }

    /// Vrai si la mascotte est montrée.
    pub fn mascot_shown(&self) -> Result<bool, Problem> {
        mascot::shown(&self.store, self.owner()?)
    }

    pub fn show_mascot(&self, shown: bool) -> Result<(), Problem> {
        mascot::show(&self.store, self.owner()?, shown)
    }

    /// Vrai quand plus aucun J n'est à faire aujourd'hui, retards compris.
    pub fn nothing_due(&self) -> Result<bool, Problem> {
        let due = group::due(&self.store, self.owner()?, self.now())?;
        Ok(due.groups.is_empty())
    }

    pub fn chapters(&self, subject: &SubjectId) -> Result<Vec<Chapter>, Problem> {
        courses::chapters(&self.store, self.owner()?, subject)
    }

    pub fn new_course(&self) -> Result<NewCourse, Problem> {
        new_course::draft(&self.store, self.owner()?, self.now())
    }

    pub fn submit_course(&self, form: NewCourse) -> Result<CreatedCourse, Problem> {
        new_course::submit(&self.store, self.owner()?, form)
    }

    /// Jour courant dans le fuseau du profil.
    pub fn today(&self) -> Result<NaiveDate, Problem> {
        let profile = self.current().ok_or(Problem::NotFound)?;
        let today = profile.details.time_zone.date_at(self.now());
        today.ok_or(Problem::Invalid(Invalid::Date))
    }

    pub fn agenda(&self) -> Result<Agenda, Problem> {
        let (owner, now, today) = (self.owner()?, self.now(), self.today()?);
        let mut agenda = Agenda {
            today,
            groups: group::due(&self.store, owner, now)?.groups,
            done: Vec::new(),
            upcoming: planning::upcoming(&self.store, owner, now)?,
            preparations: Vec::new(),
            has_subject: !self.subjects()?.is_empty(),
        };
        for day in planning::view(&self.store, owner, View::Day, today, now)? {
            agenda.preparations.extend(day_preparations(&day));
            let done = |entry: &Entry| matches!(entry.mark, Mark::Done { .. });
            agenda.done.extend(day.entries.into_iter().filter(done));
        }
        Ok(agenda)
    }

    pub fn calendar(&self, view: View, date: Option<NaiveDate>) -> Result<Calendar, Problem> {
        let (owner, now, today) = (self.owner()?, self.now(), self.today()?);
        let days = planning::view(&self.store, owner, view, date.unwrap_or(today), now)?;
        let capacity = capacity::settings(&self.store, owner)?.capacity;
        let days = days.into_iter().map(|day| PlannedDay {
            load: (day.date >= today).then(|| DayLoad {
                date: day.date,
                capacity: capacity.on(day.date),
                tasks: tasks(&day).collect(),
            }),
            day,
        });
        Ok(Calendar {
            today,
            days: days.collect(),
            overload: redistribution::preview(&self.store, owner, now)?,
        })
    }

    /// Rien n'est écrit si la proposition n'est plus d'actualité.
    pub fn accept(&self, proposal: &Proposal) -> Result<Outcome, Problem> {
        redistribution::accept(&self.store, self.owner()?, proposal, self.now())
    }

    pub fn limits(&self) -> Result<Limits, Problem> {
        let (owner, now, today) = (self.owner()?, self.now(), self.today()?);
        let mut days = planning::view(&self.store, owner, View::Day, today, now)?;
        days.extend(planning::upcoming(&self.store, owner, now)?);
        Ok(Limits {
            settings: capacity::settings(&self.store, owner)?,
            tasks: days.iter().flat_map(tasks).collect(),
            today,
        })
    }

    /// `version` est celle des plafonds modifiés.
    pub fn save_limits(&self, version: i64, capacity: &Capacity) -> Result<(), Problem> {
        capacity::save(&self.store, self.owner()?, version, capacity).map(drop)
    }

    pub fn exam_board(&self) -> Result<ExamBoard, Problem> {
        let (owner, today) = (self.owner()?, self.today()?);
        let mut subjects = Vec::new();
        for subject in self.subjects()? {
            let chapters = self.chapters(&subject.id)?;
            subjects.push((subject, chapters));
        }
        let mut board = ExamBoard {
            today,
            subjects,
            exams: Vec::new(),
        };
        // Premier et dernier jours que le cœur accepte.
        let bound = |year, month, day| {
            NaiveDate::from_ymd_opt(year, month, day).ok_or(Problem::Invalid(Invalid::Date))
        };
        let (start, end) = (bound(1, 1, 1)?, bound(9999, 12, 31)?);
        for exam in exams::agenda(&self.store, owner, start, end)? {
            let preparations = preparations::for_exam(&self.store, owner, &exam.id)?;
            board.exams.push((exam, preparations));
        }
        Ok(board)
    }

    pub fn create_exam(&self, details: ExamDetails) -> Result<Exam, Problem> {
        exams::create(&self.store, self.owner()?, details)
    }

    /// N'écrit que si les préparations retirées sont celles que l'élève a lues, `seen`.
    pub fn update_exam(
        &self,
        id: &ExamId,
        version: i64,
        details: ExamDetails,
        seen: &[Preparation],
    ) -> Result<Saved, Problem> {
        let owner = self.owner()?;
        let removed = exams::removed_by_update(&self.store, owner, id, version, details.clone())?;
        if removed != seen && !removed.is_empty() {
            return Ok(Saved::Confirm(removed));
        }
        exams::update(&self.store, owner, id, version, details).map(Saved::Done)
    }

    pub fn propose_preparations(&self, exam: &ExamId) -> Result<preparation::Proposal, Problem> {
        preparations::preview(&self.store, self.owner()?, exam, self.now())
    }

    pub fn accept_preparations(
        &self,
        proposal: &preparation::Proposal,
    ) -> Result<preparations::Outcome, Problem> {
        preparations::accept(&self.store, self.owner()?, proposal, self.now())
    }

    pub fn complete_preparation(&self, id: &PreparationId) -> Result<(), Problem> {
        preparations::complete(&self.store, self.owner()?, id, self.now()).map(drop)
    }

    /// `None` si ce cycle n'a plus de révision à faire.
    pub fn planned_review(&self, cycle: &CycleId) -> Result<Option<PlannedReview>, Problem> {
        let (owner, now, today) = (self.owner()?, self.now(), self.today()?);
        let mut days = planning::view(&self.store, owner, View::Day, today, now)?;
        days.extend(planning::upcoming(&self.store, owner, now)?);
        let found = days.into_iter().find_map(|day| {
            let mut entries = day.entries.into_iter();
            let entry = entries.find(|entry| {
                entry.card.cycle_id == *cycle && !matches!(entry.mark, Mark::Done { .. })
            })?;
            Some((day.date, entry))
        });
        let Some((date, entry)) = found else {
            return Ok(None);
        };
        let due = match entry.mark {
            Mark::Late { due, .. } => due,
            _ => date,
        };
        Ok(Some(PlannedReview {
            today,
            entry,
            due,
            moved: reschedule::current(&self.store, owner, cycle)?,
        }))
    }

    pub fn preview_move(&self, cycle: &CycleId, to: NaiveDate) -> Result<Preview, Problem> {
        reschedule::preview(&self.store, self.owner()?, cycle, to, self.now())
    }

    /// `overrule` seulement quand l'élève a lu les conflits de cet aperçu.
    pub fn confirm_move(
        &self,
        preview: &Preview,
        overrule: bool,
    ) -> Result<reschedule::Outcome, Problem> {
        reschedule::confirm(&self.store, self.owner()?, preview, overrule, self.now())
    }

    pub fn undo_move(&self, cycle: &CycleId, version: i64) -> Result<(), Problem> {
        reschedule::undo(&self.store, self.owner()?, cycle, version).map(drop)
    }

    /// Ouvre ou reprend la séance de chaque J dû du chapitre.
    pub fn open_bubble(&self, chapter: &ChapterId) -> Result<Bubble, Problem> {
        let now = self.now();
        let group = group::open(&self.store, self.owner()?, chapter, now)?;
        self.bubble(group, now)
    }

    /// Confirme le score d'un J et rend la bulle à jour.
    pub fn confirm_score(
        &self,
        chapter: &ChapterId,
        id: &ReviewId,
        score: Score,
    ) -> Result<Bubble, Problem> {
        let now = self.now();
        let group = group::confirm_score(&self.store, self.owner()?, chapter, id, score, now)?;
        self.bubble(group, now)
    }

    fn bubble(&self, group: GroupSession, now: i64) -> Result<Bubble, Problem> {
        let owner = self.owner()?;
        let due = group::due(&self.store, owner, now)?.groups;
        let items = due.iter().flat_map(|group| &group.items);
        let scored = group.all_scored();
        let mut sections = Vec::new();
        for session in group.sections {
            let cycle = &session.review.cycle_id;
            let item = items.clone().find(|item| item.card.cycle_id == *cycle);
            let help = if scored {
                help::for_review(&self.store, owner, &session.review.id, now)?
            } else {
                None
            };
            sections.push(Section {
                relearning: self.relearning(cycle)?,
                course_date: item.and_then(|item| item.card.course_date),
                session,
                help,
            });
        }
        Ok(Bubble {
            chapter: group.chapter,
            sections,
        })
    }

    /// Relire la bulle ensuite : un J du chapitre devenu dû entre-temps masque les listes.
    pub fn check(&self, id: &ReviewId, notion: &NotionId, on: bool) -> Result<Review, Problem> {
        review::check(&self.store, self.owner()?, id, notion, on)
    }

    /// Relire la bulle ensuite, comme après [`Self::check`].
    pub fn flag_difficult(
        &self,
        id: &ReviewId,
        notion: &NotionId,
        on: bool,
    ) -> Result<Review, Problem> {
        review::flag_difficult(&self.store, self.owner()?, id, notion, on)
    }

    pub fn finish_review(&self, session: &reviewing::Session) -> Result<Finished, Problem> {
        let reviewing::Session { review, key, .. } = session;
        let (id, version) = (&review.id, review.version);
        review::finish(&self.store, self.owner()?, id, version, key, self.now())
    }
}

/// J et préparations encore à faire d'une journée : chacun y prend une place.
fn tasks(day: &Day) -> impl Iterator<Item = Task> {
    let reviews = day.entries.iter().filter_map(|entry| {
        let due = match entry.mark {
            Mark::Done { .. } => return None,
            Mark::Planned { .. } => day.date,
            Mark::Late { due, .. } => due,
        };
        Some(Task {
            id: entry.card.cycle_id.as_str().into(),
            due,
            kind: TaskKind::Review,
        })
    });
    let preparations = day
        .preparations
        .iter()
        .map(|scheduled| &scheduled.preparation);
    let preparations = preparations.filter(|p| p.done.is_none()).map(|p| Task {
        id: p.id.as_str().into(),
        due: p.date,
        kind: TaskKind::Preparation,
    });
    reviews.chain(preparations)
}

/// Dossier fermé aux autres comptes de l'ordinateur. Un dossier existant garde ses
/// droits : il peut servir à autre chose. Sous Windows, celui du profil est privé.
fn create_private(folder: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(folder)
}

/// Réserve la base au compte de l'élève, même dans un dossier ouvert à tous. SQLite
/// donne ensuite les mêmes droits à ses fichiers temporaires.
#[cfg(unix)]
fn keep_private(file: &Path) -> io::Result<()> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let mut options = fs::OpenOptions::new();
    match options.write(true).create_new(true).mode(0o600).open(file) {
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            let shared = fs::metadata(file)?.permissions().mode() & 0o077 != 0;
            if shared {
                fs::set_permissions(file, fs::Permissions::from_mode(0o600))?;
            }
            Ok(())
        }
        created => created.map(drop),
    }
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoHome => f.write_str("Le système n'indique aucun dossier personnel."),
            Self::Folder(path, cause) => write!(f, "{} : {cause}", path.display()),
            Self::Store(path, cause) => write!(f, "{} : {cause}", path.display()),
        }
    }
}
