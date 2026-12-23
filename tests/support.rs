//! Flashcards et fiches mémo (MJ-SUPPORT-001). Données fictives seulement.
mod common;

use common::TempDb;
use memora::{
    domain::{
        course::{ChapterDetails, ChapterId, CourseDetails, CourseId, NotionDetails, NotionId},
        cycle::{CycleId, Target},
        engine::Score,
        preferences::Preferences,
        profile::{Invalid, ProfileDetails, ProfileId},
        program::{CollegeGrade, Program},
        subject::{PALETTE, SubjectDetails, SubjectId},
        support::{Answer, Content, Deck, Draft, Face, Filter, Kind, Support, SupportId},
    },
    storage::Store,
    usecases::{Error, courses, profiles, review, subjects, supports},
};
use rusqlite::{Connection, types::Value};
use std::slice::from_ref;

/// Midi UTC, le 21 décembre 2026.
const J0: i64 = 1_797_854_400;
const DAY: &str = "2026-12-21";

struct Pupil {
    owner: ProfileId,
    maths: SubjectId,
    chapter: ChapterId,
    course: CourseId,
    other_course: CourseId,
    notion: NotionId,
}

fn course(store: &Store, owner: &ProfileId, chapter: &ChapterId, title: &str) -> CourseId {
    let details = CourseDetails {
        title: Some(title.into()),
        ..CourseDetails::new(DAY.parse().unwrap())
    };
    courses::create_course(store, owner, chapter, details)
        .unwrap()
        .id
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
    let first = course(store, &owner, &chapter, "Sommes");
    let other_course = course(store, &owner, &chapter, "Produits");
    let notion = courses::add_notion(store, &owner, &first, NotionDetails::new("Dénominateur"))
        .unwrap()
        .id;
    Pupil {
        owner,
        maths,
        chapter,
        course: first,
        other_course,
        notion,
    }
}

fn card(front: &str, back: &str) -> Content {
    Content::Card {
        front: front.into(),
        back: back.into(),
    }
}

fn verso(back: &str) -> Answer {
    Answer::Back(back.into())
}

fn sheet(title: &str, body: &str) -> Content {
    Content::Sheet {
        title: title.into(),
        body: body.into(),
    }
}

impl Pupil {
    fn draft(&self, content: Content, links: &[Target]) -> Draft {
        Draft {
            subject_id: self.maths.clone(),
            deck_id: None,
            content,
            links: links.to_vec(),
        }
    }

    fn add(&self, store: &Store, content: Content, links: &[Target]) -> Support {
        supports::create(store, &self.owner, self.draft(content, links)).unwrap()
    }

    fn deck(&self, store: &Store, name: &str) -> Deck {
        supports::create_deck(store, &self.owner, &self.maths, name).unwrap()
    }

    fn ids(&self, store: &Store, kind: Kind, filter: Filter) -> Vec<SupportId> {
        supports::library(store, &self.owner, kind, &filter)
            .unwrap()
            .into_iter()
            .map(|s| s.id)
            .collect()
    }

    fn within(&self, store: &Store, kind: Kind, target: Target) -> Vec<SupportId> {
        let filter = Filter {
            within: Some(target),
            ..Filter::default()
        };
        self.ids(store, kind, filter)
    }

    fn cycle(&self, store: &Store, target: Target) -> CycleId {
        courses::open_cycle(store, &self.owner, &target, DAY.parse().unwrap())
            .unwrap()
            .id
    }
}

/// Contenu des tables de la progression, pour constater qu'elles ne bougent pas.
fn progress(db: &TempDb) -> Vec<Vec<Value>> {
    let db = Connection::open(db.path()).unwrap();
    let mut all = Vec::new();
    for table in [
        "chapters",
        "courses",
        "notions",
        "cycles",
        "reviews",
        "review_items",
        "cycle_results",
    ] {
        let mut statement = db
            .prepare(&format!("SELECT * FROM {table} ORDER BY rowid"))
            .unwrap();
        let columns = statement.column_count();
        let rows = statement
            .query_map([], |row| (0..columns).map(|i| row.get(i)).collect())
            .unwrap();
        all.extend(rows.map(|row| row.unwrap()));
    }
    all
}

