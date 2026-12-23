//! Emploi du temps séparé (MJ-PLAN-003). Données fictives seulement.
mod common;

use common::TempDb;
use memora::{
    domain::{
        capacity::NaiveDate,
        course::{ChapterDetails, ChapterId, CourseDetails},
        cycle::Target,
        exam::{ExamDetails, ExamKind, ExamState},
        preferences::Preferences,
        profile::{Invalid, ProfileDetails, ProfileId},
        program::{CollegeGrade, Program},
        subject::{PALETTE, SubjectDetails, SubjectId},
        timetable::{
            Change, ClockTime, Day, Entry, Hours, Rhythm, SlotDetails, SlotSource, Status,
            WeekLetter, Weekday,
        },
    },
    storage::Store,
    usecases::{Error, courses, exams, profiles, subjects, timetable},
};

fn date(day: &str) -> NaiveDate {
    day.parse().unwrap()
}

fn time(start: &str, end: &str) -> Hours {
    Hours::new(start.parse().unwrap(), end.parse().unwrap()).unwrap()
}

struct Pupil {
    owner: ProfileId,
    maths: SubjectId,
    chapter: ChapterId,
}

fn pupil(store: &Store) -> Pupil {
    let details = ProfileDetails {
        name: "Élève".into(),
        program: Some(Program::College(CollegeGrade::Troisieme)),
        establishment: None,
        time_zone: "Europe/Paris".parse().unwrap(),
        preferences: Preferences::default(),
    };
    let owner = profiles::create(store, details).unwrap().id;
    let details = SubjectDetails::new("Mathématiques", PALETTE[0]);
    let maths = subjects::create(store, &owner, details).unwrap().id;
    let chapter = courses::create_chapter(store, &owner, &maths, ChapterDetails::new("Fractions"))
        .unwrap()
        .id;
    Pupil {
        owner,
        maths,
        chapter,
    }
}

/// Créneau du lundi, à partir de la rentrée fictive.
fn mondays(pupil: &Pupil) -> SlotDetails {
    SlotDetails::new(
        pupil.maths.clone(),
        Weekday::Mon,
        time("08:00", "09:00"),
        date("2026-09-07"),
    )
}

fn alternate(pupil: &Pupil, letter: WeekLetter) -> SlotDetails {
    SlotDetails {
        rhythm: Rhythm::Alternate(letter),
        ..mondays(pupil)
    }
}

fn test_on(pupil: &Pupil, day: &str) -> ExamDetails {
    ExamDetails::new(
        pupil.maths.clone(),
        vec![pupil.chapter.clone()],
        ExamKind::Test,
        date(day),
    )
}

fn day(store: &Store, pupil: &Pupil, on: &str) -> Day {
    timetable::day(store, &pupil.owner, date(on)).unwrap()
}

fn entries(store: &Store, pupil: &Pupil, on: &str) -> Vec<Entry> {
    day(store, pupil, on).entries
}

fn statuses(store: &Store, pupil: &Pupil, on: &str) -> Vec<Status> {
    entries(store, pupil, on)
        .into_iter()
        .map(|e| e.status)
        .collect()
}

