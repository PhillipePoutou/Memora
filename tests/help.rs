//! Aide après trois échecs de suite (MJ-ALGO-006). Données fictives seulement.
mod common;

use chrono::NaiveDate;
use common::TempDb;
use memora::{
    domain::{
        course::{ChapterDetails, ChapterId, CourseDetails, CourseId, NotionDetails, NotionId},
        cycle::{CycleId, Target},
        engine::Score,
        help::{Help, Tip},
        preferences::Preferences,
        profile::{Invalid, ProfileDetails, ProfileId},
        program::{CollegeGrade, Program},
        review::{ReviewId, Session},
        subject::{PALETTE, SubjectDetails, SubjectId},
        support::{Content, Draft, Face, Piece, Segment},
    },
    storage::Store,
    usecases::{
        Error, courses, engine, help, history, planning, profiles, review, subjects, supports,
    },
};

/// Midi UTC, le 21 décembre 2026.
const J0: i64 = 1_797_854_400;

struct Lesson {
    owner: ProfileId,
    subject: SubjectId,
    chapter: ChapterId,
    course: CourseId,
    notions: Vec<NotionId>,
    cycle: CycleId,
}

fn score(percent: i64) -> Score {
    Score::new(percent).unwrap()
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

/// Un cours de deux notions, et son cycle au J0 du 21 décembre.
fn lesson(store: &Store) -> Lesson {
    let owner = profile(store, "Élève fictif");
    let details = SubjectDetails::new("Maths", PALETTE[0]);
    let subject = subjects::create(store, &owner, details).unwrap().id;
    let details = ChapterDetails {
        title: "Fractions".into(),
        description: None,
    };
    let chapter = courses::create_chapter(store, &owner, &subject, details)
        .unwrap()
        .id;
    let start = "2026-12-21".parse().unwrap();
    let details = CourseDetails::new(start);
    let course = courses::create_course(store, &owner, &chapter, details)
        .unwrap()
        .id;
    let notions = ["Somme", "Produit"]
        .map(|title| {
            let details = NotionDetails::new(title);
            courses::add_notion(store, &owner, &course, details)
                .unwrap()
                .id
        })
        .to_vec();
    let target = Target::Course(course.clone());
    let cycle = courses::open_cycle(store, &owner, &target, start)
        .unwrap()
        .id;
    Lesson {
        owner,
        subject,
        chapter,
        course,
        notions,
        cycle,
    }
}

/// L'instant, midi UTC, du jour où le cycle attend sa révision.
fn due(store: &Store, l: &Lesson) -> i64 {
    let cycle = courses::cycle(store, &l.owner, &l.cycle).unwrap();
    let start: NaiveDate = "2026-12-21".parse().unwrap();
    let days = (cycle.due.unwrap() - start).num_days();
    J0 + days * 86_400
}

/// Ouvre la séance attendue et confirme le score.
fn scored(store: &Store, l: &Lesson, percent: i64) -> Session {
    let now = due(store, l);
    let mut session = review::open(store, &l.owner, &l.cycle, now).unwrap();
    session.review =
        review::confirm_score(store, &l.owner, &session.review.id, score(percent)).unwrap();
    session
}

fn asked(store: &Store, l: &Lesson, id: &ReviewId) -> Option<Help> {
    help::for_review(store, &l.owner, id, J0).unwrap()
}

/// Termine la séance et rend l'aide proposée avant de la valider.
fn finish(store: &Store, l: &Lesson, session: &Session) -> Option<Help> {
    let offered = asked(store, l, &session.review.id);
    let (id, now) = (&session.review.id, due(store, l));
    let version = session.review.version;
    review::finish(store, &l.owner, id, version, &session.key, now).unwrap();
    offered
}

fn play(store: &Store, l: &Lesson, percent: i64) -> Option<Help> {
    let session = scored(store, l, percent);
    finish(store, l, &session)
}

#[test]
fn two_failures_offer_nothing_and_the_third_offers_help_once() {
    let db = TempDb::new("aide-trois");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store);
    // J0 à 0 % : aucun échec.
    assert_eq!(play(&store, &l, 0), None);
    assert_eq!(play(&store, &l, 40), None);
    // Un zéro est un échec, et la reprise qu'il ouvre ne remet rien à zéro.
    assert_eq!(play(&store, &l, 0), None);
    let third = scored(&store, &l, 30);
    let offered = asked(&store, &l, &third.review.id).unwrap();
    assert_eq!(
        offered.tips(),
        [Tip::ActiveRecall, Tip::SplitChapter, Tip::FragileNotions]
    );
    assert!(offered.fragile.is_empty() && offered.cards.is_empty());
    // Après un redémarrage, la séance reprise porte la même proposition.
    drop(store);
    let store = Store::open(db.path()).unwrap();
    let resumed = review::open(&store, &l.owner, &l.cycle, due(&store, &l)).unwrap();
    assert_eq!(resumed.review, third.review);
    assert_eq!(asked(&store, &l, &resumed.review.id), Some(offered.clone()));
    finish(&store, &l, &resumed);
    // La séance terminée rend la même réponse, les suivantes n'en proposent plus.
    assert_eq!(asked(&store, &l, &third.review.id), Some(offered.clone()));
    assert_eq!(play(&store, &l, 30), None);
    assert_eq!(play(&store, &l, 30), None);
    // Les échecs venus ensuite ne changent pas la réponse de la troisième.
    assert_eq!(asked(&store, &l, &third.review.id), Some(offered));
}

