mod common;

use common::TempDb;
use memora::domain::capacity::NaiveDate;
use memora::{
    domain::{
        course::{
            Chapter, ChapterDetails, ChapterId, Course, CourseDetails, CourseId, NotionDetails,
            NotionId,
        },
        cycle::{CycleId, CycleState, Target},
        preferences::Preferences,
        profile::{Invalid, ProfileDetails, ProfileId},
        program::{CollegeGrade, Program},
        subject::{PALETTE, SubjectDetails, SubjectId},
    },
    storage::Store,
    usecases::{Error, courses::*, profiles, subjects},
};

const MONDAY: &str = "2026-12-21";
const THURSDAY: &str = "2026-12-24";

fn date(day: &str) -> NaiveDate {
    day.parse().unwrap()
}

fn student(store: &Store) -> (ProfileId, SubjectId) {
    let details = ProfileDetails {
        name: "Élève".into(),
        program: Some(Program::College(CollegeGrade::Troisieme)),
        establishment: None,
        time_zone: "Europe/Paris".parse().unwrap(),
        preferences: Preferences::default(),
    };
    let owner = profiles::create(store, details).unwrap().id;
    let subject = subject(store, &owner, "Mathématiques");
    (owner, subject)
}

fn subject(store: &Store, owner: &ProfileId, name: &str) -> SubjectId {
    let details = SubjectDetails::new(name, PALETTE[0]);
    subjects::create(store, owner, details).unwrap().id
}

fn chapter(store: &Store, owner: &ProfileId, subject: &SubjectId, title: &str) -> Chapter {
    create_chapter(store, owner, subject, ChapterDetails::new(title)).unwrap()
}

fn titled(title: &str, day: &str) -> CourseDetails {
    CourseDetails {
        title: Some(title.into()),
        ..CourseDetails::new(date(day))
    }
}

fn lesson(store: &Store, owner: &ProfileId, chapter: &ChapterId, day: &str) -> Course {
    create_course(store, owner, chapter, CourseDetails::new(date(day))).unwrap()
}

fn notion_titles(store: &Store, owner: &ProfileId, course: &CourseId) -> Vec<String> {
    let notions = notions(store, owner, course).unwrap();
    notions.into_iter().map(|n| n.details.title).collect()
}

#[test]
fn two_courses_of_a_chapter_keep_their_own_cycles_after_restart() {
    let db = TempDb::new("course-cycles");
    let store = Store::open(db.path()).unwrap();
    let (owner, maths) = student(&store);
    let chapter = chapter(&store, &owner, &maths, "Fractions");
    let monday = lesson(&store, &owner, &chapter.id, MONDAY);
    let thursday = lesson(&store, &owner, &chapter.id, THURSDAY);
    let targets = [monday.id.clone(), thursday.id.clone()].map(Target::Course);
    let first = open_cycle(&store, &owner, &targets[0], monday.details.date).unwrap();
    let second = open_cycle(&store, &owner, &targets[1], thursday.details.date).unwrap();
    assert_ne!(first.id, second.id);
    drop(store);

    let store = Store::open(db.path()).unwrap();
    for (target, saved) in targets.iter().zip([&first, &second]) {
        assert_eq!(cycles(&store, &owner, target), Ok(vec![saved.clone()]));
        assert_eq!(cycle(&store, &owner, &saved.id), Ok(saved.clone()));
        assert_eq!(&saved.target, target);
        assert_eq!((saved.state, saved.version), (CycleState::Active, 1));
    }
    assert_eq!(first.start, date(MONDAY));
    assert_eq!(second.start, date(THURSDAY));
    assert_eq!(
        courses(&store, &owner, &chapter.id),
        Ok(vec![monday, thursday])
    );
}