#[test]
fn cards_and_sheets_are_written_and_edited_by_hand() {
    let db = TempDb::new("support-edit");
    let store = Store::open(db.path()).unwrap();
    let a = pupil(&store);
    let written = a.add(&store, card("  1/2 + 1/3 ? ", "5/6\nsur 6"), &[]);
    let front = Face::Card {
        front: "1/2 + 1/3 ?".into(),
    };
    assert_eq!((written.version, &written.face), (1, &front));
    assert_eq!(
        supports::reveal(&store, &a.owner, &written.id).unwrap(),
        verso("5/6\nsur 6")
    );
    let memo = a.add(&store, sheet(" Règle  d'or ", "Même\ndénominateur"), &[]);
    let face = Face::Sheet {
        title: "Règle d'or".into(),
        body: "Même\ndénominateur".into(),
    };
    assert_eq!(memo.face, face);

    for (content, cause) in [
        (card(" ", "x"), Invalid::EmptyCardFront),
        (card("x", "\n"), Invalid::EmptyCardBack),
        // Un caractère de largeur nulle ne montre rien.
        (card("\u{200B}", "x"), Invalid::EmptyCardFront),
        (sheet("", "x"), Invalid::EmptySheetTitle),
        (sheet("x", " "), Invalid::EmptySheetBody),
    ] {
        let refused = supports::create(&store, &a.owner, a.draft(content.clone(), &[]));
        assert_eq!(refused, Err(Error::Invalid(cause)));
        let refused = supports::edit(&store, &a.owner, &written.id, 1, content);
        assert_eq!(refused, Err(Error::Invalid(cause)));
    }
    assert_eq!(
        a.ids(&store, Kind::Card, Filter::default()),
        from_ref(&written.id)
    );
    assert_eq!(
        a.ids(&store, Kind::Sheet, Filter::default()),
        from_ref(&memo.id)
    );

    let refused = supports::edit(&store, &a.owner, &written.id, 1, sheet("x", "y"));
    assert_eq!(refused, Err(Error::Invalid(Invalid::SupportKind)));
    let refused = supports::reveal(&store, &a.owner, &memo.id);
    assert_eq!(refused, Err(Error::NotFound));
}

#[test]
fn every_change_of_text_is_a_new_version() {
    let db = TempDb::new("support-version");
    let store = Store::open(db.path()).unwrap();
    let a = pupil(&store);
    let first = a.add(&store, card("Recto", "Ancien"), &[]);
    let edit = |version, content| supports::edit(&store, &a.owner, &first.id, version, content);
    let second = edit(1, card("Recto", "Nouveau")).unwrap();
    assert_eq!(second.version, 2);
    // Renvoyer la même rédaction n'en crée pas.
    assert_eq!(edit(2, card(" Recto ", "Nouveau")), Ok(second));
    assert_eq!(edit(1, card("Recto", "Périmé")), Err(Error::Conflict));
    // Lier ou ranger n'est pas une rédaction.
    let target = Target::Course(a.course.clone());
    supports::attach(&store, &a.owner, &first.id, &target).unwrap();
    let deck = a.deck(&store, "Calcul");
    let placed = supports::place(&store, &a.owner, &first.id, Some(&deck.id)).unwrap();
    assert_eq!(placed.version, 2);

    let history = supports::history(&store, &a.owner, &first.id).unwrap();
    let front = Face::Card {
        front: "Recto".into(),
    };
    let listed: Vec<_> = history
        .iter()
        .map(|r| (r.version, r.face.clone()))
        .collect();
    assert_eq!(listed, [(1, front.clone()), (2, front)]);
    let back = |v| supports::reveal_revision(&store, &a.owner, &first.id, v);
    assert_eq!(back(1).unwrap(), verso("Ancien"));
    assert_eq!(back(2).unwrap(), verso("Nouveau"));
    assert_eq!(back(3), Err(Error::NotFound));

    let memo = a.add(&store, sheet("Titre", "Un"), &[]);
    supports::edit(&store, &a.owner, &memo.id, 1, sheet("Titre", "Deux")).unwrap();
    let history = supports::history(&store, &a.owner, &memo.id).unwrap();
    let body = |body: &str| Face::Sheet {
        title: "Titre".into(),
        body: body.into(),
    };
    let listed: Vec<_> = history.into_iter().map(|r| r.face).collect();
    assert_eq!(listed, [body("Un"), body("Deux")]);
}

