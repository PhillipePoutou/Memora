//! Séance et checklist (MJ-COURSE-003). Données fictives seulement.
mod common;

use common::TempDb;
use memora::{
    domain::{
        course::{ChapterDetails, ChapterId, CourseDetails, CourseId, NotionDetails, NotionId},
        cycle::{CycleId, CycleState, Target},
        engine::{Reason, Score},
        preferences::Preferences,
        profile::{Invalid, ProfileDetails, ProfileId},
        program::{CollegeGrade, Program},
        review::{Finished, Review, Session, Status},
        subject::{PALETTE, SubjectDetails},
    },
    storage::{Store, StoreError},
    usecases::{Error, courses, engine, profiles, review, subjects},
};

/// Midi UTC, le 21 décembre 2026.
const J0: i64 = 1_797_854_400;

/// Le même moment, `days` jours plus tard.
fn on(days: i64) -> i64 {
    J0 + days * 86_400
}

fn score(percent: i64) -> Score {
    Score::new(percent).unwrap()
}

struct Lesson {
    owner: ProfileId,
    chapter: ChapterId,
    course: CourseId,
    notions: Vec<NotionId>,
    cycle: CycleId,
}

fn profile(store: &Store, name: &str) -> ProfileId {
    let details = ProfileDetails {
        name: name.into(),
        program: Some(Program::College(CollegeGrade::Sixieme)),
        establishment: None,
        time_zone: "Europe/Paris".parse().unwrap(),
        preferences: Preferences::default(),
    };
    profiles::create(store, details).unwrap().id
}

/// Un cours de cinq notions, et son cycle au J0 du 21 décembre.
fn lesson(store: &Store, name: &str) -> Lesson {
    let owner = profile(store, name);
    let subject = SubjectDetails::new("Maths", PALETTE[0]);
    let subject = subjects::create(store, &owner, subject).unwrap().id;
    let details = ChapterDetails {
        title: "Fractions".into(),
        description: Some("Chapitre fictif".into()),
    };
    let chapter = courses::create_chapter(store, &owner, &subject, details)
        .unwrap()
        .id;
    let details = CourseDetails {
        description: Some("Additionner deux fractions".into()),
        ..CourseDetails::new("2026-12-21".parse().unwrap())
    };
    let course = courses::create_course(store, &owner, &chapter, details)
        .unwrap()
        .id;
    let notions = ["Un", "Deux", "Trois", "Quatre", "Cinq"]
        .map(|title| {
            let details = NotionDetails::new(title);
            courses::add_notion(store, &owner, &course, details)
                .unwrap()
                .id
        })
        .to_vec();
    let target = Target::Course(course.clone());
    let start = "2026-12-21".parse().unwrap();
    let cycle = courses::open_cycle(store, &owner, &target, start)
        .unwrap()
        .id;
    Lesson {
        owner,
        chapter,
        course,
        notions,
        cycle,
    }
}

impl Lesson {
    fn open(&self, store: &Store, days: i64) -> Session {
        review::open(store, &self.owner, &self.cycle, on(days)).unwrap()
    }

    fn confirm(&self, store: &Store, session: &Session, percent: i64) -> Review {
        review::confirm_score(store, &self.owner, &session.review.id, score(percent)).unwrap()
    }

    fn check(&self, store: &Store, session: &Session, notion: usize) -> Review {
        let id = &session.review.id;
        review::check(store, &self.owner, id, &self.notions[notion], true).unwrap()
    }

    fn finish(
        &self,
        store: &Store,
        session: &Session,
        version: i64,
        days: i64,
    ) -> Result<Finished, Error<StoreError>> {
        let id = &session.review.id;
        review::finish(store, &self.owner, id, version, &session.key, on(days))
    }

    /// Ouvre, s'évalue et termine le jour `days`.
    fn run(&self, store: &Store, days: i64, percent: i64) -> Finished {
        let session = self.open(store, days);
        let version = self.confirm(store, &session, percent).version;
        self.finish(store, &session, version, days).unwrap()
    }

    fn results(&self, store: &Store) -> usize {
        engine::attempts(store, &self.owner, &self.cycle)
            .unwrap()
            .len()
    }

    fn cycle(&self, store: &Store) -> memora::domain::cycle::Cycle {
        courses::cycle(store, &self.owner, &self.cycle).unwrap()
    }
}

