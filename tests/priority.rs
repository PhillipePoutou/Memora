//! Tri des priorités (MJ-ALGO-002). Données fictives seulement.
mod common;

use common::TempDb;
use memora::{
    domain::{
        course::{ChapterDetails, ChapterId, CourseDetails, NotionDetails},
        cycle::{CycleId, Target},
        engine::{RuleVersion, Score},
        exam::{ExamDetails, ExamKind, ExamState, Outcome, Scale},
        history::Ratio,
        planning::Card,
        preferences::Preferences,
        priority::{Components, Item, Measures, Priority, Ranking, rank},
        profile::{ProfileDetails, ProfileId},
        program::{CollegeGrade, Program},
        subject::{IconId, PALETTE, SubjectDetails, SubjectId},
    },
    storage::Store,
    usecases::{Error, courses, engine, exams, priority, profiles, subjects},
};

/// Midi UTC, le 21 décembre 2026.
const J0: i64 = 1_797_854_400;

/// Le même moment, `days` jours plus tard.
fn on(days: i64) -> i64 {
    J0 + days * 86_400
}

fn ratio(count: u32, total: u32) -> Ratio {
    Ratio { count, total }
}

fn measures(exam_in: Option<i64>, days_late: i64) -> Measures {
    Measures {
        exam_in,
        difficult: ratio(1, 2),
        days_late,
        recalls: ratio(3, 4),
    }
}

fn item(id: &str, measures: Measures, retry: bool, due: &str) -> Item {
    Item {
        card: Card {
            cycle_id: CycleId::new(id),
            target: Target::Chapter(ChapterId::new("c")),
            subject_name: "Maths".into(),
            subject_icon: IconId::default(),
            subject_color: PALETTE[0],
            chapter_title: "Fractions".into(),
            course_date: None,
        },
        chapter: ChapterId::new("c"),
        step: RuleVersion::V1.first(),
        due: due.parse().unwrap(),
        initial: due.parse().unwrap(),
        retry,
        measures,
    }
}

fn ids(items: &[Item]) -> Vec<&str> {
    items.iter().map(|i| i.card.cycle_id.as_str()).collect()
}

#[test]
fn the_two_proposed_vectors_give_72_and_44() {
    for (e, d, r, h, expected) in [(100, 80, 20, 60, 7_200), (0, 60, 100, 40, 4_400)] {
        let priority = Priority::weighted(e, d, r, h).unwrap();
        assert_eq!(priority.hundredths(), expected);
        let components = Components {
            exam: e,
            difficulty: Some(d),
            lateness: r,
            history: Some(h),
        };
        assert_eq!(components.priority(), Some(priority));
    }
    let all = Priority::weighted(100, 100, 100, 100).unwrap();
    assert_eq!(all.hundredths(), 10_000);
    for refused in [
        (101, 0, 0, 0),
        (0, 101, 0, 0),
        (0, 0, 101, 0),
        (0, 0, 0, 101),
    ] {
        let (e, d, r, h) = refused;
        assert_eq!(Priority::weighted(e, d, r, h), None);
    }
}

#[test]
fn each_component_is_normalized_on_100() {
    for (days, expected) in [
        (None, 0),
        (Some(0), 100),
        (Some(1), 92),
        (Some(7), 50),
        (Some(13), 7),
        (Some(14), 0),
        (Some(400), 0),
        (Some(-1), 0),
    ] {
        assert_eq!(measures(days, 0).components().exam, expected, "{days:?}");
    }
    for (days, expected) in [(0, 0), (1, 7), (7, 50), (14, 100), (90, 100), (-3, 0)] {
        assert_eq!(measures(None, days).components().lateness, expected);
    }
    let with = |difficult, recalls| {
        let measures = Measures {
            difficult,
            recalls,
            ..measures(None, 0)
        };
        measures.components()
    };
    let none = with(ratio(0, 0), ratio(0, 2));
    assert_eq!((none.difficulty, none.history), (None, None));
    assert_eq!(none.priority(), None);
    let easy = with(ratio(0, 3), ratio(3, 3));
    assert_eq!((easy.difficulty, easy.history), (Some(0), Some(0)));
    let hard = with(ratio(3, 3), ratio(0, 3));
    assert_eq!((hard.difficulty, hard.history), (Some(100), Some(100)));
    let third = with(ratio(1, 3), ratio(2, 3));
    assert_eq!((third.difficulty, third.history), (Some(33), Some(33)));
}