#[test]
fn a_target_has_one_active_cycle_and_following_is_explicit() {
    let db = TempDb::new("course-targets");
    let store = Store::open(db.path()).unwrap();
    let (owner, maths) = student(&store);
    let chapter = chapter(&store, &owner, &maths, "Fractions");
    let course = lesson(&store, &owner, &chapter.id, MONDAY);
    let details = NotionDetails::new("Simplifier");
    let notion = add_notion(&store, &owner, &course.id, details.clone()).unwrap();
    let targets = [
        Target::Chapter(chapter.id.clone()),
        Target::Course(course.id.clone()),
        Target::Notion(notion.id.clone()),
    ];

    // Marquer la notion difficile ne crée ni notion ni cycle.
    let difficult = NotionDetails {
        difficult: true,
        ..details
    };
    let marked = update_notion(&store, &owner, &notion.id, notion.version, difficult).unwrap();
    assert!(marked.details.difficult);
    assert_eq!(notions(&store, &owner, &course.id), Ok(vec![marked]));
    for target in &targets {
        assert_eq!(cycles(&store, &owner, target), Ok(vec![]));
    }

    // Le chapitre, le cours et la notion se suivent séparément, une fois chacun.
    for target in &targets {
        let opened = open_cycle(&store, &owner, target, date(MONDAY)).unwrap();
        for day in [MONDAY, THURSDAY] {
            assert_eq!(
                open_cycle(&store, &owner, target, date(day)),
                Err(Error::Invalid(Invalid::ActiveCycle))
            );
        }
        assert_eq!(cycles(&store, &owner, target), Ok(vec![opened]));
    }
}

#[test]
fn homonymous_courses_are_accepted_only_on_different_days() {
    let db = TempDb::new("course-homonyms");
    let store = Store::open(db.path()).unwrap();
    let (owner, maths) = student(&store);
    let fractions = chapter(&store, &owner, &maths, "Fractions");
    let duplicate = Err(Error::Invalid(Invalid::DuplicateCourse));

    let first = create_course(&store, &owner, &fractions.id, titled("Sommes", MONDAY)).unwrap();
    let again = create_course(&store, &owner, &fractions.id, titled("Sommes", THURSDAY)).unwrap();
    assert_ne!(first.id, again.id);
    assert_eq!(
        create_course(&store, &owner, &fractions.id, titled(" SOMMES ", MONDAY)),
        duplicate
    );
    // Sans titre, le cours porte celui du chapitre.
    let untitled = lesson(&store, &owner, &fractions.id, MONDAY);
    assert_eq!(untitled.details.title, None);
    assert_eq!(untitled.details.title_in(&fractions.details), "Fractions");
    for repeated in [
        CourseDetails::new(date(MONDAY)),
        titled("  ", MONDAY),
        titled("fractions", MONDAY),
    ] {
        assert_eq!(
            create_course(&store, &owner, &fractions.id, repeated),
            duplicate
        );
    }
    // Un autre chapitre est indépendant.
    let decimals = chapter(&store, &owner, &maths, "Décimaux");
    assert!(create_course(&store, &owner, &decimals.id, titled("Sommes", MONDAY)).is_ok());

    // Une correction ne peut pas créer le doublon refusé à la saisie.
    assert_eq!(
        update_course(
            &store,
            &owner,
            &again.id,
            again.version,
            first.details.clone()
        ),
        duplicate
    );
    assert_eq!(course(&store, &owner, &again.id), Ok(again));
    assert_eq!(courses(&store, &owner, &fractions.id).unwrap().len(), 3);
}

#[test]
fn renaming_a_chapter_keeps_courses_distinct_and_cycles_attached() {
    let db = TempDb::new("course-rename");
    let store = Store::open(db.path()).unwrap();
    let (owner, maths) = student(&store);
    let before = chapter(&store, &owner, &maths, "Fractions");
    chapter(&store, &owner, &maths, "Puissances");
    let untitled = lesson(&store, &owner, &before.id, MONDAY);
    create_course(&store, &owner, &before.id, titled("Calcul", MONDAY)).unwrap();
    let target = Target::Course(untitled.id.clone());
    let followed = open_cycle(&store, &owner, &target, untitled.details.date).unwrap();
    let rename = |version, title| {
        update_chapter(
            &store,
            &owner,
            &before.id,
            version,
            ChapterDetails::new(title),
        )
    };

    assert_eq!(
        rename(before.version, "calcul"),
        Err(Error::Invalid(Invalid::DuplicateCourse))
    );
    assert_eq!(
        rename(before.version, "PUISSANCES"),
        Err(Error::Invalid(Invalid::DuplicateChapter))
    );
    let renamed = rename(before.version, "Nombres rationnels").unwrap();
    assert_eq!(
        (&renamed.id, renamed.version),
        (&before.id, before.version + 1)
    );
    assert_eq!(cycles(&store, &owner, &target), Ok(vec![followed.clone()]));

    // Corriger la date du cours, avant toute séance, déplace le J0 (#131).
    let moved = CourseDetails::new(date(THURSDAY));
    update_course(&store, &owner, &untitled.id, untitled.version, moved).unwrap();
    let shifted = cycle(&store, &owner, &followed.id).unwrap();
    assert_eq!(
        (&shifted.id, shifted.start, shifted.due),
        (&followed.id, date(THURSDAY), Some(date(THURSDAY)))
    );
}

