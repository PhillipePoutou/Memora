//! Groupement par chapitre (MJ-ALGO-004). Données fictives seulement.
mod common;

use common::TempDb;
use memora::{
    domain::{
        course::{ChapterDetails, ChapterId, CourseDetails, CourseId, NotionDetails},
        cycle::{CycleId, Target},
        engine::{Reason, RuleVersion, Score},
        group::{GroupSession, by_chapter},
        history::Ratio,
        planning::Card,
        preferences::Preferences,
        priority::{Item, Measures},
        profile::{Invalid, ProfileDetails, ProfileId},
        program::{CollegeGrade, Program},
        review::Session,
        subject::{IconId, PALETTE, SubjectDetails, SubjectId},
        support::{Content, Draft},
    },
    storage::Store,
    usecases::{Error, courses, engine, group, help, profiles, review, subjects, supports},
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

fn subject(store: &Store, owner: &ProfileId, name: &str) -> SubjectId {
    let details = SubjectDetails::new(name, PALETTE[0]);
    subjects::create(store, owner, details).unwrap().id
}

fn chapter(store: &Store, owner: &ProfileId, subject: &SubjectId, title: &str) -> ChapterId {
    let details = ChapterDetails::new(title);
    courses::create_chapter(store, owner, subject, details)
        .unwrap()
        .id
}

/// Un cours d'une notion, portant le même titre.
fn course(store: &Store, owner: &ProfileId, chapter: &ChapterId, title: &str) -> CourseId {
    let details = CourseDetails {
        title: Some(title.into()),
        ..CourseDetails::new("2026-12-21".parse().unwrap())
    };
    let course = courses::create_course(store, owner, chapter, details)
        .unwrap()
        .id;
    courses::add_notion(store, owner, &course, NotionDetails::new(title)).unwrap();
    course
}

fn cycle(store: &Store, owner: &ProfileId, target: Target) -> CycleId {
    let start = "2026-12-21".parse().unwrap();
    courses::open_cycle(store, owner, &target, start)
        .unwrap()
        .id
}

/// Valide la révision attendue, hors séance, `days` jours après le 21 décembre.
fn run(store: &Store, owner: &ProfileId, id: &CycleId, days: i64, percent: i64) {
    let version = courses::cycle(store, owner, id).unwrap().version;
    engine::complete_step(store, owner, id, version, on(days), score(percent)).unwrap();
}

/// Deux cours d'un même chapitre, dont les cycles attendent leur J3 le 24.
struct Pair {
    owner: ProfileId,
    chapter: ChapterId,
    cycles: [CycleId; 2],
}

fn pair(store: &Store) -> Pair {
    let owner = profile(store, "A");
    let maths = subject(store, &owner, "Maths");
    let chapter = chapter(store, &owner, &maths, "Fractions");
    let cycles = ["Somme", "Produit"].map(|title| {
        let course = course(store, &owner, &chapter, title);
        let id = cycle(store, &owner, Target::Course(course));
        run(store, &owner, &id, 0, 0);
        // Sous le seuil majoré de 20 points : ni fenêtre, les deux J3 tombent le 24.
        run(store, &owner, &id, 1, 60);
        id
    });
    Pair {
        owner,
        chapter,
        cycles,
    }
}

impl Pair {
    fn open(&self, store: &Store) -> GroupSession {
        group::open(store, &self.owner, &self.chapter, on(3)).unwrap()
    }

    fn confirm(&self, store: &Store, section: &Session, percent: i64) -> GroupSession {
        let id = &section.review.id;
        group::confirm_score(store, &self.owner, &self.chapter, id, score(percent), on(3)).unwrap()
    }

    fn complete(&self, store: &Store, section: &Session) -> bool {
        group::scores_complete(store, &self.owner, &section.review.id, on(3)).unwrap()
    }
}

fn section<'a>(group: &'a GroupSession, cycle: &CycleId) -> &'a Session {
    let found = group.sections.iter().find(|s| s.review.cycle_id == *cycle);
    found.unwrap()
}