#[test]
fn the_back_is_only_given_on_reveal() {
    let db = TempDb::new("support-back");
    let store = Store::open(db.path()).unwrap();
    let a = pupil(&store);
    const SECRET: &str = "VERSOCACHE";
    let target = Target::Course(a.course.clone());
    let written = a.add(&store, card("Recto", SECRET), from_ref(&target));
    let cycle = a.cycle(&store, target);
    let session = review::open(&store, &a.owner, &cycle, J0).unwrap();
    let score = Score::new(50).unwrap();
    review::confirm_score(&store, &a.owner, &session.review.id, score).unwrap();

    let shown = format!(
        "{:?}{:?}{:?}{:?}{:?}",
        written,
        supports::support(&store, &a.owner, &written.id).unwrap(),
        supports::library(&store, &a.owner, Kind::Card, &Filter::default()).unwrap(),
        supports::for_review(&store, &a.owner, &session.review.id, J0).unwrap(),
        supports::history(&store, &a.owner, &written.id).unwrap(),
    );
    assert!(!shown.contains(SECRET), "{shown}");
    assert!(!format!("{:?}", a.draft(card("Recto", SECRET), &[])).contains(SECRET));
    assert_eq!(
        supports::reveal(&store, &a.owner, &written.id).unwrap(),
        verso(SECRET)
    );
}

#[test]
fn both_libraries_filter_by_subject_chapter_and_notion() {
    let db = TempDb::new("support-filter");
    let store = Store::open(db.path()).unwrap();
    let a = pupil(&store);
    let chapter = Target::Chapter(a.chapter.clone());
    let course = Target::Course(a.course.clone());
    let notion = Target::Notion(a.notion.clone());
    let history = SubjectDetails::new("Histoire", PALETTE[1]);
    let history = subjects::create(&store, &a.owner, history).unwrap().id;

    for content in [card("R", "V"), sheet("T", "C")] {
        let kind = content.kind();
        let on_chapter = a.add(&store, content.clone(), from_ref(&chapter)).id;
        let on_course = a.add(&store, content.clone(), from_ref(&course)).id;
        let on_notion = a.add(&store, content.clone(), from_ref(&notion)).id;
        let free = a.add(&store, content.clone(), &[]).id;
        let elsewhere = Draft {
            subject_id: history.clone(),
            ..a.draft(content, &[])
        };
        let elsewhere = supports::create(&store, &a.owner, elsewhere).unwrap().id;

        let in_subject = |subject: &SubjectId| {
            let filter = Filter {
                subject: Some(subject.clone()),
                ..Filter::default()
            };
            a.ids(&store, kind, filter)
        };
        assert_eq!(
            in_subject(&a.maths),
            [
                on_chapter.clone(),
                on_course.clone(),
                on_notion.clone(),
                free
            ]
        );
        assert_eq!(in_subject(&history), [elsewhere]);
        assert_eq!(
            a.within(&store, kind, chapter.clone()),
            [on_chapter, on_course.clone(), on_notion.clone()]
        );
        // Accès depuis le cours.
        assert_eq!(
            a.within(&store, kind, course.clone()),
            [on_course, on_notion.clone()]
        );
        assert_eq!(a.within(&store, kind, notion.clone()), [on_notion]);
        let other = Target::Course(a.other_course.clone());
        assert_eq!(a.within(&store, kind, other), []);
    }
}

#[test]
fn links_and_decks_stay_in_the_subject_of_the_support() {
    let db = TempDb::new("support-subject");
    let store = Store::open(db.path()).unwrap();
    let a = pupil(&store);
    let history = SubjectDetails::new("Histoire", PALETTE[1]);
    let history = subjects::create(&store, &a.owner, history).unwrap().id;
    let foreign_deck = supports::create_deck(&store, &a.owner, &history, "Dates")
        .unwrap()
        .id;
    let foreign_chapter =
        courses::create_chapter(&store, &a.owner, &history, ChapterDetails::new("Rome"))
            .unwrap()
            .id;
    let foreign = Target::Chapter(foreign_chapter);
    let written = a.add(&store, card("R", "V"), &[]);
    let wrong = Err(Error::Invalid(Invalid::SupportSubject));

    let attached = supports::attach(&store, &a.owner, &written.id, &foreign);
    assert_eq!(attached, wrong);
    let placed = supports::place(&store, &a.owner, &written.id, Some(&foreign_deck));
    assert_eq!(placed, wrong);
    // Un refus n'écrit rien, même après une liaison correcte.
    let links = [Target::Course(a.course.clone()), foreign];
    let created = supports::create(&store, &a.owner, a.draft(card("R", "V"), &links));
    assert_eq!(created, wrong);
    let draft = Draft {
        deck_id: Some(foreign_deck),
        ..a.draft(card("R", "V"), &[])
    };
    assert_eq!(supports::create(&store, &a.owner, draft), wrong);
    assert_eq!(a.ids(&store, Kind::Card, Filter::default()), [written.id]);
}

