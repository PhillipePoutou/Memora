//! Rattachement d'un profil local à un compte (#43). Données fictives seulement.
mod common;

use chrono::NaiveDate;
use common::TempDb;
use memora::{
    domain::{
        account::{AccountId, AttachRequest, Kept, Link, RemoteProfileId},
        backup::{OnDuplicate, Pictures},
        course::{ChapterDetails, CourseDetails},
        cycle::Target,
        engine::Score,
        preferences::Preferences,
        profile::{Profile, ProfileDetails, ProfileId},
        program::{LyceeGrade, Program},
        session::SessionStatus,
        subject::{PALETTE, SubjectDetails},
    },
    storage::Store,
    usecases::{
        Error,
        accounts::{complete, confirm, detach, forget, link, preview},
        backup, courses,
        profiles::{create, update},
        review, subjects,
    },
};

fn profile(store: &Store, name: &str) -> Profile {
    let details = ProfileDetails {
        name: name.into(),
        program: Some(Program::Lycee {
            grade: LyceeGrade::Terminale,
            track: None,
            specialties: vec!["ZZSPECIALITE".into()],
        }),
        establishment: Some("ZZETABLISSEMENT".into()),
        time_zone: "Europe/Paris".parse().unwrap(),
        preferences: Preferences::default(),
    };
    create(store, details).unwrap()
}

fn account(last: char) -> AccountId {
    AccountId::new(&format!("0f0f0f0f-0000-4000-8000-00000000000{last}")).unwrap()
}

fn remote(last: char) -> RemoteProfileId {
    RemoteProfileId::new(&format!("0e0e0e0e-0000-4000-8000-00000000000{last}")).unwrap()
}

#[test]
fn nothing_is_written_before_the_student_agrees() {
    let db = TempDb::new("account-preview");
    let store = Store::open(db.path()).unwrap();
    let mine = profile(&store, "Élève");
    let before = std::fs::read(db.path()).unwrap();
    let shown = preview(&store, &mine.id).unwrap();
    assert!(std::fs::read(db.path()).unwrap() == before);
    assert_eq!(shown.name, "Élève");
    assert_eq!(shown.kept, Kept::ALL);
    assert!(shown.kept.contains(&Kept::Establishment) && shown.kept.contains(&Kept::Teachers));
    assert_eq!(link(&store, &mine.id), Ok(Link::LocalOnly));

    let request = confirm(&store, &mine.id, shown.version, &account('a')).unwrap();
    // Lecture champ par champ : une donnée ajoutée à l'envoi casse ce test.
    let AttachRequest { request_key, name } = &request;
    assert_eq!((name.as_str(), request_key.len()), ("Élève", 36));
    assert!(!format!("{request:?}").contains("ZZ"));
    assert_eq!(
        link(&store, &mine.id),
        Ok(Link::Pending {
            account: account('a'),
            request_key: request_key.clone()
        })
    );
}

#[test]
fn a_profile_changed_since_the_preview_must_be_shown_again() {
    let db = TempDb::new("account-stale");
    let store = Store::open(db.path()).unwrap();
    let mine = profile(&store, "Élève");
    let shown = preview(&store, &mine.id).unwrap();
    let renamed = ProfileDetails {
        name: "Autre nom".into(),
        ..mine.details
    };
    update(&store, &mine.id, mine.version, renamed).unwrap();
    let refused = confirm(&store, &mine.id, shown.version, &account('a'));
    assert_eq!(refused, Err(Error::Conflict));
    assert_eq!(link(&store, &mine.id), Ok(Link::LocalOnly));
    let shown = preview(&store, &mine.id).unwrap();
    let request = confirm(&store, &mine.id, shown.version, &account('a')).unwrap();
    assert_eq!(request.name, "Autre nom");
}

#[test]
fn an_interrupted_request_keeps_its_key_after_a_restart() {
    let db = TempDb::new("account-retry");
    let store = Store::open(db.path()).unwrap();
    let mine = profile(&store, "Élève");
    let first = confirm(&store, &mine.id, mine.version, &account('a')).unwrap();
    drop(store);
    let store = Store::open(db.path()).unwrap();
    let again = confirm(&store, &mine.id, mine.version, &account('a')).unwrap();
    assert_eq!(first, again);
    // L'accord valait pour ce compte seulement.
    let other = confirm(&store, &mine.id, mine.version, &account('b'));
    assert_eq!(other, Err(Error::Conflict));

    let attached = Link::Attached {
        account: account('a'),
        remote: remote('1'),
    };
    for _ in 0..2 {
        let done = complete(&store, &mine.id, &first.request_key, &remote('1'));
        assert_eq!(done, Ok(attached.clone()));
    }
    let changed = complete(&store, &mine.id, &first.request_key, &remote('2'));
    assert_eq!(changed, Err(Error::Conflict));
    let twice = confirm(&store, &mine.id, mine.version, &account('a'));
    assert_eq!(twice, Err(Error::Conflict));
    assert_eq!(link(&store, &mine.id), Ok(attached));
}

#[test]
fn a_late_answer_does_not_undo_a_refusal() {
    let db = TempDb::new("account-late");
    let store = Store::open(db.path()).unwrap();
    let mine = profile(&store, "Élève");
    let request = confirm(&store, &mine.id, mine.version, &account('a')).unwrap();
    detach(&store, &mine.id).unwrap();
    let late = complete(&store, &mine.id, &request.request_key, &remote('1'));
    assert_eq!(late, Err(Error::Conflict));
    // Un nouvel accord est une nouvelle demande.
    let new = confirm(&store, &mine.id, mine.version, &account('a')).unwrap();
    assert_ne!(new.request_key, request.request_key);
    let late = complete(&store, &mine.id, &request.request_key, &remote('1'));
    assert_eq!(late, Err(Error::Conflict));
}