#[test]
fn day_and_week_agree_and_a_cancelled_lesson_is_identified() {
    let db = TempDb::new("views");
    let store = Store::open(db.path()).unwrap();
    let a = pupil(&store);
    let details = SlotDetails {
        place: Some("  Salle 12 ".into()),
        ..mondays(&a)
    };
    let slot = timetable::create_slot(&store, &a.owner, details).unwrap();
    assert_eq!(slot.source, SlotSource::Manual);
    let thursdays = SlotDetails {
        weekday: Weekday::Thu,
        hours: time("14:00", "15:30"),
        ..mondays(&a)
    };
    timetable::create_slot(&store, &a.owner, thursdays).unwrap();
    // Saisi après, mais plus tôt dans la journée.
    let early = SlotDetails {
        hours: time("07:00", "08:00"),
        ..mondays(&a)
    };
    timetable::create_slot(&store, &a.owner, early).unwrap();
    timetable::change(
        &store,
        &a.owner,
        &slot.id,
        slot.version,
        date("2026-12-21"),
        Change::Cancelled,
    )
    .unwrap();
    exams::create(&store, &a.owner, test_on(&a, "2026-12-24")).unwrap();
    // Un jeudi reporté au vendredi, et celui de la semaine suivante avancé dans celle-ci.
    let thursday = timetable::slots(&store, &a.owner).unwrap().remove(1);
    let move_to = |on: &str| Change::Moved {
        date: date(on),
        hours: time("16:00", "17:00"),
        place: None,
    };
    let thursday = timetable::change(
        &store,
        &a.owner,
        &thursday.id,
        thursday.version,
        date("2026-12-24"),
        move_to("2026-12-25"),
    )
    .unwrap();
    timetable::change(
        &store,
        &a.owner,
        &thursday.id,
        thursday.version,
        date("2026-12-31"),
        move_to("2026-12-26"),
    )
    .unwrap();

    let week = timetable::week(&store, &a.owner, date("2026-12-24")).unwrap();
    assert_eq!(week.len(), 7);
    assert_eq!(week[0].date, date("2026-12-21"));
    assert_eq!(week[6].date, date("2026-12-27"));
    for shown in &week {
        assert_eq!(
            timetable::day(&store, &a.owner, shown.date).as_ref(),
            Ok(shown)
        );
    }
    let monday: Vec<_> = week[0]
        .entries
        .iter()
        .map(|e| (e.hours.start().to_string(), e.status))
        .collect();
    assert_eq!(
        monday,
        [
            ("07:00".into(), Status::Planned),
            ("08:00".into(), Status::Cancelled)
        ]
    );
    let cancelled = &week[0].entries[1];
    assert_eq!(cancelled.place.as_deref(), Some("Salle 12"));
    assert_eq!(cancelled.subject_name, "Mathématiques");
    assert_eq!(cancelled.color, PALETTE[0]);
    assert_eq!(week[3].entries.len(), 1);
    assert_eq!(week[3].exams.len(), 1);
    assert!(matches!(
        week[3].entries[0].status,
        Status::MovedAway { .. }
    ));
    for (arrival, origin) in [(4, "2026-12-24"), (5, "2026-12-31")] {
        assert_eq!(week[arrival].entries.len(), 1);
        assert_eq!(week[arrival].entries[0].occurrence, date(origin));
        assert!(matches!(
            week[arrival].entries[0].status,
            Status::Moved { .. }
        ));
    }
    assert_eq!(week.iter().map(|d| d.entries.len()).sum::<usize>(), 5);
}

#[test]
fn cancelling_a_week_b_lesson_leaves_the_next_one_and_the_reviews_alone() {
    let db = TempDb::new("week-b");
    let store = Store::open(db.path()).unwrap();
    let a = pupil(&store);
    // Un cours à réviser le même jour, avec son J0 ouvert à la main.
    let course = courses::create_course(
        &store,
        &a.owner,
        &a.chapter,
        CourseDetails::new(date("2026-09-14")),
    )
    .unwrap();
    let cycle = courses::open_cycle(
        &store,
        &a.owner,
        &Target::Course(course.id.clone()),
        date("2026-09-14"),
    )
    .unwrap();

    // La semaine du 7 septembre est une semaine A.
    timetable::set_week(&store, &a.owner, date("2026-09-09"), Some(WeekLetter::A)).unwrap();
    let slot = timetable::create_slot(&store, &a.owner, alternate(&a, WeekLetter::B)).unwrap();
    assert_eq!(entries(&store, &a, "2026-09-07"), []);
    assert_eq!(statuses(&store, &a, "2026-09-14"), [Status::Planned]);

    let slot = timetable::change(
        &store,
        &a.owner,
        &slot.id,
        slot.version,
        date("2026-09-14"),
        Change::Cancelled,
    )
    .unwrap();
    assert_eq!(statuses(&store, &a, "2026-09-14"), [Status::Cancelled]);
    assert_eq!(entries(&store, &a, "2026-09-21"), []);
    assert_eq!(statuses(&store, &a, "2026-09-28"), [Status::Planned]);
    assert_eq!(
        courses::course(&store, &a.owner, &course.id),
        Ok(course.clone())
    );
    assert_eq!(
        courses::cycle(&store, &a.owner, &cycle.id),
        Ok(cycle.clone())
    );

    timetable::restore(&store, &a.owner, &slot.id, slot.version, date("2026-09-14")).unwrap();
    assert_eq!(statuses(&store, &a, "2026-09-14"), [Status::Planned]);
}