#[test]
fn decks_group_cards_without_owning_them() {
    let db = TempDb::new("support-deck");
    let store = Store::open(db.path()).unwrap();
    let a = pupil(&store);
    let deck = a.deck(&store, "  Calcul  mental ");
    assert_eq!(deck.name, "Calcul mental");
    let draft = Draft {
        deck_id: Some(deck.id.clone()),
        ..a.draft(card("R", "V"), &[])
    };
    let inside = supports::create(&store, &a.owner, draft).unwrap();
    let outside = a.add(&store, card("R2", "V2"), &[]);
    let in_deck = Filter {
        deck: Some(deck.id.clone()),
        ..Filter::default()
    };
    assert_eq!(a.ids(&store, Kind::Card, in_deck), from_ref(&inside.id));

    let memo = a.add(&store, sheet("T", "C"), &[]);
    let refused = supports::place(&store, &a.owner, &memo.id, Some(&deck.id));
    assert_eq!(refused, Err(Error::Invalid(Invalid::NotACard)));
    let draft = Draft {
        deck_id: Some(deck.id.clone()),
        ..a.draft(sheet("T", "C"), &[])
    };
    let refused = supports::create(&store, &a.owner, draft);
    assert_eq!(refused, Err(Error::Invalid(Invalid::NotACard)));

    let create = |name| supports::create_deck(&store, &a.owner, &a.maths, name);
    assert_eq!(create(" "), Err(Error::Invalid(Invalid::EmptyDeckName)));
    let duplicate = Err(Error::Invalid(Invalid::DuplicateDeck));
    assert_eq!(create("CALCUL MENTAL"), duplicate);
    let other = a.deck(&store, "Géométrie");
    let rename = |version, name| supports::rename_deck(&store, &a.owner, &other.id, version, name);
    assert_eq!(rename(1, "calcul mental"), duplicate);
    assert_eq!(rename(1, "Angles").unwrap().version, 2);
    assert_eq!(rename(1, "Aires"), Err(Error::Conflict));

    let delete = |version| supports::delete_deck(&store, &a.owner, &deck.id, version);
    assert_eq!(delete(deck.version + 1), Err(Error::Conflict));
    delete(deck.version).unwrap();
    let kept = supports::support(&store, &a.owner, &inside.id).unwrap();
    assert_eq!(
        kept,
        Support {
            deck_id: None,
            ..inside.clone()
        }
    );
    assert_eq!(
        a.ids(&store, Kind::Card, Filter::default()),
        [inside.id, outside.id]
    );
    let names: Vec<_> = supports::decks(&store, &a.owner, Some(&a.maths))
        .unwrap()
        .into_iter()
        .map(|d| d.name)
        .collect();
    assert_eq!(names, ["Angles"]);
}

#[test]
fn a_shared_support_survives_its_detachment_from_a_course() {
    let db = TempDb::new("support-share");
    let store = Store::open(db.path()).unwrap();
    let a = pupil(&store);
    let first = Target::Course(a.course.clone());
    let second = Target::Course(a.other_course.clone());
    let shared = a.add(&store, sheet("T", "C"), &[first.clone(), first.clone()]);
    assert_eq!(shared.links, from_ref(&first));
    let other = a.add(&store, sheet("T2", "C2"), from_ref(&first));
    let both = supports::attach(&store, &a.owner, &shared.id, &second).unwrap();
    assert_eq!(both.links, [first.clone(), second.clone()]);
    assert_eq!(
        supports::attach(&store, &a.owner, &shared.id, &second),
        Ok(both)
    );

    let left = supports::detach(&store, &a.owner, &shared.id, &first).unwrap();
    assert_eq!(left.links, from_ref(&second));
    assert_eq!(
        a.within(&store, Kind::Sheet, first.clone()),
        from_ref(&other.id)
    );
    assert_eq!(
        a.within(&store, Kind::Sheet, second.clone()),
        from_ref(&shared.id)
    );
    // Sans aucune liaison, il reste dans la bibliothèque.
    let alone = supports::detach(&store, &a.owner, &shared.id, &second).unwrap();
    assert_eq!((alone.links.len(), &alone.face), (0, &shared.face));
    assert_eq!(
        a.ids(&store, Kind::Sheet, Filter::default()),
        [shared.id.clone(), other.id]
    );
    assert_eq!(
        supports::detach(&store, &a.owner, &shared.id, &first),
        Ok(alone)
    );
}