#[test]
fn profiles_are_attached_one_by_one() {
    let db = TempDb::new("account-profiles");
    let store = Store::open(db.path()).unwrap();
    let a = profile(&store, "A");
    let b = profile(&store, "B");
    let c = profile(&store, "C");
    let for_a = confirm(&store, &a.id, a.version, &account('a')).unwrap();
    assert_eq!(link(&store, &b.id), Ok(Link::LocalOnly));
    complete(&store, &a.id, &for_a.request_key, &remote('1')).unwrap();
    let for_b = confirm(&store, &b.id, b.version, &account('a')).unwrap();
    // Ni la demande d'un autre profil, ni sa copie distante.
    let crossed = complete(&store, &b.id, &for_a.request_key, &remote('2'));
    assert_eq!(crossed, Err(Error::Conflict));
    let shared = complete(&store, &b.id, &for_b.request_key, &remote('1'));
    assert_eq!(shared, Err(Error::Conflict));
    complete(&store, &b.id, &for_b.request_key, &remote('2')).unwrap();
    confirm(&store, &c.id, c.version, &account('b')).unwrap();

    // Compte supprimé : ses profils restent, redevenus locaux.
    forget(&store, &account('a')).unwrap();
    for id in [&a.id, &b.id] {
        assert_eq!(link(&store, id), Ok(Link::LocalOnly));
        assert!(preview(&store, id).is_ok());
    }
    assert!(matches!(link(&store, &c.id), Ok(Link::Pending { .. })));

    let unknown = ProfileId::new("inconnu");
    assert_eq!(link(&store, &unknown), Err(Error::NotFound));
    assert_eq!(preview(&store, &unknown), Err(Error::NotFound));
    assert_eq!(
        confirm(&store, &unknown, 1, &account('a')),
        Err(Error::NotFound)
    );
    assert_eq!(
        complete(&store, &unknown, "x", &remote('1')),
        Err(Error::NotFound)
    );
    assert_eq!(detach(&store, &unknown), Err(Error::NotFound));
}

#[test]
fn a_restored_copy_belongs_to_no_account() {
    let db = TempDb::new("account-backup");
    let store = Store::open(db.path()).unwrap();
    let mine = profile(&store, "Élève");
    let request = confirm(&store, &mine.id, mine.version, &account('a')).unwrap();
    complete(&store, &mine.id, &request.request_key, &remote('1')).unwrap();
    let path = db.path().with_file_name("copie.memora");
    let now = 1_800_000_000;
    backup::export(&store, &mine.id, now, Pictures::Included, &path).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    for absent in [
        account('a').as_str(),
        remote('1').as_str(),
        &request.request_key,
    ] {
        assert!(!text.contains(absent));
    }
    let mut file = std::fs::File::open(&path).unwrap();
    let copy = backup::restore(&store, &mut file, OnDuplicate::KeepBoth).unwrap();
    assert_eq!(link(&store, &copy.id), Ok(Link::LocalOnly));
    assert!(matches!(link(&store, &mine.id), Ok(Link::Attached { .. })));
}

/// Critère du ticket : une session expirée ne retire rien aux révisions locales. Aucun cas
/// d'usage ne reçoit l'état de la session ; reste à voir que le rattachement n'y change rien.
#[test]
fn an_attached_profile_is_reviewed_like_a_local_one() {
    let db = TempDb::new("account-review");
    let store = Store::open(db.path()).unwrap();
    // Le 21 décembre 2026 à midi UTC.
    let now = 1_797_854_400;
    let day: NaiveDate = "2026-12-21".parse().unwrap();
    let reviewed = [SessionStatus::LocalOnly, SessionStatus::Expired].map(|status| {
        let mine = profile(&store, "Élève");
        if status == SessionStatus::Expired {
            let request = confirm(&store, &mine.id, mine.version, &account('a')).unwrap();
            complete(&store, &mine.id, &request.request_key, &remote('1')).unwrap();
            assert_eq!(SessionStatus::at(Some(now), now), status);
        }
        assert!(!status.allows_remote());
        let subject = SubjectDetails::new("Maths", PALETTE[0]);
        let subject = subjects::create(&store, &mine.id, subject).unwrap();
        let chapter = ChapterDetails {
            title: "Fractions".into(),
            description: None,
        };
        let chapter = courses::create_chapter(&store, &mine.id, &subject.id, chapter).unwrap();
        let course = CourseDetails::new(day);
        let course = courses::create_course(&store, &mine.id, &chapter.id, course).unwrap();
        let target = Target::Course(course.id);
        let cycle = courses::open_cycle(&store, &mine.id, &target, day).unwrap();
        let session = review::open(&store, &mine.id, &cycle.id, now).unwrap();
        let id = &session.review.id;
        let score = Score::new(80).unwrap();
        let version = review::confirm_score(&store, &mine.id, id, score)
            .unwrap()
            .version;
        let done = review::finish(&store, &mine.id, id, version, &session.key, now).unwrap();
        (done.reason, done.next.map(|next| next.due))
    });
    assert_eq!(reviewed[0], reviewed[1]);
}