#[test]
fn the_sheet_identifies_the_chapter_before_revealing_the_course() {
    let db = TempDb::new("sheet");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store, "A");

    let session = l.open(&store, 0);
    let sheet = &session.sheet;
    assert_eq!(sheet.subject_name, "Maths");
    assert_eq!(sheet.subject_icon.as_str(), "generic");
    assert_eq!(sheet.subject_color, PALETTE[0]);
    assert_eq!((sheet.step.day(), sheet.status), (0, Status::Due));
    assert!(!sheet.recovering);
    assert_eq!(sheet.chapter_title, "Fractions");
    assert_eq!(
        sheet.description.as_deref(),
        Some("Additionner deux fractions")
    );
    // Rien du contenu avant l'auto-évaluation.
    assert_eq!(session.review.score, None);
    assert!(session.review.items.is_empty());
    let id = &session.review.id;
    assert_eq!(
        review::check(&store, &l.owner, id, &l.notions[0], true),
        Err(Error::NotFound)
    );

    let titles: Vec<_> = l
        .confirm(&store, &session, 60)
        .items
        .into_iter()
        .map(|i| (i.title, i.checked))
        .collect();
    assert_eq!(
        titles,
        ["Un", "Deux", "Trois", "Quatre", "Cinq"].map(|t| (t.to_string(), false))
    );
}

#[test]
fn the_sheet_falls_back_to_the_chapter_and_reports_lateness_and_recovery() {
    let db = TempDb::new("late");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store, "A");
    let target = Target::Chapter(l.chapter.clone());
    let start = "2026-12-21".parse().unwrap();
    let chapter = courses::open_cycle(&store, &l.owner, &target, start).unwrap();

    let session = review::open(&store, &l.owner, &chapter.id, on(3)).unwrap();
    assert_eq!(session.sheet.status, Status::Late { days: 3 });
    assert_eq!(
        session.sheet.description.as_deref(),
        Some("Chapitre fictif")
    );

    l.run(&store, 0, 100);
    l.run(&store, 1, 60);
    l.run(&store, 3, 0);
    let sheet = l.open(&store, 4).sheet;
    assert_eq!((sheet.step.day(), sheet.recovering), (1, true));
}

#[test]
fn each_target_lists_its_own_notions() {
    let db = TempDb::new("targets");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store, "A");
    let later = CourseDetails::new("2026-12-22".parse().unwrap());
    let later = courses::create_course(&store, &l.owner, &l.chapter, later)
        .unwrap()
        .id;
    courses::add_notion(&store, &l.owner, &later, NotionDetails::new("Six")).unwrap();
    let start = "2026-12-21".parse().unwrap();
    for (target, expected) in [
        (
            Target::Chapter(l.chapter.clone()),
            &["Un", "Deux", "Trois", "Quatre", "Cinq", "Six"][..],
        ),
        (Target::Course(later), &["Six"]),
        (Target::Notion(l.notions[1].clone()), &["Deux"]),
    ] {
        let cycle = courses::open_cycle(&store, &l.owner, &target, start)
            .unwrap()
            .id;
        let session = review::open(&store, &l.owner, &cycle, J0).unwrap();
        let id = &session.review.id;
        let done = review::confirm_score(&store, &l.owner, id, score(50)).unwrap();
        let titles: Vec<_> = done.items.iter().map(|i| i.title.as_str()).collect();
        assert_eq!(titles, expected);
    }
}

#[test]
fn a_closed_sheet_resumes_its_checklist_without_a_new_self_assessment() {
    let db = TempDb::new("resume");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store, "A");
    let session = l.open(&store, 0);
    l.confirm(&store, &session, 70);
    let checked = l.check(&store, &session, 1);
    drop(store);

    // L'application a été fermée puis rouverte le lendemain.
    let store = Store::open(db.path()).unwrap();
    let resumed = l.open(&store, 1);
    assert_eq!(resumed.review, checked);
    assert_eq!(resumed.review.score, Some(score(70)));
    assert_ne!(resumed.key, session.key);

    let id = &resumed.review.id;
    assert_eq!(
        review::confirm_score(&store, &l.owner, id, score(70)),
        Ok(checked.clone())
    );
    assert_eq!(
        review::confirm_score(&store, &l.owner, id, score(90)),
        Err(Error::Invalid(Invalid::ConfirmedScore))
    );
    assert_eq!(review::review(&store, &l.owner, id), Ok(checked.clone()));
    // La séance est datée du jour où elle est terminée.
    let done = l.finish(&store, &resumed, checked.version, 1).unwrap();
    assert_eq!(done.attempt.date.to_string(), "2026-12-22");
}

