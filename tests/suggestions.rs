//! Suggestions du jour (MJ-COURSE-005). Données fictives seulement.
mod common;

use common::TempDb;
use memora::{
    domain::{
        capacity::NaiveDate,
        course::{ChapterDetails, NotionDetails},
        new_course::ChapterChoice,
        preferences::Preferences,
        profile::{Invalid, ProfileDetails, ProfileId},
        program::{CollegeGrade, Program},
        subject::{PALETTE, SubjectDetails, SubjectId},
        suggestion::Suggestion,
        timetable::{Change, Hours, Rhythm, Slot, SlotDetails, WeekLetter, Weekday},
    },
    storage::Store,
    usecases::{Error, courses, new_course, profiles, subjects, suggestions, timetable},
};
use rusqlite::{Connection, types::Value};

/// Lundi 21 décembre 2026 à 10 h UTC.
const MONDAY: i64 = 1_797_847_200;
/// Le même lundi à 23 h 30 UTC, déjà mardi à Paris.
const LATE_MONDAY: i64 = 1_797_895_800;

fn date(day: &str) -> NaiveDate {
    day.parse().unwrap()
}

fn time(start: &str, end: &str) -> Hours {
    Hours::new(start.parse().unwrap(), end.parse().unwrap()).unwrap()
}

fn student_in(store: &Store, zone: &str) -> ProfileId {
    let details = ProfileDetails {
        name: "Élève".into(),
        program: Some(Program::College(CollegeGrade::Troisieme)),
        establishment: None,
        time_zone: zone.parse().unwrap(),
        preferences: Preferences::default(),
    };
    profiles::create(store, details).unwrap().id
}

fn student(store: &Store) -> ProfileId {
    student_in(store, "Europe/Paris")
}

fn subject(store: &Store, owner: &ProfileId, name: &str) -> SubjectId {
    let taken = subjects::list(store, owner).unwrap().len();
    let details = SubjectDetails::new(name, PALETTE[taken]);
    subjects::create(store, owner, details).unwrap().id
}

fn lesson(
    store: &Store,
    owner: &ProfileId,
    subject: &SubjectId,
    weekday: Weekday,
    hours: Hours,
) -> Slot {
    let details = SlotDetails::new(subject.clone(), weekday, hours, date("2026-09-07"));
    timetable::create_slot(store, owner, details).unwrap()
}

fn change(store: &Store, owner: &ProfileId, slot: &Slot, on: &str, change: Change) {
    timetable::change(store, owner, &slot.id, slot.version, date(on), change).unwrap();
}

fn suggested(store: &Store, owner: &ProfileId) -> Vec<Suggestion> {
    suggestions::today(store, owner, MONDAY).unwrap()
}

fn names(suggestions: &[Suggestion]) -> Vec<&str> {
    suggestions
        .iter()
        .map(|s| s.lesson.subject_name.as_str())
        .collect()
}

/// Contenu de toutes les tables, pour prouver qu'une opération n'écrit rien.
fn snapshot(db: &TempDb) -> Vec<(String, Vec<Vec<Value>>)> {
    let db = Connection::open(db.path()).unwrap();
    let mut statement = db
        .prepare("SELECT name FROM sqlite_schema WHERE type = 'table' ORDER BY name")
        .unwrap();
    let tables = statement.query_map([], |r| r.get::<_, String>(0)).unwrap();
    tables
        .map(|table| {
            let table = table.unwrap();
            let mut statement = db.prepare(&format!("SELECT * FROM {table}")).unwrap();
            let columns = statement.column_count();
            let rows = statement
                .query_map([], |r| (0..columns).map(|i| r.get(i)).collect())
                .unwrap()
                .map(Result::unwrap)
                .collect();
            (table, rows)
        })
        .collect()
}