#[test]
fn chapters_and_notions_are_cleaned_and_not_repeated() {
    let db = TempDb::new("course-titles");
    let store = Store::open(db.path()).unwrap();
    let (owner, maths) = student(&store);
    let details = ChapterDetails {
        title: "  Théorème   de Thalès ".into(),
        description: Some("   ".into()),
    };
    let thales = create_chapter(&store, &owner, &maths, details).unwrap();
    assert_eq!(thales.details, ChapterDetails::new("Théorème de Thalès"));
    for (title, cause) in [
        (" \u{200B} ", Invalid::EmptyChapterTitle),
        ("THÉORÈME DE THALÈS", Invalid::DuplicateChapter),
        // Accents décomposés, comme après certains copier-coller.
        (
            "The\u{301}ore\u{300}me de Thale\u{300}s",
            Invalid::DuplicateChapter,
        ),
    ] {
        assert_eq!(
            create_chapter(&store, &owner, &maths, ChapterDetails::new(title)),
            Err(Error::Invalid(cause))
        );
    }
    // L'apostrophe typographique de la saisie automatique vaut l'apostrophe droite.
    let water = chapter(&store, &owner, &maths, "L'eau");
    assert_eq!(
        create_chapter(&store, &owner, &maths, ChapterDetails::new("L\u{2019}eau")),
        Err(Error::Invalid(Invalid::DuplicateChapter))
    );
    // Le même titre est libre dans une autre matière.
    let physics = subject(&store, &owner, "Physique");
    chapter(&store, &owner, &physics, "Théorème de Thalès");
    assert_eq!(
        chapters(&store, &owner, &maths),
        Ok(vec![thales.clone(), water])
    );

    let details = CourseDetails {
        description: Some("  Configuration en papillon  ".into()),
        ..CourseDetails::new(date(MONDAY))
    };
    let course = create_course(&store, &owner, &thales.id, details).unwrap();
    assert_eq!(
        course.details.description.as_deref(),
        Some("Configuration en papillon")
    );
    let first = add_notion(&store, &owner, &course.id, NotionDetails::new("Énoncé")).unwrap();
    let second = add_notion(&store, &owner, &course.id, NotionDetails::new("Réciproque")).unwrap();
    for (title, cause) in [
        ("  ", Invalid::EmptyNotionTitle),
        ("énoncé", Invalid::DuplicateNotion),
    ] {
        assert_eq!(
            add_notion(&store, &owner, &course.id, NotionDetails::new(title)),
            Err(Error::Invalid(cause))
        );
    }
    assert_eq!(
        update_notion(
            &store,
            &owner,
            &second.id,
            second.version,
            first.details.clone()
        ),
        Err(Error::Invalid(Invalid::DuplicateNotion))
    );
    assert_eq!(
        notion_titles(&store, &owner, &course.id),
        ["Énoncé", "Réciproque"]
    );
}