#[test]
fn a_moved_lesson_shows_where_it_went_and_where_it_came_from() {
    let db = TempDb::new("moved");
    let store = Store::open(db.path()).unwrap();
    let a = pupil(&store);
    let details = SlotDetails {
        place: Some("Salle 12".into()),
        ..mondays(&a)
    };
    let slot = timetable::create_slot(&store, &a.owner, details).unwrap();
    let usual = slot.details.hours;
    let later = time("10:00", "11:00");
    let to_tuesday = Change::Moved {
        date: date("2026-09-15"),
        hours: later,
        place: None,
    };
    let monday = date("2026-09-14");
    let slot =
        timetable::change(&store, &a.owner, &slot.id, slot.version, monday, to_tuesday).unwrap();
    assert_eq!(
        statuses(&store, &a, "2026-09-14"),
        [Status::MovedAway {
            to: date("2026-09-15"),
            hours: later
        }]
    );
    let arrived = entries(&store, &a, "2026-09-15");
    assert_eq!(arrived.len(), 1);
    assert_eq!(arrived[0].occurrence, monday);
    assert_eq!(arrived[0].hours, later);
    assert_eq!(arrived[0].place.as_deref(), Some("Salle 12"));
    assert_eq!(
        arrived[0].status,
        Status::Moved {
            from: monday,
            hours: usual
        }
    );

    // Un second déplacement remplace le premier, sans laisser de trace.
    let same_day = Change::Moved {
        date: monday,
        hours: later,
        place: Some("Salle 3".into()),
    };
    let slot =
        timetable::change(&store, &a.owner, &slot.id, slot.version, monday, same_day).unwrap();
    assert_eq!(entries(&store, &a, "2026-09-15"), []);
    let shown = entries(&store, &a, "2026-09-14");
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].place.as_deref(), Some("Salle 3"));
    assert!(matches!(shown[0].status, Status::Moved { .. }));
    assert_eq!(timetable::slot(&store, &a.owner, &slot.id), Ok(slot));
}

#[test]
fn a_moved_or_cancelled_test_keeps_no_old_pictogram() {
    let db = TempDb::new("pictogram");
    let store = Store::open(db.path()).unwrap();
    let a = pupil(&store);
    let exam = exams::create(&store, &a.owner, test_on(&a, "2026-12-21")).unwrap();
    let pictograms = |on: &str| -> Vec<_> {
        let week = timetable::week(&store, &a.owner, date(on)).unwrap();
        week.into_iter()
            .flat_map(|d| d.exams.into_iter().map(move |m| (d.date, m.exam)))
            .collect()
    };
    assert_eq!(
        pictograms("2026-12-21"),
        [(date("2026-12-21"), exam.id.clone())]
    );

    let moved = exams::update(
        &store,
        &a.owner,
        &exam.id,
        exam.version,
        test_on(&a, "2027-01-08"),
    )
    .unwrap();
    assert_eq!(pictograms("2026-12-21"), []);
    assert_eq!(day(&store, &a, "2026-12-21").exams, []);
    assert_eq!(
        pictograms("2027-01-08"),
        [(date("2027-01-08"), exam.id.clone())]
    );
    // Le pictogramme mène au détail.
    let marker = day(&store, &a, "2027-01-08").exams.remove(0);
    assert_eq!(marker.kind, ExamKind::Test);
    assert_eq!(marker.color, PALETTE[0]);
    assert_eq!(
        exams::exam(&store, &a.owner, &marker.exam),
        Ok(moved.clone())
    );

    let cancelled = ExamDetails {
        state: ExamState::Cancelled,
        ..moved.details
    };
    exams::update(&store, &a.owner, &exam.id, moved.version, cancelled).unwrap();
    assert_eq!(pictograms("2027-01-08"), []);
}