fn titles(section: &Session) -> Vec<&str> {
    section
        .review
        .items
        .iter()
        .map(|i| i.title.as_str())
        .collect()
}

#[test]
fn one_bubble_hides_every_list_until_all_scores_are_in() {
    let db = TempDb::new("group-hidden");
    let store = Store::open(db.path()).unwrap();
    let pair = pair(&store);
    let [first, second] = &pair.cycles;

    let listed = group::due(&store, &pair.owner, on(3)).unwrap().groups;
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].chapter, pair.chapter);
    assert_eq!(listed[0].date, "2026-12-24".parse().unwrap());
    assert_eq!(listed[0].cycles(), 2);

    let opened = pair.open(&store);
    assert_eq!((opened.cycles(), opened.all_scored()), (2, false));
    assert!(opened.sections.iter().all(|s| s.review.items.is_empty()));

    let half = pair.confirm(&store, section(&opened, first), 40);
    assert!(!half.all_scored());
    assert!(half.sections.iter().all(|s| s.review.items.is_empty()));
    assert!(!pair.complete(&store, section(&half, first)));
    assert!(!pair.complete(&store, section(&half, second)));
    // Rouvrir la bulle ne révèle rien non plus, et garde le score.
    let again = pair.open(&store);
    assert!(section(&again, first).review.items.is_empty());
    assert_eq!(section(&again, first).review.score, Some(score(40)));

    let full = pair.confirm(&store, section(&again, second), 90);
    assert!(full.all_scored());
    assert_eq!(titles(section(&full, first)), ["Somme"]);
    assert_eq!(titles(section(&full, second)), ["Produit"]);
    assert!(pair.complete(&store, section(&full, first)));
}

#[test]
fn the_supports_of_the_chapter_wait_for_the_last_score() {
    let db = TempDb::new("group-supports");
    let store = Store::open(db.path()).unwrap();
    let pair = pair(&store);
    let [first, second] = &pair.cycles;
    let subject = courses::chapter(&store, &pair.owner, &pair.chapter)
        .unwrap()
        .subject_id;
    let draft = Draft {
        subject_id: subject,
        deck_id: None,
        content: Content::Sheet {
            title: "Commune".into(),
            body: "Texte fictif".into(),
        },
        links: vec![Target::Chapter(pair.chapter.clone())],
    };
    let common = supports::create(&store, &pair.owner, draft).unwrap().id;
    let opened = pair.open(&store);
    let id = &section(&opened, first).review.id;
    let offered = || {
        supports::for_review(&store, &pair.owner, id, on(3))
            .map(|found| found.into_iter().map(|s| s.id).collect::<Vec<_>>())
    };

    pair.confirm(&store, section(&opened, first), 40);
    assert_eq!(offered(), Err(Error::Invalid(Invalid::MissingRecallScore)));
    let full = pair.confirm(&store, section(&opened, second), 90);
    assert_eq!(offered(), Ok(vec![common.clone()]));

    // Terminé sur un échec, le J revient le lendemain : la séance faite garde ses
    // supports.
    let done = section(&full, first);
    let version = review::review(&store, &pair.owner, id).unwrap().version;
    review::finish(&store, &pair.owner, id, version, &done.key, on(3)).unwrap();
    let next_day = supports::for_review(&store, &pair.owner, id, on(4));
    assert_eq!(next_day.map(|found| found.len()), Ok(1));
    // Sa voisine, encore ouverte, attend le nouveau score.
    let open = &section(&full, second).review.id;
    assert_eq!(
        group::scores_complete(&store, &pair.owner, open, on(4)),
        Ok(false)
    );
}

#[test]
fn the_help_after_three_failures_waits_for_the_last_score_too() {
    let db = TempDb::new("group-help");
    let store = Store::open(db.path()).unwrap();
    let pair = pair(&store);
    let [weak, other] = &pair.cycles;
    // Deux échecs au J3 : le troisième se joue dans la bulle, le 26.
    run(&store, &pair.owner, weak, 3, 40);
    run(&store, &pair.owner, weak, 4, 40);
    let opened = group::open(&store, &pair.owner, &pair.chapter, on(5)).unwrap();
    let id = &section(&opened, weak).review.id;
    let confirm = |review| {
        group::confirm_score(&store, &pair.owner, &pair.chapter, review, score(40), on(5)).unwrap()
    };
    let offered = || help::for_review(&store, &pair.owner, id, on(5)).map(|h| h.is_some());

    confirm(id);
    assert_eq!(offered(), Err(Error::Invalid(Invalid::MissingRecallScore)));
    confirm(&section(&opened, other).review.id);
    assert_eq!(offered(), Ok(true));
}