#[test]
fn a_review_shows_its_supports_after_the_score_and_keeps_its_checklist() {
    let db = TempDb::new("support-review");
    let store = Store::open(db.path()).unwrap();
    let a = pupil(&store);
    let chapter = Target::Chapter(a.chapter.clone());
    let course = Target::Course(a.course.clone());
    let notion = Target::Notion(a.notion.clone());
    let on_chapter = a.add(&store, sheet("Chapitre", "C"), &[chapter]).id;
    let on_course = a.add(&store, card("Cours", "V"), from_ref(&course)).id;
    let on_notion = a.add(&store, card("Notion", "V"), &[notion]).id;
    let sibling = Target::Course(a.other_course.clone());
    a.add(&store, card("Voisin", "V"), &[sibling]);
    a.add(&store, card("Libre", "V"), &[]);

    let cycle = a.cycle(&store, course);
    let session = review::open(&store, &a.owner, &cycle, J0).unwrap();
    let id = session.review.id.clone();
    let before_score = supports::for_review(&store, &a.owner, &id, J0);
    assert_eq!(
        before_score,
        Err(Error::Invalid(Invalid::MissingRecallScore))
    );
    review::confirm_score(&store, &a.owner, &id, Score::new(40).unwrap()).unwrap();
    let checked = review::check(&store, &a.owner, &id, &a.notion, true).unwrap();

    let untouched = progress(&db);
    let offered: Vec<_> = supports::for_review(&store, &a.owner, &id, J0)
        .unwrap()
        .into_iter()
        .map(|s| s.id)
        .collect();
    assert_eq!(offered, [on_course.clone(), on_notion, on_chapter]);
    supports::support(&store, &a.owner, &on_course).unwrap();
    supports::reveal(&store, &a.owner, &on_course).unwrap();
    assert_eq!(progress(&db), untouched);

    // Au retour, la même séance, avec son score et ses cases.
    let back = review::open(&store, &a.owner, &cycle, J0).unwrap();
    assert_eq!(back.review, checked);
}

#[test]
fn a_chapter_or_notion_review_reaches_what_it_covers() {
    let db = TempDb::new("support-targets");
    let store = Store::open(db.path()).unwrap();
    let a = pupil(&store);
    let chapter = Target::Chapter(a.chapter.clone());
    let course = Target::Course(a.course.clone());
    let sibling = Target::Course(a.other_course.clone());
    let notion = Target::Notion(a.notion.clone());
    let ids = [&chapter, &course, &sibling, &notion]
        .map(|target| a.add(&store, card("R", "V"), from_ref(target)).id);
    let [on_chapter, on_course, on_sibling, on_notion] = ids;
    let offered = |target: &Target| {
        let cycle = a.cycle(&store, target.clone());
        let id = review::open(&store, &a.owner, &cycle, J0)
            .unwrap()
            .review
            .id;
        review::confirm_score(&store, &a.owner, &id, Score::new(90).unwrap()).unwrap();
        supports::for_review(&store, &a.owner, &id, J0)
            .unwrap()
            .into_iter()
            .map(|s| s.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        offered(&chapter),
        [
            on_chapter.clone(),
            on_course.clone(),
            on_sibling,
            on_notion.clone()
        ]
    );
    assert_eq!(offered(&notion), [on_chapter, on_course, on_notion]);
}

#[test]
fn managing_supports_never_changes_the_progress() {
    let db = TempDb::new("support-progress");
    let store = Store::open(db.path()).unwrap();
    let a = pupil(&store);
    let course = Target::Course(a.course.clone());
    a.cycle(&store, course.clone());
    let untouched = progress(&db);

    let deck = a.deck(&store, "Calcul");
    let written = a.add(&store, card("R", "V"), from_ref(&course));
    supports::edit(&store, &a.owner, &written.id, 1, card("R", "W")).unwrap();
    supports::place(&store, &a.owner, &written.id, Some(&deck.id)).unwrap();
    supports::detach(&store, &a.owner, &written.id, &course).unwrap();
    supports::attach(&store, &a.owner, &written.id, &course).unwrap();
    a.within(&store, Kind::Card, course);
    let refused = supports::delete(&store, &a.owner, &written.id, 1);
    assert_eq!(refused, Err(Error::Conflict));
    supports::delete(&store, &a.owner, &written.id, 2).unwrap();
    assert_eq!(progress(&db), untouched);

    assert_eq!(
        supports::support(&store, &a.owner, &written.id),
        Err(Error::NotFound)
    );
    let raw = Connection::open(db.path()).unwrap();
    for table in ["supports", "support_versions", "support_links"] {
        let rows: i64 = raw
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 0, "{table}");
    }
}

