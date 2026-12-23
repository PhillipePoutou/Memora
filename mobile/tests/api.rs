//! Le contrat vu de Rust : version, saisies refusées, appels simultanés et fermeture.
//! Données fictives seulement.
use futures_executor::block_on;
use memora_mobile::*;
use std::{fs, path::PathBuf, sync::Barrier, thread};

/// 1er octobre 2026 à midi, UTC.
const NOW: i64 = 1_790_856_000;
const MARK: &str = "ZZFICTIF";

/// Dossier propre à un test, effacé à la fin même en cas d'échec.
struct TempDir(PathBuf);

impl TempDir {
    fn new(test: &str) -> Self {
        let name = format!("memora-mobile-{test}-{}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
    fn base(&self) -> String {
        self.0.join("test.sqlite").to_str().unwrap().to_owned()
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn open(path: String) -> Memora {
    block_on(Memora::open(path, contract_version())).unwrap()
}

fn student() -> ProfileDetails {
    ProfileDetails {
        name: MARK.into(),
        program: Some(Program::College(CollegeGrade::Troisieme)),
        establishment: None,
        time_zone: "Europe/Paris".into(),
        preferences: Preferences::default(),
    }
}

fn subject() -> SubjectDetails {
    SubjectDetails {
        name: "Matière".into(),
        color: "#3366CC".into(),
        icon: "generic".into(),
        teacher: None,
        coefficient_hundredths: 150,
        difficulty: Some(3),
    }
}

/// Profil et chapitre d'un cours du jour, avec deux notions.
fn with_course(memora: &Memora) -> (String, CreatedCourse) {
    block_on(async {
        let profile = memora.create_profile(student()).await.unwrap().id;
        let subject = memora
            .create_subject(profile.clone(), subject())
            .await
            .unwrap();
        let mut form = memora.draft_course(profile.clone(), NOW).await.unwrap();
        form.subject_id = Some(subject.id);
        form.chapter = ChapterChoice::Titled {
            title: "Chapitre".into(),
        };
        form.notions = ["Une", "Deux"]
            .map(|title| NewNotion {
                title: title.into(),
                difficult: false,
            })
            .into();
        let created = memora
            .create_course(profile.clone(), form.clone())
            .await
            .unwrap();
        // Renvoyer le même formulaire ne crée rien de plus.
        let again = memora.create_course(profile.clone(), form).await;
        assert_eq!(again, Ok(created.clone()));
        (profile, created)
    })
}

fn refusal<T: std::fmt::Debug>(result: Result<T, MemoraError>) -> InvalidInput {
    match result {
        Err(MemoraError::Invalid { input, .. }) => input,
        other => panic!("{other:?}"),
    }
}

#[test]
fn another_contract_is_refused_before_touching_the_base() {
    let dir = TempDir::new("contract");
    let opened = block_on(Memora::open(dir.base(), "0.0.0+ancien".into()));
    let expected = MemoraError::ContractMismatch {
        library: contract_version(),
        bindings: "0.0.0+ancien".into(),
    };
    assert_eq!(opened.err(), Some(expected));
    assert!(!PathBuf::from(dir.base()).exists());
}

#[test]
fn an_opening_failure_is_recoverable_and_hides_the_path() {
    let dir = TempDir::new("path");
    let missing = dir.0.join(MARK).join("test.sqlite");
    let failed = Memora::open(missing.to_str().unwrap().into(), contract_version());
    let error = block_on(failed).err().unwrap();
    assert!(matches!(error, MemoraError::Storage { code: Some(_) }));
    assert!(!format!("{error} {error:?}").contains(MARK));

    // Base d'une version future, laissée intacte.
    let future = rusqlite::Connection::open(dir.base()).unwrap();
    future.pragma_update(None, "user_version", 9_999).unwrap();
    drop(future);
    let refused = block_on(Memora::open(dir.base(), contract_version()));
    let expected = MemoraError::UnsupportedDatabase { schema: 9_999 };
    assert_eq!(refused.err(), Some(expected));
}

#[test]
fn a_refused_value_names_its_field_and_writes_nothing() {
    let memora = open(":memory:".into());
    let (profile, created) = with_course(&memora);
    block_on(async {
        for (zone, name, expected) in [
            ("Europe/Atlantide", "A", InvalidInput::TimeZone),
            ("Europe/Paris", " ", InvalidInput::EmptyName),
        ] {
            let details = ProfileDetails {
                name: name.into(),
                time_zone: zone.into(),
                ..student()
            };
            assert_eq!(refusal(memora.create_profile(details).await), expected);
        }
        assert_eq!(memora.profiles().await.unwrap().len(), 1);

        let wrong = [
            SubjectDetails {
                color: "bleu".into(),
                ..subject()
            },
            SubjectDetails {
                icon: "É".into(),
                ..subject()
            },
            SubjectDetails {
                coefficient_hundredths: 0,
                ..subject()
            },
            SubjectDetails {
                difficulty: Some(6),
                ..subject()
            },
            subject(),
        ];
        let expected = [
            InvalidInput::Color,
            InvalidInput::Icon,
            InvalidInput::Coefficient,
            InvalidInput::Difficulty,
            InvalidInput::DuplicateSubject,
        ];
        for (details, expected) in wrong.into_iter().zip(expected) {
            let refused = memora.create_subject(profile.clone(), details).await;
            assert_eq!(refusal(refused), expected);
        }
        let subjects = memora.subjects(profile.clone()).await.unwrap();
        assert_eq!(subjects.len(), 1);
        assert_eq!(subjects[0].details, subject());

        for date in ["2026-1-5", "2026-02-30", "+2026-01-05", "05/01/2026", ""] {
            let refused = memora.planning(profile.clone(), PlanningView::Day, date.into(), NOW);
            assert_eq!(refusal(refused.await), InvalidInput::Date, "{date}");
        }
        let cycle = created.cycle.id.clone();
        for score in [-1, 101, 256, i32::MIN, i32::MAX] {
            let refused = memora.simulate(profile.clone(), cycle.clone(), None, score, NOW);
            assert_eq!(refusal(refused.await), InvalidInput::RecallScore);
        }
    });
}

#[test]
fn the_checklist_waits_for_the_score_and_the_planning_shows_the_session() {
    let memora = open(":memory:".into());
    let (profile, created) = with_course(&memora);
    block_on(async {
        let due = memora.due_groups(profile.clone(), NOW).await.unwrap();
        assert_eq!((due.len(), due[0].reviews.len()), (1, 1));
        let chapter = due[0].chapter_id.clone();
        assert_eq!(chapter, created.chapter_id);
        let group = memora.open_group(profile.clone(), chapter.clone(), NOW);
        let group = group.await.unwrap();
        assert!(!group.all_scored && group.sessions[0].review.items.is_empty());
        let (review, key) = (
            group.sessions[0].review.id.clone(),
            group.sessions[0].key.clone(),
        );

        let scored = memora.confirm_score(profile.clone(), chapter, review.clone(), 80, NOW);
        let scored = scored.await.unwrap();
        let items = &scored.sessions[0].review.items;
        assert!(scored.all_scored && items.len() == 2);
        let notion = items[0].notion_id.clone();
        let checked = memora.check_notion(profile.clone(), review.clone(), notion.clone(), true);
        assert_eq!(checked.await.unwrap().progress, Some(50));
        let flagged = memora.flag_notion(profile.clone(), review.clone(), notion, true);
        let flagged = flagged.await.unwrap();
        assert!(flagged.items[0].checked && flagged.items[0].difficult);

        let stale = memora.finish_review(profile.clone(), review.clone(), 0, key.clone(), NOW);
        assert_eq!(stale.await, Err(MemoraError::Conflict));
        let done = memora.finish_review(profile.clone(), review, flagged.version, key, NOW);
        assert_eq!(done.await.unwrap().reason, Reason::Learned);

        let week = memora.planning(profile, PlanningView::Week, "2026-10-01".into(), NOW);
        let week = week.await.unwrap();
        assert_eq!((week.len(), week[0].date.as_str()), (7, "2026-09-28"));
        let marks = |day: usize| -> Vec<_> { week[day].entries.iter().map(|e| &e.mark).collect() };
        assert_eq!(marks(3), [&PlanningMark::Done { score: 80 }]);
        assert_eq!(marks(4), [&PlanningMark::Planned { recovering: false }]);
    });
}

/// T13 : deux écrans valident la même séance au même moment.
#[test]
fn two_simultaneous_validations_record_one_session() {
    let memora = open(":memory:".into());
    let (profile, created) = with_course(&memora);
    let group = memora.open_group(profile.clone(), created.chapter_id.clone(), NOW);
    let session = block_on(group).unwrap().sessions.remove(0);
    let review = session.review.id;
    let scored = memora.confirm_score(profile.clone(), created.chapter_id, review.clone(), 80, NOW);
    let version = block_on(scored).unwrap().sessions[0].review.version;
    let together = Barrier::new(2);
    let finish = || {
        together.wait();
        block_on(memora.finish_review(
            profile.clone(),
            review.clone(),
            version,
            session.key.clone(),
            NOW,
        ))
    };
    let (first, second) = thread::scope(|scope| {
        let (a, b) = (scope.spawn(finish), scope.spawn(finish));
        (a.join().unwrap(), b.join().unwrap())
    });
    assert!(first.is_ok());
    assert_eq!(first, second);
    let day = memora.planning(profile, PlanningView::Day, "2026-10-01".into(), NOW);
    assert_eq!(block_on(day).unwrap()[0].entries.len(), 1);
}

#[test]
fn closing_releases_the_file_and_the_data_is_found_again() {
    let dir = TempDir::new("close");
    let memora = open(dir.base());
    let (profile, _) = with_course(&memora);
    block_on(memora.switch_profile(profile.clone())).unwrap();
    block_on(memora.shutdown());
    assert_eq!(block_on(memora.profiles()), Err(MemoraError::Closed));
    // Windows refuse de renommer un fichier encore ouvert.
    let moved = dir.0.join("moved.sqlite");
    fs::rename(dir.base(), &moved).unwrap();
    let memora = open(moved.to_str().unwrap().into());
    let active = block_on(memora.active_profile()).unwrap().unwrap();
    assert_eq!((active.id, active.details), (profile, student()));
    block_on(memora.shutdown());
}