#[test]
fn a_partial_validation_leaves_the_others_open_and_two_j3_go_their_own_way() {
    let db = TempDb::new("group-partial");
    let store = Store::open(db.path()).unwrap();
    let pair = pair(&store);
    let [weak, strong] = &pair.cycles;
    let opened = pair.open(&store);
    pair.confirm(&store, section(&opened, weak), 40);
    let full = pair.confirm(&store, section(&opened, strong), 90);
    let waiting = courses::cycle(&store, &pair.owner, weak).unwrap();

    let finish = |session: &Session| {
        let current = review::review(&store, &pair.owner, &session.review.id).unwrap();
        review::finish(
            &store,
            &pair.owner,
            &current.id,
            current.version,
            &session.key,
            on(3),
        )
        .unwrap()
    };
    let passed = finish(section(&full, strong));
    assert_eq!(
        (passed.attempt.step.day(), passed.reason),
        (3, Reason::Passed)
    );
    // Règles 2 : 90 % ouvre un jour de plus, libre et donc retenu.
    let next = passed.next.unwrap();
    assert_eq!(
        (next.step.day(), next.due),
        (7, "2026-12-29".parse().unwrap())
    );

    // L'autre J n'a pas bougé, sa séance non plus.
    assert_eq!(courses::cycle(&store, &pair.owner, weak).unwrap(), waiting);
    // Un second onglet note la section terminée : conflit.
    let done = &section(&full, strong).review.id;
    assert_eq!(
        group::confirm_score(&store, &pair.owner, &pair.chapter, done, score(90), on(3)),
        Err(Error::Conflict)
    );
    let rest = pair.open(&store);
    assert_eq!(rest.cycles(), 1);
    assert!(rest.all_scored());
    assert_eq!(section(&rest, weak).review, section(&full, weak).review);
    assert_eq!(titles(section(&rest, weak)), ["Somme"]);

    let failed = finish(section(&rest, weak));
    assert_eq!(
        (failed.attempt.step.day(), failed.reason),
        (3, Reason::BelowThreshold)
    );
    let next = failed.next.unwrap();
    assert_eq!(
        (next.step.day(), next.due),
        (3, "2026-12-25".parse().unwrap())
    );
    // Deux historiques, chacun avec son score, et deux échéances.
    let last = |id| {
        let attempts = engine::attempts(&store, &pair.owner, id).unwrap();
        (attempts.len(), attempts.last().unwrap().score)
    };
    assert_eq!(last(weak), (3, score(40)));
    assert_eq!(last(strong), (3, score(90)));
    let strong = courses::cycle(&store, &pair.owner, strong).unwrap();
    assert_eq!(strong.due, Some("2026-12-29".parse().unwrap()));

    assert_eq!(
        group::open(&store, &pair.owner, &pair.chapter, on(3)),
        Err(Error::NotFound)
    );
}

/// Sous l'adaptation (#12), la section validée en second voit l'essai et la date de
/// la première, sans que sa suite en soit changée ici.
#[test]
fn the_order_of_validation_does_not_mix_the_two_outcomes() {
    for (name, weak_first) in [("group-weak-first", true), ("group-strong-first", false)] {
        let db = TempDb::new(name);
        let store = Store::open(db.path()).unwrap();
        let pair = pair(&store);
        let [weak, strong] = &pair.cycles;
        let opened = pair.open(&store);
        pair.confirm(&store, section(&opened, weak), 40);
        let full = pair.confirm(&store, section(&opened, strong), 90);
        let order = if weak_first {
            [weak, strong]
        } else {
            [strong, weak]
        };
        for id in order {
            let session = section(&full, id);
            let review = &session.review;
            review::finish(
                &store,
                &pair.owner,
                &review.id,
                review.version,
                &session.key,
                on(3),
            )
            .unwrap();
        }
        let next = |id| {
            let cycle = courses::cycle(&store, &pair.owner, id).unwrap();
            (cycle.step.day(), cycle.due.unwrap().to_string())
        };
        assert_eq!(next(weak), (3, "2026-12-25".into()), "{name}");
        assert_eq!(next(strong), (7, "2026-12-29".into()), "{name}");
    }
}