#[test]
fn the_fallback_orders_by_exam_then_retry_then_due_date_then_identifier() {
    let day = "2026-12-21";
    let expected = [
        item("z", measures(Some(2), 0), false, day),
        item("y", measures(Some(5), 0), true, day),
        item("x", measures(Some(5), 0), false, day),
        // Un contrôle hors de l'horizon ne passe pas devant un rattrapage.
        item("w", measures(None, 0), true, day),
        item("v", measures(Some(30), 9), false, "2026-12-12"),
        item("a", measures(None, 0), false, day),
        item("b", measures(None, 0), false, day),
    ];
    assert_eq!(Ranking::ACTIVE, Ranking::Fallback);
    for turn in 0..expected.len() {
        let mut items = expected.to_vec();
        items.rotate_left(turn);
        items.reverse();
        assert_eq!(rank(&mut items, Ranking::ACTIVE), Ranking::Fallback);
        assert_eq!(ids(&items), ids(&expected));
    }
}

#[test]
fn weights_order_by_priority_only_when_every_item_has_all_components() {
    let day = "2026-12-21";
    let exam = item("exam", measures(Some(7), 0), false, day);
    let late = item("late", measures(None, 90), false, day);
    let mut items = vec![late.clone(), exam.clone()];
    // D 50 et H 25 pour les deux. E 50 donne P 36,25 ; R 100 donne P 38,75.
    assert_eq!(rank(&mut items, Ranking::Weighted), Ranking::Weighted);
    assert_eq!(ids(&items), ["late", "exam"]);
    assert_eq!(rank(&mut items, Ranking::Fallback), Ranking::Fallback);
    assert_eq!(ids(&items), ["exam", "late"]);

    // À P égale, l'ordre de repli départage.
    let twin = item("aaa", measures(None, 90), true, day);
    let mut equal = vec![late.clone(), twin];
    rank(&mut equal, Ranking::Weighted);
    assert_eq!(ids(&equal), ["aaa", "late"]);

    let mut unknown = item("unknown", measures(None, 0), false, day);
    unknown.measures.recalls = ratio(0, 0);
    let mut items = vec![late, unknown, exam];
    assert_eq!(rank(&mut items, Ranking::Weighted), Ranking::Fallback);
    assert_eq!(ids(&items), ["exam", "late", "unknown"]);
}

#[test]
fn every_component_is_explained_even_when_it_is_missing() {
    let full = item("a", measures(Some(7), 7), true, "2026-12-14").to_string();
    assert_eq!(
        full,
        "Contrôle : dans 7 j, 50 sur 100.\n\
         Difficulté du cours : 1 notion(s) difficile(s) sur 2, 50 sur 100.\n\
         Retard : 7 j, 50 sur 100.\n\
         Difficulté historique de la matière : 1 restitution(s) sous le seuil sur 4, 25 sur 100.\n\
         Rattrapage en cours.\n\
         Prévu le 14/12/2026.\n"
    );
    let mut empty = item("a", measures(None, 0), false, "2026-12-21");
    empty.measures.difficult = Ratio::default();
    empty.measures.recalls = Ratio::default();
    assert_eq!(
        empty.to_string(),
        "Contrôle : aucun prévu, 0 sur 100.\n\
         Difficulté du cours : non mesurée, aucune notion.\n\
         Retard : 0 j, 0 sur 100.\n\
         Difficulté historique de la matière : non mesurée, moins de 3 restitutions enregistrées.\n\
         Prévu le 21/12/2026.\n"
    );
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

fn cycle(store: &Store, owner: &ProfileId, target: Target) -> CycleId {
    let start = "2026-12-21".parse().unwrap();
    courses::open_cycle(store, owner, &target, start)
        .unwrap()
        .id
}

/// Valide la révision attendue, `days` jours après le 21 décembre.
fn run(store: &Store, owner: &ProfileId, id: &CycleId, days: i64, percent: i64) {
    let version = courses::cycle(store, owner, id).unwrap().version;
    let score = Score::new(percent).unwrap();
    engine::complete_step(store, owner, id, version, on(days), score).unwrap();
}

fn exam(
    store: &Store,
    owner: &ProfileId,
    subject: &SubjectId,
    chapter: &ChapterId,
    date: &str,
    change: impl FnOnce(&mut ExamDetails),
) {
    let mut details = ExamDetails::new(
        subject.clone(),
        vec![chapter.clone()],
        ExamKind::Test,
        date.parse().unwrap(),
    );
    change(&mut details);
    exams::create(store, owner, details).unwrap();
}

fn found<'a>(items: &'a [Item], id: &CycleId) -> &'a Item {
    items.iter().find(|i| i.card.cycle_id == *id).unwrap()
}

