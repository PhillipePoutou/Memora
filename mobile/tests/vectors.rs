//! Vecteurs communs rejoués par les cas d'usage du cœur, sans la liaison. Swift et
//! Kotlin rejouent le même fichier à travers elle (`main.swift`, `main.kt`).
use memora::{
    domain::{
        color::Color,
        engine::{Reason, Score},
        new_course::ChapterChoice,
        preferences::Preferences,
        profile::{Invalid, ProfileDetails},
        program::{CollegeGrade, Program},
        subject::SubjectDetails,
    },
    storage::Store,
    usecases::{group, new_course, planning, profiles, review, subjects},
};

const VECTORS: &str = include_str!("../../tests/vecteurs/j3-j100.tsv");

fn noon(date: &str) -> i64 {
    let date: chrono::NaiveDate = date.parse().unwrap();
    date.and_hms_opt(12, 0, 0).unwrap().and_utc().timestamp()
}

fn replay(name: &str, rows: &[Vec<&str>]) {
    let store = Store::open(":memory:").unwrap();
    let profile = ProfileDetails {
        name: "Élève fictif".into(),
        program: Some(Program::College(CollegeGrade::Troisieme)),
        establishment: None,
        time_zone: "Europe/Paris".parse().unwrap(),
        preferences: Preferences::default(),
    };
    let owner = profiles::create(&store, profile).unwrap().id;
    let subject = SubjectDetails::new("Matière", Color::rgb(0, 0, 0));
    let subject = subjects::create(&store, &owner, subject).unwrap().id;
    let mut form = new_course::draft(&store, &owner, noon(rows[0][1])).unwrap();
    form.subject = Some(subject);
    form.chapter = ChapterChoice::Titled("Chapitre".into());
    let created = new_course::submit(&store, &owner, form).unwrap();
    let (chapter, cycle) = (created.course.chapter_id, created.cycle.id);

    for row in rows {
        let [_, date, score, .., lost] = row[..] else {
            panic!("{row:?}")
        };
        let now = noon(date);
        let session = group::open(&store, &owner, &chapter, now).unwrap();
        let session = &session.sections[0];
        assert_eq!(session.review.score, None, "{row:?}");
        let step = session.sheet.step;
        assert_eq!(step.day().to_string(), row[3], "{name} {date}");
        assert_eq!(step.threshold().percent().to_string(), row[4]);

        let score = Score::new(score.parse().unwrap());
        if row[5] == "RecallScore" {
            assert_eq!(score, Err(Invalid::RecallScore), "{row:?}");
            continue;
        }
        let score = score.unwrap();
        let simulated = planning::simulate(&store, &owner, &cycle, None, score, now).unwrap();
        let id = &session.review.id;
        let scored = group::confirm_score(&store, &owner, &chapter, id, score, now).unwrap();
        let version = scored.sections[0].review.version;
        let done = review::finish(&store, &owner, id, version, &session.key, now).unwrap();
        assert_eq!(done.reason, simulated.transition.reason);
        assert_eq!(done.next, simulated.transition.next);

        let reason = match done.reason {
            Reason::Learned => "Learned",
            Reason::Forgotten => "Forgotten",
            Reason::BelowThreshold => "BelowThreshold",
            Reason::Recovering => "Recovering",
            Reason::Passed => "Passed",
            Reason::Finished => "Finished",
        };
        let or_dash = |value: Option<String>| value.unwrap_or("-".into());
        let next = done.next;
        assert_eq!(done.attempt.date.to_string(), date);
        assert_eq!(
            [
                reason.to_owned(),
                or_dash(next.map(|n| n.step.day().to_string())),
                or_dash(next.map(|n| n.due.to_string())),
                or_dash(next.and_then(|n| n.lost).map(|s| s.day().to_string())),
            ],
            [row[5], row[6], row[7], lost],
            "{name} {date}"
        );
    }
}

#[test]
fn the_core_follows_the_shared_vectors() {
    let rows: Vec<Vec<&str>> = VECTORS
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| line.split('\t').collect())
        .collect();
    assert!(rows.iter().all(|row| row.len() == 9));
    let scenarios: Vec<_> = rows.chunk_by(|a, b| a[0] == b[0]).collect();
    assert_eq!((scenarios.len(), rows.len()), (6, 39));
    for scenario in scenarios {
        replay(scenario[0][0], scenario);
    }
}