#[test]
fn a_score_given_before_the_cycle_moved_no_longer_counts() {
    let db = TempDb::new("group-stale");
    let store = Store::open(db.path()).unwrap();
    let pair = pair(&store);
    let [moved, kept] = &pair.cycles;
    let opened = pair.open(&store);
    pair.confirm(&store, section(&opened, moved), 40);
    pair.confirm(&store, section(&opened, kept), 90);
    let stale = section(&opened, moved).review.id.clone();
    let other = &section(&opened, kept).review.id;

    // Validé hors séance, le J revient le lendemain.
    run(&store, &pair.owner, moved, 3, 40);
    let again = |day| {
        group::confirm_score(
            &store,
            &pair.owner,
            &pair.chapter,
            &stale,
            score(40),
            on(day),
        )
    };
    assert_eq!(again(3), Err(Error::NotFound));
    assert_eq!(again(4), Err(Error::Conflict));
    assert_eq!(
        group::scores_complete(&store, &pair.owner, other, on(4)),
        Ok(false)
    );
}

#[test]
fn a_homonym_chapter_of_another_subject_or_profile_stays_apart() {
    let db = TempDb::new("group-homonym");
    let store = Store::open(db.path()).unwrap();
    let a = profile(&store, "A");
    let open = |owner: &ProfileId, name: &str| {
        let subject = subject(&store, owner, name);
        let chapter = chapter(&store, owner, &subject, "Bases");
        let course = course(&store, owner, &chapter, "Cours");
        cycle(&store, owner, Target::Course(course));
        chapter
    };
    let maths = open(&a, "Maths");
    let history = open(&a, "Histoire");
    let b = profile(&store, "B");
    let theirs = open(&b, "Maths");

    let groups = group::due(&store, &a, on(0)).unwrap().groups;
    let mut chapters: Vec<_> = groups.iter().map(|g| g.chapter.clone()).collect();
    chapters.sort_by(|x, y| x.as_str().cmp(y.as_str()));
    let mut expected = [maths.clone(), history];
    expected.sort_by(|x, y| x.as_str().cmp(y.as_str()));
    assert_eq!(chapters, expected);
    assert!(groups.iter().all(|g| g.cycles() == 1));

    let mine = group::open(&store, &a, &maths, on(0)).unwrap();
    assert_eq!(mine.cycles(), 1);
    assert_eq!(group::open(&store, &b, &maths, on(0)), Err(Error::NotFound));
    let id = &mine.sections[0].review.id;
    assert_eq!(
        group::scores_complete(&store, &b, id, on(0)),
        Err(Error::NotFound)
    );
    // Une séance d'une autre bulle n'est pas notée par celle-ci, et le refus
    // n'ouvre aucune séance dans la bulle visée.
    let other = group::open(&store, &b, &theirs, on(0)).unwrap();
    let foreign = &other.sections[0].review.id;
    assert_eq!(
        group::confirm_score(&store, &b, &maths, foreign, score(50), on(0)),
        Err(Error::NotFound)
    );
    let elsewhere = group::due(&store, &a, on(0)).unwrap().groups;
    let history = elsewhere.iter().find(|g| g.chapter != maths).unwrap();
    assert_eq!(
        group::confirm_score(&store, &a, &history.chapter, id, score(50), on(0)),
        Err(Error::NotFound)
    );
    assert_eq!(review::review(&store, &a, id).unwrap().score, None);
    let rows: i64 = rusqlite::Connection::open(db.path())
        .unwrap()
        .query_row("SELECT count(*) FROM reviews", [], |r| r.get(0))
        .unwrap();
    // Celle de A en maths et celle de B : rien en histoire.
    assert_eq!(rows, 2);
    // Le J sans score d'un autre chapitre ne retient pas celui-ci.
    group::confirm_score(&store, &a, &maths, id, score(50), on(0)).unwrap();
    assert_eq!(group::scores_complete(&store, &a, id, on(0)), Ok(true));
}