#[test]
fn measures_come_from_the_exams_notions_and_history_of_the_profile() {
    let db = TempDb::new("priority");
    let store = Store::open(db.path()).unwrap();
    let a = profile(&store, "A");
    let maths = subject(&store, &a, "Maths");
    let fractions = chapter(&store, &a, &maths, "Fractions");
    let angles = chapter(&store, &a, &maths, "Angles");
    let date = "2026-12-21".parse().unwrap();
    let course = courses::create_course(&store, &a, &fractions, CourseDetails::new(date))
        .unwrap()
        .id;
    let add = |title: &str, difficult| {
        let details = NotionDetails {
            difficult,
            ..NotionDetails::new(title)
        };
        courses::add_notion(&store, &a, &course, details)
            .unwrap()
            .id
    };
    let sum = add("Somme", true);
    add("Produit", false);
    let by_course = cycle(&store, &a, Target::Course(course.clone()));
    let by_notion = cycle(&store, &a, Target::Notion(sum));
    let by_chapter = cycle(&store, &a, Target::Chapter(fractions.clone()));
    let empty = cycle(&store, &a, Target::Chapter(angles.clone()));

    // Ni un contrôle passé, ni annulé, ni déjà noté ne compte.
    exam(&store, &a, &maths, &fractions, "2026-12-20", |_| {});
    exam(&store, &a, &maths, &fractions, "2026-12-22", |e| {
        e.state = ExamState::Cancelled;
    });
    exam(&store, &a, &maths, &fractions, "2026-12-23", |e| {
        e.scale = Some(Scale::from_hundredths(2000).unwrap());
        e.outcome = Some(Outcome::Score(1500));
    });
    exam(&store, &a, &maths, &fractions, "2026-12-30", |_| {});
    exam(&store, &a, &maths, &fractions, "2027-01-15", |_| {});

    // Un autre profil, avec les mêmes noms, un contrôle et des échecs.
    let b = profile(&store, "B");
    let other = subject(&store, &b, "Maths");
    let theirs = chapter(&store, &b, &other, "Angles");
    let hidden = cycle(&store, &b, Target::Chapter(theirs.clone()));
    exam(&store, &b, &other, &theirs, "2026-12-22", |_| {});
    run(&store, &b, &hidden, 0, 0);
    run(&store, &b, &hidden, 1, 0);

    let items = priority::due(&store, &a, on(0)).unwrap().items;
    assert_eq!(items.len(), 4);
    let course_item = found(&items, &by_course);
    assert_eq!(
        course_item.measures,
        Measures {
            exam_in: Some(9),
            difficult: ratio(1, 2),
            days_late: 0,
            recalls: ratio(0, 0),
        }
    );
    assert_eq!(found(&items, &by_notion).measures.difficult, ratio(1, 1));
    assert_eq!(found(&items, &by_chapter).measures.difficult, ratio(1, 2));
    let alone = found(&items, &empty);
    assert_eq!(
        (alone.measures.exam_in, alone.measures.difficult),
        (None, Ratio::default())
    );
    // Les trois J du chapitre évalué d'abord.
    assert_eq!(items[3].card.cycle_id, empty);
    assert!(items.iter().all(|i| !i.retry));

    // B ne voit que le sien, et un profil inconnu rien.
    let theirs = priority::due(&store, &b, on(2)).unwrap().items;
    assert_eq!(theirs.len(), 1);
    assert_eq!(theirs[0].card.cycle_id, hidden);
    assert_eq!(
        priority::due(&store, &ProfileId::new("inconnu"), on(0)),
        Err(Error::NotFound)
    );
}