#[test]
fn courses_come_by_date_and_notions_in_the_chosen_order() {
    let db = TempDb::new("course-order");
    let store = Store::open(db.path()).unwrap();
    let (owner, maths) = student(&store);
    let chapter = chapter(&store, &owner, &maths, "Fractions");
    let late = lesson(&store, &owner, &chapter.id, THURSDAY);
    let early = lesson(&store, &owner, &chapter.id, MONDAY);
    // À date égale, l'ordre de saisie et non celui des titres.
    let second = create_course(&store, &owner, &chapter.id, titled("Avant", MONDAY)).unwrap();
    assert_eq!(
        courses(&store, &owner, &chapter.id),
        Ok(vec![early.clone(), second, late.clone()])
    );

    let [a, b, c] = ["A", "B", "C"]
        .map(|t| add_notion(&store, &owner, &early.id, NotionDetails::new(t)).unwrap());
    let other = add_notion(&store, &owner, &late.id, NotionDetails::new("D")).unwrap();
    let order = [c.id.clone(), a.id.clone(), b.id.clone()];
    let reordered = reorder_notions(&store, &owner, &early.id, early.version, &order).unwrap();
    assert_eq!(reordered.version, early.version + 1);
    assert_eq!(notion_titles(&store, &owner, &early.id), ["C", "A", "B"]);
    // Le même ordre ne crée pas de version.
    assert_eq!(
        reorder_notions(&store, &owner, &early.id, reordered.version, &order),
        Ok(reordered.clone())
    );
    assert_eq!(
        reorder_notions(&store, &owner, &early.id, early.version, &order),
        Err(Error::Conflict)
    );
    let unknown = NotionId::new("inconnue");
    for refused in [
        vec![],
        order[..2].to_vec(),
        vec![c.id.clone(), c.id.clone(), a.id.clone()],
        vec![c.id.clone(), a.id.clone(), b.id.clone(), c.id.clone()],
        vec![c.id.clone(), a.id.clone(), other.id.clone()],
        vec![c.id.clone(), a.id.clone(), unknown],
    ] {
        assert_eq!(
            reorder_notions(&store, &owner, &early.id, reordered.version, &refused),
            Err(Error::Invalid(Invalid::NotionOrder))
        );
    }
    add_notion(&store, &owner, &early.id, NotionDetails::new("E")).unwrap();
    assert_eq!(
        notion_titles(&store, &owner, &early.id),
        ["C", "A", "B", "E"]
    );
}

#[test]
fn another_profile_can_neither_read_nor_link() {
    let db = TempDb::new("course-owner");
    let store = Store::open(db.path()).unwrap();
    let (a, maths_a) = student(&store);
    let (b, maths_b) = student(&store);
    let chapter_a = chapter(&store, &a, &maths_a, "Fractions");
    let course_a = lesson(&store, &a, &chapter_a.id, MONDAY);
    let notion_a = add_notion(&store, &a, &course_a.id, NotionDetails::new("Somme")).unwrap();
    let targets = [
        Target::Chapter(chapter_a.id.clone()),
        Target::Course(course_a.id.clone()),
        Target::Notion(notion_a.id.clone()),
    ];
    let cycle_a = open_cycle(&store, &a, &targets[1], date(MONDAY)).unwrap();
    // Le même titre est libre dans un autre profil.
    chapter(&store, &b, &maths_b, "Fractions");

    macro_rules! hidden {
        ($($attempt:expr),+ $(,)?) => {$(
            assert!(matches!($attempt, Err(Error::NotFound)), stringify!($attempt));
        )+};
    }
    let renamed = ChapterDetails::new("Volé");
    let dated = CourseDetails::new(date(THURSDAY));
    let noted = NotionDetails::new("Volée");
    hidden!(
        create_chapter(&store, &b, &maths_a, renamed.clone()),
        chapters(&store, &b, &maths_a),
        memora::usecases::courses::chapter(&store, &b, &chapter_a.id),
        update_chapter(&store, &b, &chapter_a.id, 1, renamed),
        create_course(&store, &b, &chapter_a.id, dated.clone()),
        courses(&store, &b, &chapter_a.id),
        course(&store, &b, &course_a.id),
        update_course(&store, &b, &course_a.id, 1, dated),
        add_notion(&store, &b, &course_a.id, noted.clone()),
        notions(&store, &b, &course_a.id),
        update_notion(&store, &b, &notion_a.id, 1, noted),
        reorder_notions(
            &store,
            &b,
            &course_a.id,
            1,
            std::slice::from_ref(&notion_a.id)
        ),
        cycle(&store, &b, &cycle_a.id),
    );
    for target in &targets {
        hidden!(
            open_cycle(&store, &b, target, date(MONDAY)),
            cycles(&store, &b, target),
        );
    }

    assert_eq!(courses(&store, &a, &chapter_a.id), Ok(vec![course_a]));
    assert_eq!(notions(&store, &a, &notion_a.course_id), Ok(vec![notion_a]));
    assert_eq!(cycles(&store, &a, &targets[1]), Ok(vec![cycle_a]));
    assert_eq!(chapters(&store, &a, &maths_a), Ok(vec![chapter_a]));
}