#[test]
fn late_chapter_and_notion_reviews_join_the_day_but_future_ones_do_not() {
    let db = TempDb::new("group-late");
    let store = Store::open(db.path()).unwrap();
    let pair = pair(&store);
    let [late, ahead] = &pair.cycles;
    // Le second passe son J3 : il revient le 28.
    run(&store, &pair.owner, ahead, 3, 70);
    let whole = cycle(&store, &pair.owner, Target::Chapter(pair.chapter.clone()));
    let extra = course(&store, &pair.owner, &pair.chapter, "Quotient");
    let notion = courses::notions(&store, &pair.owner, &extra).unwrap()[0]
        .id
        .clone();
    let single = cycle(&store, &pair.owner, Target::Notion(notion));

    let groups = group::due(&store, &pair.owner, on(5)).unwrap().groups;
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].date, "2026-12-26".parse().unwrap());
    let ids: Vec<_> = groups[0]
        .items
        .iter()
        .map(|i| i.card.cycle_id.clone())
        .collect();
    assert_eq!(groups[0].cycles(), 3);
    for id in [late, &whole, &single] {
        assert!(ids.contains(id));
    }

    // Les scores des trois sont attendus, pas celui du J à venir.
    let mut opened = group::open(&store, &pair.owner, &pair.chapter, on(5)).unwrap();
    // La notion en dernier : son seul score manquant retient le groupe.
    let first = section(&opened, late).review.id.clone();
    for id in [late, &whole, &single] {
        let review = &section(&opened, id).review.id;
        assert!(!opened.all_scored());
        assert_ne!(
            group::scores_complete(&store, &pair.owner, &first, on(5)),
            Ok(true)
        );
        opened = group::confirm_score(&store, &pair.owner, &pair.chapter, review, score(70), on(5))
            .unwrap();
    }
    assert!(opened.all_scored());
    let review = &opened.sections[0].review.id;
    assert_eq!(
        group::scores_complete(&store, &pair.owner, review, on(5)),
        Ok(true)
    );
    // Le 28, le J resté en attente rejoint le groupe : son score manque.
    assert_eq!(
        group::scores_complete(&store, &pair.owner, review, on(7)),
        Ok(false)
    );
}

#[test]
fn a_bubble_takes_the_place_of_its_first_review_and_keeps_their_order() {
    let item = |cycle: &str, chapter: &str| Item {
        card: Card {
            cycle_id: CycleId::new(cycle),
            target: Target::Chapter(ChapterId::new(chapter)),
            subject_name: "Maths".into(),
            subject_icon: IconId::default(),
            subject_color: PALETTE[0],
            chapter_title: "Bases".into(),
            course_date: None,
        },
        chapter: ChapterId::new(chapter),
        step: RuleVersion::V1.first(),
        due: "2026-12-21".parse().unwrap(),
        initial: "2026-12-21".parse().unwrap(),
        retry: false,
        measures: Measures {
            exam_in: None,
            difficult: Ratio::default(),
            days_late: 0,
            recalls: Ratio::default(),
        },
    };
    let items = vec![
        item("d", "y"),
        item("c", "x"),
        item("b", "y"),
        item("a", "x"),
    ];
    let groups = by_chapter("2026-12-21".parse().unwrap(), items);
    let order: Vec<_> = groups
        .iter()
        .map(|g| {
            let cycles: Vec<_> = g.items.iter().map(|i| i.card.cycle_id.as_str()).collect();
            (g.chapter.as_str(), cycles)
        })
        .collect();
    assert_eq!(order, [("y", vec!["d", "b"]), ("x", vec!["c", "a"])]);
}