#[test]
fn each_cycle_counts_its_own_failures() {
    let db = TempDb::new("aide-cycles");
    let store = Store::open(db.path()).unwrap();
    let mut l = lesson(&store);
    for percent in [0, 10, 10] {
        play(&store, &l, percent);
    }
    let first = l.cycle.clone();
    let target = Target::Chapter(l.chapter.clone());
    let start = "2026-12-21".parse().unwrap();
    l.cycle = courses::open_cycle(&store, &l.owner, &target, start)
        .unwrap()
        .id;
    // Les échecs du cours ne s'ajoutent pas à ceux du chapitre.
    for percent in [0, 10, 10] {
        assert_eq!(play(&store, &l, percent), None);
    }
    assert!(play(&store, &l, 10).is_some());
    l.cycle = first;
    assert!(play(&store, &l, 10).is_some());
}

#[test]
fn a_success_resets_the_count() {
    let db = TempDb::new("aide-reussite");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store);
    for percent in [0, 10, 10, 50, 10, 10] {
        assert_eq!(play(&store, &l, percent), None, "{percent}");
    }
    assert!(play(&store, &l, 10).is_some());
    // Après une nouvelle réussite, une nouvelle série peut la proposer.
    for percent in [60, 10, 10] {
        assert_eq!(play(&store, &l, percent), None, "{percent}");
    }
    assert!(play(&store, &l, 10).is_some());
}

#[test]
fn refusing_changes_neither_score_nor_history_and_the_session_goes_on() {
    let db = TempDb::new("aide-refus");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store);
    for percent in [0, 10, 10] {
        play(&store, &l, percent);
    }
    let session = scored(&store, &l, 10);
    let id = &session.review.id;
    let cycle = courses::cycle(&store, &l.owner, &l.cycle).unwrap();
    let results = engine::attempts(&store, &l.owner, &l.cycle).unwrap();
    let past = history::read(&store, &l.owner, &l.subject, None).unwrap();

    // Refuser ne demande aucun appel : seule la proposition a été lue.
    assert!(asked(&store, &l, id).is_some());
    assert_eq!(
        review::review(&store, &l.owner, id).unwrap(),
        session.review
    );
    assert_eq!(courses::cycle(&store, &l.owner, &l.cycle).unwrap(), cycle);
    let after = engine::attempts(&store, &l.owner, &l.cycle).unwrap();
    assert_eq!(after, results);
    let after = history::read(&store, &l.owner, &l.subject, None).unwrap();
    assert_eq!(after, past);

    // La séance continue avec la version affichée avant la proposition.
    let version = session.review.version;
    let now = due(&store, &l);
    let done = review::finish(&store, &l.owner, id, version, &session.key, now).unwrap();
    assert_eq!(done.attempt.score, score(10));
}

