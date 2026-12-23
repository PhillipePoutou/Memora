//! T18 de bout en bout : serveur fictif, lecture, puis import dans une vraie base.
use super::{
    server::{Failure, MARK, Server, grade, lesson},
    source::Time,
};
use crate::{Error, Throttle};
use chrono::NaiveDate;
use memora::{
    domain::{
        profile::{ProfileDetails, ProfileId},
        program::{CollegeGrade, Program},
        school_import::{Choices, Report, SchoolId},
        timetable::Status,
    },
    school::ReadError,
    storage::Store,
    usecases::{
        exams, profiles,
        school_import::{self as import, Import, Imported},
        timetable,
    },
};
use serde_json::json;
use std::{sync::Arc, time::Duration};

const NOW: i64 = 1_914_796_800;

fn date(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

struct Folder(std::path::PathBuf);

impl Folder {
    fn new() -> Self {
        let unique = format!(
            "memora-pronote-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        );
        let folder = std::env::temp_dir().join(unique);
        std::fs::create_dir(&folder).unwrap();
        Self(folder)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn pupil(store: &Store) -> (ProfileId, SchoolId) {
    let details = ProfileDetails {
        name: "Élève".into(),
        program: Some(Program::College(CollegeGrade::Troisieme)),
        establishment: None,
        time_zone: "Europe/Paris".parse().unwrap(),
        preferences: Default::default(),
    };
    let owner = profiles::create(store, details).unwrap().id;
    let school = import::declare_consent(store, &owner, None, NOW).unwrap();
    import::connected(store, &owner, &school.id).unwrap();
    (owner, school.id)
}

#[test]
fn t18_two_sessions_give_one_lesson_one_grade_then_a_visible_cancellation() {
    let folder = Folder::new();
    let path = folder.0.join("test.sqlite");
    let store = Store::open(&path).unwrap();
    let (owner, school) = pupil(&store);
    let server = Server::new();
    let today = date("2030-09-04");
    // Pronote change `N` à chaque session.
    let session = |n: &str, cancelled: bool| {
        let end = Some("02/09/2030 09:25:00");
        let mut maths = lesson(n, "02/09/2030 08:30:00", end, "MATHS");
        maths["estAnnule"] = json!(cancelled);
        let mut inner = server.inner();
        inner.lessons = json!([maths]);
        inner.grades = json!({"listeDevoirs": {"V": [
            grade(n, "03/09/2030", "MATHS", "15,5"),
        ]}});
        drop(inner);
        let source = server.connect(&Time::new(), None).unwrap();
        let batch = import::fetch(&source, today).unwrap();
        let choices = Choices::default();
        match import::import(&store, &owner, &school, &batch, &choices, NOW).unwrap() {
            Import::Done(report) => report,
            other => panic!("{other:?}"),
        }
    };
    let first = session("1#a", false);
    assert_eq!((first.lessons_added, first.grades_added), (1, 1));
    assert_eq!(session("2#b", false), Report::default());
    assert_eq!(session("3#c", true).cancelled, 1);
    let day = timetable::day(&store, &owner, date("2030-09-02")).unwrap();
    assert_eq!(day.entries.len(), 1);
    assert_eq!(day.entries[0].status, Status::Cancelled);
    let exams = exams::agenda(&store, &owner, date("2030-09-01"), today).unwrap();
    assert_eq!(exams.len(), 1);

    // P2 : ni adresse, ni identifiant, ni jeton, ni enseignant dans la base.
    import::disconnect(&store, &owner, &school, Imported::Keep).unwrap();
    drop(store);
    for file in std::fs::read_dir(&folder.0).unwrap() {
        let bytes = std::fs::read(file.unwrap().path()).unwrap();
        let text = String::from_utf8_lossy(&bytes).to_lowercase();
        assert!(!text.contains(&MARK.to_lowercase()) && !text.contains("index-education"));
    }
}

/// P9 d'un lancement à l'autre : l'attente passe par la base.
#[test]
fn a_block_is_kept_for_the_next_launch() {
    let folder = Folder::new();
    let store = Store::open(folder.0.join("test.sqlite")).unwrap();
    let (owner, school) = pupil(&store);
    let server = Server::new();
    let source = server.connect(&Time::new(), None).unwrap();
    server.fail("PageEmploiDuTemps", Failure::Code(25));
    let Err(ReadError::Transient {
        retry_after: Some(wait),
    }) = import::fetch(&source, date("2030-09-04"))
    else {
        panic!("aucune attente");
    };
    import::postpone(&store, &owner, &school, wait, NOW).unwrap();

    let calls = server.inner().calls.len();
    let left = import::waiting(&store, NOW + 60).unwrap();
    let throttle = Arc::new(Throttle::resumed(left));
    let blocked = server.connect_with(throttle, &Time::new(), None);
    let Err(Error::Blocked(left)) = blocked else {
        panic!("connexion tentée");
    };
    assert!(left > Duration::from_secs(3500) && left <= Duration::from_secs(3541));
    assert_eq!(server.inner().calls.len(), calls);
    let left = import::waiting(&store, NOW + 3601).unwrap();
    assert!(
        server
            .connect_with(Arc::new(Throttle::resumed(left)), &Time::new(), None)
            .is_ok()
    );
}