#[test]
fn another_profile_reaches_nothing() {
    let db = TempDb::new("support-isolation");
    let store = Store::open(db.path()).unwrap();
    let a = pupil(&store);
    let b = pupil(&store);
    let course = Target::Course(a.course.clone());
    let deck = a.deck(&store, "Calcul");
    let written = a.add(&store, card("R", "V"), from_ref(&course));
    let cycle = a.cycle(&store, course.clone());
    let session = review::open(&store, &a.owner, &cycle, J0)
        .unwrap()
        .review
        .id;
    review::confirm_score(&store, &a.owner, &session, Score::new(70).unwrap()).unwrap();
    let own = b.add(&store, card("B", "B"), &[]);

    let (owner, id) = (&b.owner, &written.id);
    let missing = Some(Error::NotFound);
    assert_eq!(supports::support(&store, owner, id).err(), missing);
    assert_eq!(supports::reveal(&store, owner, id).err(), missing);
    assert_eq!(
        supports::reveal_revision(&store, owner, id, 1).err(),
        missing
    );
    assert_eq!(supports::history(&store, owner, id).err(), missing);
    assert_eq!(
        supports::edit(&store, owner, id, 1, card("x", "y")).err(),
        missing
    );
    assert_eq!(supports::delete(&store, owner, id, 1).err(), missing);
    assert_eq!(supports::place(&store, owner, id, None).err(), missing);
    assert_eq!(supports::attach(&store, owner, id, &course).err(), missing);
    assert_eq!(supports::detach(&store, owner, id, &course).err(), missing);
    assert_eq!(
        supports::for_review(&store, owner, &session, J0).err(),
        missing
    );
    assert_eq!(
        supports::delete_deck(&store, owner, &deck.id, 1).err(),
        missing
    );
    assert_eq!(
        supports::rename_deck(&store, owner, &deck.id, 1, "x").err(),
        missing
    );
    assert_eq!(
        supports::create_deck(&store, owner, &a.maths, "x").err(),
        missing
    );
    assert_eq!(
        supports::decks(&store, owner, Some(&a.maths)).err(),
        missing
    );
    assert_eq!(supports::decks(&store, owner, None), Ok(vec![]));

    // Ses propres supports ne se lient à rien du profil voisin.
    assert_eq!(
        supports::attach(&store, owner, &own.id, &course).err(),
        missing
    );
    assert_eq!(
        supports::place(&store, owner, &own.id, Some(&deck.id)).err(),
        missing
    );
    let draft = b.draft(card("x", "y"), from_ref(&course));
    assert_eq!(supports::create(&store, owner, draft).err(), missing);
    for filter in [
        Filter {
            subject: Some(a.maths.clone()),
            ..Filter::default()
        },
        Filter {
            within: Some(course),
            ..Filter::default()
        },
        Filter {
            deck: Some(deck.id),
            ..Filter::default()
        },
    ] {
        assert_eq!(
            supports::library(&store, owner, Kind::Card, &filter).err(),
            missing
        );
    }
    assert_eq!(b.ids(&store, Kind::Card, Filter::default()), [own.id]);
    assert_eq!(supports::support(&store, &a.owner, id), Ok(written));
}

#[test]
fn supports_are_kept_after_reopening_the_app() {
    let db = TempDb::new("support-reopen");
    let (owner, written) = {
        let store = Store::open(db.path()).unwrap();
        let a = pupil(&store);
        let written = a.add(&store, card("R", "V"), &[Target::Course(a.course.clone())]);
        (a.owner, written)
    };
    let store = Store::open(db.path()).unwrap();
    assert_eq!(
        supports::support(&store, &owner, &written.id),
        Ok(written.clone())
    );
    assert_eq!(
        supports::reveal(&store, &owner, &written.id).unwrap(),
        verso("V")
    );
}