#[test]
fn scores_are_recorded_exactly_as_confirmed() {
    for percent in [0, 1, 60, 99, 100] {
        let db = TempDb::new("scores");
        let store = Store::open(db.path()).unwrap();
        let l = lesson(&store, "A");
        let done = l.run(&store, 0, percent);
        assert_eq!(done.review.score, Some(score(percent)));
        assert_eq!(done.attempt.score, score(percent));
        let saved = engine::attempts(&store, &l.owner, &l.cycle).unwrap();
        assert_eq!(saved, [done.attempt]);
    }
}

#[test]
fn an_interruption_validates_no_step() {
    let db = TempDb::new("interrupted");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store, "A");
    let before = l.cycle(&store);

    let session = l.open(&store, 0);
    assert_eq!(l.cycle(&store), before);
    l.confirm(&store, &session, 100);
    for notion in 0..5 {
        l.check(&store, &session, notion);
    }
    l.open(&store, 0);
    assert_eq!(l.cycle(&store), before);
    assert_eq!(l.results(&store), 0);

    // Sans auto-évaluation, rien ne se termine.
    let other = lesson(&store, "B");
    let session = other.open(&store, 0);
    assert_eq!(
        other.finish(&store, &session, session.review.version, 0),
        Err(Error::Invalid(Invalid::MissingRecallScore))
    );
    assert_eq!(other.results(&store), 0);
}

#[test]
fn t11_the_checklist_never_changes_the_score_and_starts_blank_again() {
    let db = TempDb::new("t11");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store, "A");
    let session = l.open(&store, 0);
    assert_eq!(session.review.progress(), None);
    assert_eq!(l.confirm(&store, &session, 80).progress(), Some(0));
    l.check(&store, &session, 0);
    let two = l.check(&store, &session, 3);
    assert_eq!((two.progress(), two.score), (Some(40), Some(score(80))));
    // Cocher une case déjà cochée ne change rien.
    assert_eq!(l.check(&store, &session, 3), two);

    let done = l.finish(&store, &session, two.version, 0).unwrap();
    assert_eq!(done.review.progress(), Some(40));
    assert_eq!(done.attempt.score, score(80));
    assert_eq!(done.next.unwrap().step.day(), 1);

    let next = l.open(&store, 1);
    assert_ne!(next.review.id, session.review.id);
    assert_eq!(next.review.score, None);
    let blank = l.confirm(&store, &next, 80);
    assert_eq!((blank.items.len(), blank.progress()), (5, Some(0)));
    // La séance précédente garde ses cases.
    let first = review::review(&store, &l.owner, &session.review.id).unwrap();
    assert_eq!(first, done.review);
}

#[test]
fn t13_double_validation_two_tabs_and_replay_leave_one_session() {
    let db = TempDb::new("t13");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store, "A");
    let other_tab = Store::open(db.path()).unwrap();

    let first = l.open(&store, 0);
    let second = l.open(&other_tab, 0);
    assert_eq!(first.review.id, second.review.id);
    let version = l.confirm(&store, &first, 80).version;
    let done = l.finish(&store, &first, version, 0).unwrap();
    let after = l.cycle(&store);
    assert_eq!(after.due.unwrap().to_string(), "2026-12-22");

    // Double clic, puis reprise réseau le lendemain, avec la même clé.
    assert_eq!(l.finish(&store, &first, version, 0), Ok(done.clone()));
    assert_eq!(l.finish(&other_tab, &first, version, 1), Ok(done.clone()));
    // L'autre onglet, avec sa propre clé.
    assert_eq!(
        l.finish(&other_tab, &second, version, 0),
        Err(Error::Conflict)
    );
    let id = &second.review.id;
    assert_eq!(
        review::check(&other_tab, &l.owner, id, &l.notions[0], true),
        Err(Error::Conflict)
    );
    assert_eq!(
        review::confirm_score(&other_tab, &l.owner, id, score(80)),
        Err(Error::Conflict)
    );
    assert_eq!(l.results(&store), 1);
    assert_eq!(l.cycle(&store), after);

    // Une clé ne valide pas une seconde séance.
    let next = l.open(&store, 1);
    let version = l.confirm(&store, &next, 80).version;
    let reused = Session {
        key: first.key.clone(),
        ..next
    };
    assert_eq!(l.finish(&store, &reused, version, 1), Err(Error::Conflict));
    assert_eq!(l.results(&store), 1);
}