#[test]
fn each_subject_of_the_day_gets_one_dated_draft() {
    let db = TempDb::new("suggest-day");
    let store = Store::open(db.path()).unwrap();
    let owner = student(&store);
    let maths = subject(&store, &owner, "Mathématiques");
    let history = subject(&store, &owner, "Histoire");
    let english = subject(&store, &owner, "Anglais");
    lesson(&store, &owner, &maths, Weekday::Mon, time("14:00", "15:00"));
    lesson(
        &store,
        &owner,
        &history,
        Weekday::Mon,
        time("09:00", "10:00"),
    );
    lesson(&store, &owner, &maths, Weekday::Mon, time("08:00", "09:00"));
    lesson(
        &store,
        &owner,
        &english,
        Weekday::Tue,
        time("08:00", "09:00"),
    );

    let found = suggested(&store, &owner);

    assert_eq!(names(&found), ["Mathématiques", "Histoire"]);
    assert_eq!(
        found[0].lesson.hours,
        [time("08:00", "09:00"), time("14:00", "15:00")]
    );
    assert_eq!(found[0].lesson.color, PALETTE[0]);
    assert_eq!(found[1].lesson.color, PALETTE[1]);
    for (suggestion, subject) in found.iter().zip([&maths, &history]) {
        let draft = &suggestion.draft;
        assert_eq!(suggestion.lesson.subject, *subject);
        assert_eq!(draft.subject.as_ref(), Some(subject));
        assert_eq!(draft.course.date, date("2026-12-21"));
        // Le chapitre et le contenu restent à l'élève.
        assert_eq!(draft.chapter, ChapterChoice::Titled(String::new()));
        assert_eq!(draft.course.title, None);
        assert_eq!(draft.course.description, None);
        assert_eq!(draft.course.deadline, None);
        assert_eq!(draft.notions, []);
    }
    assert_ne!(found[0].draft.key, found[1].draft.key);
}

#[test]
fn the_day_is_the_one_of_the_profile_time_zone() {
    let db = TempDb::new("suggest-zone");
    let store = Store::open(db.path()).unwrap();
    for (zone, expected, day) in [
        ("Europe/Paris", "Anglais", "2026-12-22"),
        ("America/Guadeloupe", "Histoire", "2026-12-21"),
    ] {
        let owner = student_in(&store, zone);
        let history = subject(&store, &owner, "Histoire");
        let english = subject(&store, &owner, "Anglais");
        lesson(
            &store,
            &owner,
            &history,
            Weekday::Mon,
            time("09:00", "10:00"),
        );
        lesson(
            &store,
            &owner,
            &english,
            Weekday::Tue,
            time("09:00", "10:00"),
        );

        let found = suggestions::today(&store, &owner, LATE_MONDAY).unwrap();

        assert_eq!(names(&found), [expected], "{zone}");
        assert_eq!(found[0].draft.course.date, date(day), "{zone}");
    }
}

#[test]
fn a_cancelled_or_postponed_lesson_is_not_suggested() {
    let db = TempDb::new("suggest-cancelled");
    let store = Store::open(db.path()).unwrap();
    let owner = student(&store);
    let maths = subject(&store, &owner, "Mathématiques");
    let history = subject(&store, &owner, "Histoire");
    let english = subject(&store, &owner, "Anglais");
    let cancelled = lesson(&store, &owner, &maths, Weekday::Mon, time("08:00", "09:00"));
    let postponed = lesson(
        &store,
        &owner,
        &history,
        Weekday::Mon,
        time("09:00", "10:00"),
    );
    let advanced = lesson(
        &store,
        &owner,
        &english,
        Weekday::Fri,
        time("09:00", "10:00"),
    );
    change(&store, &owner, &cancelled, "2026-12-21", Change::Cancelled);
    let moved = |on: &str| Change::Moved {
        date: date(on),
        hours: time("16:00", "17:00"),
        place: None,
    };
    change(
        &store,
        &owner,
        &postponed,
        "2026-12-21",
        moved("2026-12-23"),
    );
    change(&store, &owner, &advanced, "2026-12-25", moved("2026-12-21"));

    let found = suggested(&store, &owner);

    assert_eq!(names(&found), ["Anglais"]);
    assert_eq!(found[0].lesson.hours, [time("16:00", "17:00")]);
}