#[test]
fn stale_or_unknown_writes_are_refused() {
    let db = TempDb::new("course-conflict");
    let store = Store::open(db.path()).unwrap();
    let elsewhere = Store::open(db.path()).unwrap();
    let (owner, maths) = student(&store);
    let chapter_read = chapter(&store, &owner, &maths, "Fractions");
    let course_read = lesson(&store, &owner, &chapter_read.id, MONDAY);
    let notion_read =
        add_notion(&store, &owner, &course_read.id, NotionDetails::new("Somme")).unwrap();

    let rename = |store: &Store, title| {
        let details = ChapterDetails::new(title);
        update_chapter(
            store,
            &owner,
            &chapter_read.id,
            chapter_read.version,
            details,
        )
    };
    let redate = |store: &Store, day| {
        let details = CourseDetails::new(date(day));
        update_course(store, &owner, &course_read.id, course_read.version, details)
    };
    let retitle = |store: &Store, title| {
        let details = NotionDetails::new(title);
        update_notion(store, &owner, &notion_read.id, notion_read.version, details)
    };
    // Renvoyer la même saisie ne crée pas de version.
    assert_eq!(rename(&store, "Fractions"), Ok(chapter_read.clone()));
    assert_eq!(redate(&store, MONDAY), Ok(course_read.clone()));
    assert_eq!(retitle(&store, "Somme"), Ok(notion_read.clone()));

    rename(&elsewhere, "Rationnels").unwrap();
    redate(&elsewhere, THURSDAY).unwrap();
    retitle(&elsewhere, "Produit").unwrap();
    assert_eq!(rename(&store, "Puissances"), Err(Error::Conflict));
    assert_eq!(redate(&store, MONDAY), Err(Error::Conflict));
    assert_eq!(retitle(&store, "Quotient"), Err(Error::Conflict));

    let missing = [
        Target::Chapter(ChapterId::new("inconnu")),
        Target::Course(CourseId::new("inconnu")),
        Target::Notion(NotionId::new("inconnue")),
    ];
    for target in &missing {
        assert_eq!(
            open_cycle(&store, &owner, target, date(MONDAY)),
            Err(Error::NotFound)
        );
        assert_eq!(cycles(&store, &owner, target), Err(Error::NotFound));
    }
    assert_eq!(
        cycle(&store, &owner, &CycleId::new("inconnu")),
        Err(Error::NotFound)
    );
}

#[test]
fn chapters_and_cycles_follow_a_renamed_and_recolored_subject() {
    let db = TempDb::new("course-subject");
    let store = Store::open(db.path()).unwrap();
    let (owner, maths) = student(&store);
    let chapter = chapter(&store, &owner, &maths, "Fractions");
    let target = Target::Chapter(chapter.id.clone());
    let followed = open_cycle(&store, &owner, &target, date(MONDAY)).unwrap();
    let saved = subjects::get(&store, &owner, &maths).unwrap();
    let details = SubjectDetails::new("Algèbre", PALETTE[1]);
    let renamed = subjects::update(&store, &owner, &maths, saved.version, details).unwrap();

    assert_eq!(renamed.id, chapter.subject_id);
    assert_eq!(chapters(&store, &owner, &maths), Ok(vec![chapter]));
    assert_eq!(cycles(&store, &owner, &target), Ok(vec![followed]));
}

#[test]
fn dates_outside_four_digit_years_are_refused_as_input() {
    let db = TempDb::new("course-years");
    let store = Store::open(db.path()).unwrap();
    let (owner, maths) = student(&store);
    let chapter = chapter(&store, &owner, &maths, "Fractions");
    let target = Target::Chapter(chapter.id.clone());
    let on = |year| NaiveDate::from_ymd_opt(year, 1, 5).unwrap();
    let course = create_course(&store, &owner, &chapter.id, CourseDetails::new(on(1))).unwrap();
    let invalid = Error::Invalid(Invalid::Date);
    for year in [-5000, -1, 0, 10_000] {
        let details = CourseDetails::new(on(year));
        assert_eq!(
            create_course(&store, &owner, &chapter.id, details.clone()).as_ref(),
            Err(&invalid)
        );
        assert_eq!(
            update_course(&store, &owner, &course.id, course.version, details).as_ref(),
            Err(&invalid)
        );
        assert_eq!(
            open_cycle(&store, &owner, &target, on(year)).as_ref(),
            Err(&invalid)
        );
    }
    assert_eq!(courses(&store, &owner, &chapter.id), Ok(vec![course]));
    assert!(open_cycle(&store, &owner, &target, on(9999)).is_ok());
}