#[test]
fn simulations_do_not_count() {
    let db = TempDb::new("aide-simulation");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store);
    for percent in [0, 10] {
        play(&store, &l, percent);
    }
    for _ in 0..3 {
        planning::simulate(&store, &l.owner, &l.cycle, None, score(0), due(&store, &l)).unwrap();
    }
    assert_eq!(play(&store, &l, 10), None);
    assert!(play(&store, &l, 10).is_some());
}

#[test]
fn help_shows_the_flagged_notions_and_the_reachable_cards() {
    let db = TempDb::new("aide-contenu");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store);
    let add = |content, link| {
        let draft = Draft {
            subject_id: l.subject.clone(),
            deck_id: None,
            content,
            links: vec![link],
        };
        supports::create(&store, &l.owner, draft).unwrap()
    };
    let card = |front: &str| Content::Card {
        front: front.into(),
        back: "Réponse".into(),
    };
    // Liées au chapitre et à une notion : proposées. Une fiche n'est pas une carte.
    add(card("Chapitre"), Target::Chapter(l.chapter.clone()));
    add(card("Notion"), Target::Notion(l.notions[0].clone()));
    let segments = vec![Segment::Hidden("Réponse".into())];
    add(
        Content::Cloze { segments },
        Target::Course(l.course.clone()),
    );
    let sheet = Content::Sheet {
        title: "Fiche".into(),
        body: "Texte".into(),
    };
    add(sheet, Target::Course(l.course.clone()));
    // Liée à un autre chapitre : hors de portée de ce J.
    let details = ChapterDetails {
        title: "Géométrie".into(),
        description: None,
    };
    let other = courses::create_chapter(&store, &l.owner, &l.subject, details).unwrap();
    add(card("Ailleurs"), Target::Chapter(other.id));
    for percent in [0, 10, 10] {
        play(&store, &l, percent);
    }
    let session = scored(&store, &l, 10);
    let id = &session.review.id;
    review::flag_difficult(&store, &l.owner, id, &l.notions[1], true).unwrap();
    let offered = asked(&store, &l, id).unwrap();
    let fragile: Vec<_> = offered.fragile.iter().map(|i| i.title.as_str()).collect();
    assert_eq!(fragile, ["Produit"]);
    let fronts: Vec<_> = offered.cards.iter().map(|c| c.face.clone()).collect();
    let front = |front: &str| Face::Card {
        front: front.into(),
    };
    // Un texte à trous y arrive troué, sans ses solutions.
    let holed = Face::Cloze {
        pieces: vec![Piece::Gap],
    };
    assert_eq!(fronts, [front("Chapitre"), front("Notion"), holed]);
    assert_eq!(offered.tips().last(), Some(&Tip::Cards));
}

#[test]
fn help_needs_a_current_scored_session_of_the_same_profile() {
    let db = TempDb::new("aide-acces");
    let store = Store::open(db.path()).unwrap();
    let l = lesson(&store);
    let session = review::open(&store, &l.owner, &l.cycle, J0).unwrap();
    let id = &session.review.id;
    assert_eq!(
        help::for_review(&store, &l.owner, id, J0),
        Err(Error::Invalid(Invalid::MissingRecallScore))
    );
    review::confirm_score(&store, &l.owner, id, score(0)).unwrap();
    let other = profile(&store, "Autre élève fictif");
    assert_eq!(
        help::for_review(&store, &other, id, J0),
        Err(Error::NotFound)
    );
    // Le cycle avance sans la séance restée ouverte.
    let cycle = courses::cycle(&store, &l.owner, &l.cycle).unwrap();
    engine::complete_step(&store, &l.owner, &l.cycle, cycle.version, J0, score(0)).unwrap();
    assert_eq!(
        help::for_review(&store, &l.owner, id, J0),
        Err(Error::Conflict)
    );
}