#[test]
fn a_subject_keeps_its_other_lesson_when_one_is_cancelled() {
    let db = TempDb::new("suggest-one-left");
    let store = Store::open(db.path()).unwrap();
    let owner = student(&store);
    let maths = subject(&store, &owner, "Mathématiques");
    let first = lesson(&store, &owner, &maths, Weekday::Mon, time("08:00", "09:00"));
    let second = lesson(&store, &owner, &maths, Weekday::Mon, time("14:00", "15:00"));
    change(&store, &owner, &first, "2026-12-21", Change::Cancelled);
    // Décalé dans la journée : il a toujours lieu.
    let later = Change::Moved {
        date: date("2026-12-21"),
        hours: time("16:00", "17:00"),
        place: None,
    };
    change(&store, &owner, &second, "2026-12-21", later);

    let found = suggested(&store, &owner);

    assert_eq!(names(&found), ["Mathématiques"]);
    assert_eq!(found[0].lesson.hours, [time("16:00", "17:00")]);
}

#[test]
fn only_the_lessons_of_this_week_letter_are_suggested() {
    let db = TempDb::new("suggest-week");
    let store = Store::open(db.path()).unwrap();
    let owner = student(&store);
    let maths = subject(&store, &owner, "Mathématiques");
    let history = subject(&store, &owner, "Histoire");
    timetable::set_week(&store, &owner, date("2026-12-21"), Some(WeekLetter::B)).unwrap();
    for (subject, letter) in [(&maths, WeekLetter::A), (&history, WeekLetter::B)] {
        let hours = time("08:00", "09:00");
        let details = SlotDetails {
            rhythm: Rhythm::Alternate(letter),
            ..SlotDetails::new(subject.clone(), Weekday::Mon, hours, date("2026-09-07"))
        };
        timetable::create_slot(&store, &owner, details).unwrap();
    }

    assert_eq!(names(&suggested(&store, &owner)), ["Histoire"]);
}

#[test]
fn reading_and_closing_suggestions_writes_nothing() {
    let db = TempDb::new("suggest-close");
    let store = Store::open(db.path()).unwrap();
    let owner = student(&store);
    let maths = subject(&store, &owner, "Mathématiques");
    lesson(&store, &owner, &maths, Weekday::Mon, time("08:00", "09:00"));
    let before = snapshot(&db);
    let planned = timetable::day(&store, &owner, date("2026-12-21")).unwrap();

    let mut found = suggested(&store, &owner);
    // Remplir un brouillon sans le valider ne crée rien non plus.
    found[0].draft.chapter = ChapterChoice::Titled("Fractions".into());
    drop(found);

    assert_eq!(snapshot(&db), before);
    assert_eq!(
        timetable::day(&store, &owner, date("2026-12-21")).unwrap(),
        planned
    );
    assert_eq!(names(&suggested(&store, &owner)), ["Mathématiques"]);
}

#[test]
fn a_validated_suggestion_creates_one_course_and_leaves_the_timetable() {
    let db = TempDb::new("suggest-submit");
    let store = Store::open(db.path()).unwrap();
    let owner = student(&store);
    let maths = subject(&store, &owner, "Mathématiques");
    lesson(&store, &owner, &maths, Weekday::Mon, time("08:00", "09:00"));
    let planned = timetable::day(&store, &owner, date("2026-12-21")).unwrap();
    let mut draft = suggested(&store, &owner).remove(0).draft;

    // Validée sans chapitre : refusée, sans rien écrire.
    let before = snapshot(&db);
    assert_eq!(
        new_course::submit(&store, &owner, draft.clone()),
        Err(Error::Invalid(Invalid::EmptyChapterTitle))
    );
    assert_eq!(snapshot(&db), before);

    draft.chapter = ChapterChoice::Titled("Fractions".into());
    let created = new_course::submit(&store, &owner, draft.clone()).unwrap();
    assert_eq!(created.course.details.date, date("2026-12-21"));
    assert_eq!(
        new_course::submit(&store, &owner, draft),
        Ok(created.clone())
    );
    let chapter = &created.course.chapter_id;
    assert_eq!(
        courses::courses(&store, &owner, chapter),
        Ok(vec![created.course.clone()])
    );
    assert_eq!(
        timetable::day(&store, &owner, date("2026-12-21")).unwrap(),
        planned
    );

    // La matière reste proposée : une autre partie peut avoir été vue. Le même
    // cours revalidé depuis une suggestion rouverte est refusé comme doublon.
    let mut again = suggested(&store, &owner).remove(0).draft;
    again.chapter = ChapterChoice::Titled("Fractions".into());
    assert_eq!(
        new_course::submit(&store, &owner, again),
        Err(Error::Invalid(Invalid::DuplicateCourse))
    );
}