#[test]
fn a_stale_view_cannot_finish() {
    let db = TempDb::new("stale-view");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store, "A");
    let session = l.open(&store, 0);
    let seen = l.confirm(&store, &session, 80).version;
    let current = l.check(&store, &session, 0).version;
    assert_eq!(l.finish(&store, &session, seen, 0), Err(Error::Conflict));
    assert_eq!(l.results(&store), 0);
    l.finish(&store, &session, current, 0).unwrap();
}

#[test]
fn a_cycle_advanced_elsewhere_makes_the_open_session_obsolete() {
    let db = TempDb::new("obsolete");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store, "A");
    let session = l.open(&store, 0);
    let version = l.confirm(&store, &session, 80).version;
    let cycle = l.cycle(&store);
    engine::complete_step(&store, &l.owner, &l.cycle, cycle.version, J0, score(40)).unwrap();

    assert_eq!(l.finish(&store, &session, version, 0), Err(Error::Conflict));
    assert_eq!(l.results(&store), 1);
    let next = l.open(&store, 1);
    assert_ne!(next.review.id, session.review.id);
    assert_eq!(next.review.score, None);
    assert_eq!(
        review::review(&store, &l.owner, &session.review.id),
        Err(Error::NotFound)
    );
}

#[test]
fn a_difficult_notion_is_proposed_again_without_opening_a_cycle() {
    let db = TempDb::new("difficult");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store, "A");
    let session = l.open(&store, 0);
    let version = l.confirm(&store, &session, 80).version;
    let id = &session.review.id;
    let notion = &l.notions[2];
    let flag = |difficult| review::flag_difficult(&store, &l.owner, id, notion, difficult);

    let flagged = flag(true).unwrap();
    let targeted: Vec<_> = flagged.targeted().iter().map(|i| &i.notion_id).collect();
    assert_eq!(targeted, [notion]);
    // Le signal n'est ni une case ni un score.
    assert_eq!((flagged.version, flagged.progress()), (version, Some(0)));
    flag(true).unwrap();
    let saved = courses::notions(&store, &l.owner, &l.course).unwrap();
    assert_eq!((saved[2].details.difficult, saved[2].version), (true, 2));
    let target = Target::Notion(notion.clone());
    assert_eq!(courses::cycles(&store, &l.owner, &target), Ok(vec![]));

    l.finish(&store, &session, version, 0).unwrap();
    let next = l.open(&store, 1);
    assert_eq!(l.confirm(&store, &next, 80).targeted().len(), 1);
    assert!(
        review::flag_difficult(&store, &l.owner, &next.review.id, notion, false)
            .unwrap()
            .targeted()
            .is_empty()
    );
}

#[test]
fn a_replay_returns_what_was_decided_even_at_the_end_of_the_cycle() {
    let db = TempDb::new("finished");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store, "A");
    // Au seuil : les intervalles restent nominaux.
    for (days, percent) in [
        (0, 0),
        (1, 50),
        (3, 60),
        (7, 70),
        (15, 80),
        (30, 90),
        (60, 95),
    ] {
        l.run(&store, days, percent);
    }
    let session = l.open(&store, 100);
    let version = l.confirm(&store, &session, 100).version;
    let done = l.finish(&store, &session, version, 100).unwrap();
    assert_eq!((done.reason, done.next), (Reason::Finished, None));
    assert_eq!(l.cycle(&store).state, CycleState::Archived);
    assert_eq!(l.finish(&store, &session, version, 101), Ok(done));
    assert_eq!(
        review::open(&store, &l.owner, &l.cycle, on(101)),
        Err(Error::Invalid(Invalid::FinishedCycle))
    );
}

#[test]
fn a_recovery_is_replayed_with_its_lost_step() {
    let db = TempDb::new("lost");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store, "A");
    l.run(&store, 0, 100);
    l.run(&store, 1, 60);
    let session = l.open(&store, 3);
    let version = l.confirm(&store, &session, 0).version;
    let done = l.finish(&store, &session, version, 3).unwrap();
    assert_eq!(done.reason, Reason::Forgotten);
    assert_eq!(done.next.unwrap().lost.unwrap().day(), 3);
    assert_eq!(l.finish(&store, &session, version, 3), Ok(done));
}