#[test]
fn weeks_alternate_across_the_new_year_and_hours_ignore_clock_changes() {
    let db = TempDb::new("calendar");
    let store = Store::open(db.path()).unwrap();
    let a = pupil(&store);
    timetable::set_week(&store, &a.owner, date("2026-09-07"), Some(WeekLetter::A)).unwrap();
    timetable::create_slot(&store, &a.owner, alternate(&a, WeekLetter::A)).unwrap();
    let letters = |days: &[&str]| -> Vec<_> {
        days.iter()
            .map(|d| day(&store, &a, d).week.unwrap())
            .collect()
    };
    // 2026 a 53 semaines : leurs numéros 53 puis 1 sont tous deux impairs.
    use WeekLetter::{A, B};
    assert_eq!(
        letters(&["2026-12-28", "2027-01-03", "2027-01-04", "2027-01-11"]),
        [A, A, B, A]
    );
    // Avant le premier repère, on compte à rebours.
    assert_eq!(letters(&["2026-08-31", "2026-08-24"]), [B, A]);
    // Changements d'heure en Europe : 25 octobre 2026 et 28 mars 2027.
    for monday in ["2026-10-19", "2026-11-02", "2027-03-22", "2027-04-05"] {
        let shown = entries(&store, &a, monday);
        assert_eq!(shown.len(), 1, "{monday}");
        assert_eq!(shown[0].hours, time("08:00", "09:00"));
    }

    // Recaler après des vacances ne réécrit pas les semaines passées.
    timetable::set_week(&store, &a.owner, date("2027-01-04"), Some(A)).unwrap();
    assert_eq!(
        letters(&["2026-12-28", "2027-01-04", "2027-01-11"]),
        [A, A, B]
    );
}

#[test]
fn exceptions_never_drop_out_of_their_recurrence() {
    let db = TempDb::new("orphans");
    let store = Store::open(db.path()).unwrap();
    let a = pupil(&store);
    let refused = |cause| Err(Error::Invalid(cause));
    assert_eq!(
        timetable::create_slot(&store, &a.owner, alternate(&a, WeekLetter::A)),
        Err(Error::Invalid(Invalid::MissingWeekReference))
    );
    let reference = date("2026-09-07");
    timetable::set_week(&store, &a.owner, reference, Some(WeekLetter::A)).unwrap();
    let slot = timetable::create_slot(&store, &a.owner, alternate(&a, WeekLetter::A)).unwrap();
    // Semaine B, mardi, et avant la première date.
    for wrong in ["2026-09-14", "2026-09-08", "2026-08-24"] {
        let result = timetable::change(
            &store,
            &a.owner,
            &slot.id,
            slot.version,
            date(wrong),
            Change::Cancelled,
        );
        assert_eq!(result, refused(Invalid::NoOccurrence), "{wrong}");
    }
    let slot = timetable::change(
        &store,
        &a.owner,
        &slot.id,
        slot.version,
        date("2026-09-21"),
        Change::Cancelled,
    )
    .unwrap();

    for details in [
        SlotDetails {
            weekday: Weekday::Tue,
            ..slot.details.clone()
        },
        SlotDetails {
            rhythm: Rhythm::Alternate(WeekLetter::B),
            ..slot.details.clone()
        },
        SlotDetails {
            last: Some(date("2026-09-14")),
            ..slot.details.clone()
        },
    ] {
        let result = timetable::update_slot(&store, &a.owner, &slot.id, slot.version, details);
        assert_eq!(result, refused(Invalid::OrphanedException));
    }
    assert_eq!(
        timetable::set_week(&store, &a.owner, reference, Some(WeekLetter::B)),
        Err(Error::Invalid(Invalid::OrphanedException))
    );
    assert_eq!(
        timetable::set_week(&store, &a.owner, reference, None),
        Err(Error::Invalid(Invalid::MissingWeekReference))
    );
    assert_eq!(
        timetable::slot(&store, &a.owner, &slot.id),
        Ok(slot.clone())
    );
    assert_eq!(statuses(&store, &a, "2026-09-21"), [Status::Cancelled]);

    // Changer les heures ou le lieu garde l'exception.
    let details = SlotDetails {
        hours: time("09:00", "10:00"),
        ..slot.details.clone()
    };
    let slot = timetable::update_slot(&store, &a.owner, &slot.id, slot.version, details).unwrap();
    assert_eq!(statuses(&store, &a, "2026-09-21"), [Status::Cancelled]);

    timetable::delete_slot(&store, &a.owner, &slot.id, slot.version).unwrap();
    assert_eq!(timetable::slots(&store, &a.owner), Ok(vec![]));
    assert_eq!(entries(&store, &a, "2026-09-21"), []);
}