#[test]
fn every_prefilled_value_can_be_corrected() {
    let db = TempDb::new("suggest-correct");
    let store = Store::open(db.path()).unwrap();
    let owner = student(&store);
    let maths = subject(&store, &owner, "Mathématiques");
    let history = subject(&store, &owner, "Histoire");
    lesson(&store, &owner, &maths, Weekday::Mon, time("08:00", "09:00"));
    let chapter =
        courses::create_chapter(&store, &owner, &history, ChapterDetails::new("Antiquité"))
            .unwrap();
    let mut draft = suggested(&store, &owner).remove(0).draft;

    draft.subject = Some(history);
    draft.chapter = ChapterChoice::Existing(chapter.id.clone());
    draft.course.date = date("2026-12-18");
    draft.course.title = Some("Rome".into());
    draft.notions = vec![NotionDetails::new("Sénat")];
    let created = new_course::submit(&store, &owner, draft).unwrap();

    assert_eq!(created.course.chapter_id, chapter.id);
    assert_eq!(created.course.details.date, date("2026-12-18"));
    assert_eq!(created.course.details.title.as_deref(), Some("Rome"));
    assert_eq!(courses::chapters(&store, &owner, &maths), Ok(vec![]));
}

#[test]
fn free_input_works_without_any_timetable() {
    let db = TempDb::new("suggest-free");
    let store = Store::open(db.path()).unwrap();
    let owner = student(&store);
    let maths = subject(&store, &owner, "Mathématiques");

    assert_eq!(suggested(&store, &owner), []);

    let mut draft = new_course::draft(&store, &owner, MONDAY).unwrap();
    draft.subject = Some(maths);
    draft.chapter = ChapterChoice::Titled("Fractions".into());
    let created = new_course::submit(&store, &owner, draft).unwrap();
    assert_eq!(created.course.details.date, date("2026-12-21"));
}

#[test]
fn suggestions_stay_within_their_profile() {
    let db = TempDb::new("suggest-profiles");
    let store = Store::open(db.path()).unwrap();
    let a = student(&store);
    let b = student(&store);
    let maths = subject(&store, &a, "Mathématiques");
    lesson(&store, &a, &maths, Weekday::Mon, time("08:00", "09:00"));
    let history = subject(&store, &b, "Histoire");
    lesson(&store, &b, &history, Weekday::Mon, time("09:00", "10:00"));
    let mut draft = suggested(&store, &a).remove(0).draft;

    assert_eq!(names(&suggested(&store, &a)), ["Mathématiques"]);
    assert_eq!(names(&suggested(&store, &b)), ["Histoire"]);
    draft.chapter = ChapterChoice::Titled("Fractions".into());
    let before = snapshot(&db);
    assert_eq!(new_course::submit(&store, &b, draft), Err(Error::NotFound));
    assert_eq!(snapshot(&db), before);
}

#[test]
fn an_unknown_profile_or_an_impossible_instant_is_refused() {
    let db = TempDb::new("suggest-errors");
    let store = Store::open(db.path()).unwrap();
    let owner = student(&store);

    assert_eq!(
        suggestions::today(&store, &ProfileId::new("inconnu"), MONDAY),
        Err(Error::NotFound)
    );
    assert_eq!(
        suggestions::today(&store, &owner, i64::MAX),
        Err(Error::Invalid(Invalid::Date))
    );
}

#[test]
fn an_unreadable_timetable_is_reported_not_shown_as_empty() {
    let db = TempDb::new("suggest-damaged");
    let store = Store::open(db.path()).unwrap();
    let owner = student(&store);
    let maths = subject(&store, &owner, "Mathématiques");
    lesson(&store, &owner, &maths, Weekday::Mon, time("08:00", "09:00"));
    let damaged = Connection::open(db.path()).unwrap();
    damaged
        .execute_batch("ALTER TABLE timetable_slots RENAME TO moved")
        .unwrap();

    assert!(matches!(
        suggestions::today(&store, &owner, MONDAY),
        Err(Error::Storage(_))
    ));
}