#[test]
fn early_and_unknown_sessions_are_refused() {
    let db = TempDb::new("refused");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store, "A");
    assert_eq!(
        review::open(&store, &l.owner, &l.cycle, on(-1)),
        Err(Error::Invalid(Invalid::EarlyReview))
    );
    assert_eq!(
        review::open(&store, &l.owner, &CycleId::new("inconnu"), J0),
        Err(Error::NotFound)
    );
    let session = l.open(&store, 0);
    l.confirm(&store, &session, 50);
    let unknown = NotionId::new("inconnue");
    assert_eq!(
        review::flag_difficult(&store, &l.owner, &session.review.id, &unknown, true),
        Err(Error::NotFound)
    );
}

/// T16, part locale.
#[test]
fn another_profile_reaches_no_session() {
    let db = TempDb::new("isolation");
    let store = Store::open(db.path()).unwrap();
    let a = lesson(&store, "A");
    let b = profile(&store, "B");
    let session = a.open(&store, 0);
    let version = a.confirm(&store, &session, 80).version;
    let (id, notion) = (&session.review.id, &a.notions[0]);
    let missing = Err(Error::NotFound);

    assert_eq!(review::open(&store, &b, &a.cycle, J0), Err(Error::NotFound));
    assert_eq!(review::review(&store, &b, id), missing);
    assert_eq!(review::confirm_score(&store, &b, id, score(80)), missing);
    assert_eq!(review::check(&store, &b, id, notion, true), missing);
    assert_eq!(
        review::flag_difficult(&store, &b, id, notion, true),
        missing
    );
    assert_eq!(
        review::finish(&store, &b, id, version, &session.key, J0),
        Err(Error::NotFound)
    );
    // La clé d'un profil ne dit rien à un autre, même après validation.
    a.finish(&store, &session, version, 0).unwrap();
    assert_eq!(
        review::finish(&store, &b, id, version, &session.key, J0),
        Err(Error::NotFound)
    );
}

#[test]
fn the_snapshot_ignores_later_notion_changes() {
    let db = TempDb::new("snapshot");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store, "A");
    let session = l.open(&store, 0);
    let taken = l.confirm(&store, &session, 80);
    let first = courses::notions(&store, &l.owner, &l.course)
        .unwrap()
        .remove(0);
    let renamed = NotionDetails::new("Renommée");
    courses::update_notion(&store, &l.owner, &first.id, first.version, renamed).unwrap();
    courses::add_notion(&store, &l.owner, &l.course, NotionDetails::new("Six")).unwrap();
    assert_eq!(l.open(&store, 0).review, taken);
}

#[test]
fn progress_rounds_down() {
    let db = TempDb::new("rounding");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store, "A");
    let start = "2026-12-21".parse().unwrap();
    let other = CourseDetails::new(start);
    let other = CourseDetails {
        title: Some("Trois notions".into()),
        ..other
    };
    let course = courses::create_course(&store, &l.owner, &l.chapter, other)
        .unwrap()
        .id;
    let notions = ["Un", "Deux", "Trois"].map(|title| {
        let details = NotionDetails::new(title);
        courses::add_notion(&store, &l.owner, &course, details)
            .unwrap()
            .id
    });
    let cycle = courses::open_cycle(&store, &l.owner, &Target::Course(course), start)
        .unwrap()
        .id;
    let session = review::open(&store, &l.owner, &cycle, J0).unwrap();
    let id = &session.review.id;
    review::confirm_score(&store, &l.owner, id, score(50)).unwrap();
    for (notion, percent) in notions.iter().zip([33, 66, 100]) {
        let checked = review::check(&store, &l.owner, id, notion, true).unwrap();
        assert_eq!(checked.progress(), Some(percent));
    }
}

#[test]
fn a_course_without_notions_can_be_finished() {
    let db = TempDb::new("no-notion");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store, "A");
    let start = "2026-12-21".parse().unwrap();
    let details = CourseDetails {
        title: Some("Sans notion".into()),
        ..CourseDetails::new(start)
    };
    let course = courses::create_course(&store, &l.owner, &l.chapter, details)
        .unwrap()
        .id;
    let cycle = courses::open_cycle(&store, &l.owner, &Target::Course(course), start)
        .unwrap()
        .id;
    let session = review::open(&store, &l.owner, &cycle, J0).unwrap();
    let id = &session.review.id;
    let version = review::confirm_score(&store, &l.owner, id, score(50))
        .unwrap()
        .version;
    let done = review::finish(&store, &l.owner, id, version, &session.key, J0).unwrap();
    assert_eq!((done.review.progress(), done.next.is_some()), (None, true));
}