#[test]
fn late_and_retried_reviews_are_told_apart_and_nothing_is_modified() {
    let db = TempDb::new("late");
    let store = Store::open(db.path()).unwrap();
    let a = profile(&store, "A");
    let maths = subject(&store, &a, "Maths");
    let open = |title: &str| {
        let chapter = chapter(&store, &a, &maths, title);
        cycle(&store, &a, Target::Chapter(chapter))
    };
    let (late, failed, forgotten) = (open("Retard"), open("Raté"), open("Oublié"));
    for id in [&late, &failed, &forgotten] {
        run(&store, &a, id, 0, 0);
        run(&store, &a, id, 1, 60);
    }
    // J3 prévu le 24 : un raté, un zéro, et un J laissé de côté.
    run(&store, &a, &failed, 3, 40);
    run(&store, &a, &forgotten, 3, 0);

    let before: Vec<_> = [&late, &failed, &forgotten]
        .map(|id| courses::cycle(&store, &a, id).unwrap())
        .into();
    let items = priority::due(&store, &a, on(10)).unwrap().items;
    let ids: Vec<_> = items.iter().map(|i| i.card.cycle_id.clone()).collect();
    assert_eq!(ids[2], late);
    let waiting = found(&items, &late);
    assert_eq!(
        (
            waiting.retry,
            waiting.measures.days_late,
            waiting.step.day()
        ),
        (false, 7, 3)
    );
    assert!(found(&items, &failed).retry && found(&items, &forgotten).retry);
    let after: Vec<_> = [&late, &failed, &forgotten]
        .map(|id| courses::cycle(&store, &a, id).unwrap())
        .into();
    assert_eq!(after, before);

    // Fait en retard et réussi : le score reste, sans peser sur la matière.
    let passed = waiting.measures.recalls;
    run(&store, &a, &late, 10, 90);
    let attempts = engine::attempts(&store, &a, &late).unwrap();
    assert_eq!(attempts.last().unwrap().score.percent(), 90);
    let items = priority::due(&store, &a, on(10)).unwrap().items;
    assert!(items.iter().all(|i| i.card.cycle_id != late));
    assert_eq!(
        items[0].measures.recalls,
        ratio(passed.count + 1, passed.total + 1)
    );

    // Repos : aucun J dû.
    let nobody = profile(&store, "C");
    let rest = priority::due(&store, &nobody, on(0)).unwrap();
    assert_eq!((rest.ranking, rest.items), (Ranking::Fallback, vec![]));
}

#[test]
fn each_subject_has_its_own_history_and_an_exam_of_today_counts() {
    let db = TempDb::new("subjects");
    let store = Store::open(db.path()).unwrap();
    let a = profile(&store, "A");
    let open = |name: &str| {
        let subject = subject(&store, &a, name);
        let chapter = chapter(&store, &a, &subject, "Bases");
        let id = cycle(&store, &a, Target::Chapter(chapter.clone()));
        run(&store, &a, &id, 0, 0);
        (subject, chapter, id)
    };
    let (maths, fractions, strong) = open("Maths");
    let (_, _, weak) = open("Histoire");
    run(&store, &a, &strong, 1, 60);
    run(&store, &a, &weak, 1, 10);
    exam(&store, &a, &maths, &fractions, "2026-12-24", |_| {});

    let ranked = priority::due(&store, &a, on(3)).unwrap();
    assert_eq!(ranked.ranking, Ranking::ACTIVE);
    let strong = found(&ranked.items, &strong).measures;
    assert_eq!((strong.exam_in, strong.recalls), (Some(0), ratio(1, 1)));
    let weak = found(&ranked.items, &weak).measures;
    assert_eq!((weak.exam_in, weak.recalls), (None, ratio(0, 1)));
}