#[test]
fn a_profile_never_sees_or_changes_another_timetable() {
    let db = TempDb::new("isolation");
    let store = Store::open(db.path()).unwrap();
    let a = pupil(&store);
    let b = pupil(&store);
    timetable::set_week(&store, &a.owner, date("2026-09-07"), Some(WeekLetter::A)).unwrap();
    let slot = timetable::create_slot(&store, &a.owner, mondays(&a)).unwrap();
    exams::create(&store, &a.owner, test_on(&a, "2026-09-14")).unwrap();

    let seen = day(&store, &b, "2026-09-14");
    assert_eq!(
        (seen.week, seen.entries, seen.exams),
        (None, vec![], vec![])
    );
    assert_eq!(timetable::slots(&store, &b.owner), Ok(vec![]));
    let monday = date("2026-09-14");
    let (id, version) = (&slot.id, slot.version);
    assert_eq!(timetable::slot(&store, &b.owner, id), Err(Error::NotFound));
    assert_eq!(
        timetable::create_slot(&store, &b.owner, mondays(&a)),
        Err(Error::NotFound)
    );
    assert_eq!(
        timetable::update_slot(&store, &b.owner, id, version, mondays(&b)),
        Err(Error::NotFound)
    );
    assert_eq!(
        timetable::change(&store, &b.owner, id, version, monday, Change::Cancelled),
        Err(Error::NotFound)
    );
    assert_eq!(
        timetable::restore(&store, &b.owner, id, version, monday),
        Err(Error::NotFound)
    );
    assert_eq!(
        timetable::delete_slot(&store, &b.owner, id, version),
        Err(Error::NotFound)
    );
    // Le repère de B ne change pas les semaines de A.
    timetable::set_week(&store, &b.owner, date("2026-09-07"), Some(WeekLetter::B)).unwrap();
    assert_eq!(day(&store, &a, "2026-09-07").week, Some(WeekLetter::A));
    assert_eq!(timetable::slot(&store, &a.owner, id), Ok(slot));

    let nobody = ProfileId::new("inconnu");
    assert_eq!(
        timetable::day(&store, &nobody, monday),
        Err(Error::NotFound)
    );
    assert_eq!(
        timetable::week(&store, &nobody, monday),
        Err(Error::NotFound)
    );
    assert_eq!(
        timetable::set_week(&store, &nobody, monday, Some(WeekLetter::A)),
        Err(Error::NotFound)
    );
}

#[test]
fn invalid_input_and_stale_writes_change_nothing() {
    let db = TempDb::new("invalid");
    let store = Store::open(db.path()).unwrap();
    let a = pupil(&store);
    for text in ["8:00", "24:00", "08:60", "08h00", "+8:00", ""] {
        assert_eq!(text.parse::<ClockTime>(), Err(Invalid::Time), "{text}");
    }
    let nine: ClockTime = "09:00".parse().unwrap();
    assert_eq!(Hours::new(nine, nine), Err(Invalid::Hours));

    let backwards = SlotDetails {
        last: Some(date("2026-09-06")),
        ..mondays(&a)
    };
    assert_eq!(
        timetable::create_slot(&store, &a.owner, backwards),
        Err(Error::Invalid(Invalid::Period))
    );
    let far = NaiveDate::from_ymd_opt(10_000, 1, 3).unwrap();
    assert_eq!(
        timetable::day(&store, &a.owner, far),
        Err(Error::Invalid(Invalid::Date))
    );
    let slot = timetable::create_slot(&store, &a.owner, mondays(&a)).unwrap();
    let monday = date("2026-09-14");
    let beyond = Change::Moved {
        date: far,
        hours: slot.details.hours,
        place: None,
    };
    assert_eq!(
        timetable::change(&store, &a.owner, &slot.id, slot.version, monday, beyond),
        Err(Error::Invalid(Invalid::Date))
    );

    let changed = timetable::change(
        &store,
        &a.owner,
        &slot.id,
        slot.version,
        monday,
        Change::Cancelled,
    )
    .unwrap();
    assert_eq!(changed.version, slot.version + 1);
    assert_eq!(
        timetable::restore(&store, &a.owner, &slot.id, slot.version, monday),
        Err(Error::Conflict)
    );
    assert_eq!(
        timetable::delete_slot(&store, &a.owner, &slot.id, slot.version),
        Err(Error::Conflict)
    );
    // Redire la même chose n'écrit rien.
    assert_eq!(
        timetable::change(
            &store,
            &a.owner,
            &slot.id,
            changed.version,
            monday,
            Change::Cancelled
        ),
        Ok(changed)
    );
}
