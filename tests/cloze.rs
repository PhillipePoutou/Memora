//! Cartes recto/verso et textes à trous (MJ-SUPPORT-002). Données fictives seulement.
mod common;

use common::TempDb;
use memora::{
    domain::{
        course::{ChapterDetails, CourseDetails},
        cycle::Target,
        engine::Score,
        preferences::Preferences,
        profile::{Invalid, ProfileDetails, ProfileId},
        program::{CollegeGrade, Program},
        subject::{PALETTE, SubjectDetails, SubjectId},
        support::{Answer, Content, Draft, Face, Filter, Kind, Piece, Segment, Support},
    },
    storage::Store,
    usecases::{Error, courses, profiles, review, subjects, supports},
};
use rusqlite::{Connection, types::Value};
use std::slice::from_ref;

/// Midi UTC, le 21 décembre 2026.
const J0: i64 = 1_797_854_400;
const DAY: &str = "2026-12-21";
/// Solution à ne retrouver dans rien de ce qui précède la révélation.
const SECRET: &str = "SOLUTIONCACHEE";

fn pupil(store: &Store) -> (ProfileId, SubjectId, Target) {
    let details = ProfileDetails {
        name: "Élève".into(),
        program: Some(Program::College(CollegeGrade::Troisieme)),
        establishment: None,
        time_zone: "Europe/Paris".parse().unwrap(),
        preferences: Preferences::default(),
    };
    let owner = profiles::create(store, details).unwrap().id;
    let details = SubjectDetails::new("Histoire", PALETTE[0]);
    let subject = subjects::create(store, &owner, details).unwrap().id;
    let details = ChapterDetails::new("Rome");
    let chapter = courses::create_chapter(store, &owner, &subject, details)
        .unwrap()
        .id;
    let details = CourseDetails::new(DAY.parse().unwrap());
    let course = courses::create_course(store, &owner, &chapter, details)
        .unwrap()
        .id;
    (owner, subject, Target::Course(course))
}

fn shown(text: &str) -> Segment {
    Segment::Text(text.into())
}

fn hidden(text: &str) -> Segment {
    Segment::Hidden(text.into())
}

fn cloze(segments: &[Segment]) -> Content {
    Content::Cloze {
        segments: segments.to_vec(),
    }
}

fn draft(subject: &SubjectId, content: Content, links: &[Target]) -> Draft {
    Draft {
        subject_id: subject.clone(),
        deck_id: None,
        content,
        links: links.to_vec(),
    }
}

/// Long texte : lignes vides, tabulations, espaces en bord et répétés, accents
/// précomposés et décomposés, caractères composés, texte qui ressemble à un trou.
fn long_text() -> Vec<Segment> {
    let mut segments = vec![
        shown("  La République romaine\r\n\r\n\tEn "),
        hidden("509 av. J.-C."),
        shown(", les Romains chassent le dernier roi.\n  Deux  "),
        hidden("consuls"),
        shown(" sont e\u{301}lus ; le "),
        hidden("Se\u{301}nat"),
        shown(" conseille. 👩‍🏫 🇮🇹 {{ pas un trou }} […] "),
        hidden("👨‍👩‍👧"),
        hidden("œuvre\nsur deux lignes"),
    ];
    for line in 0..200 {
        segments.push(shown(&format!("\nLigne {line} : ")));
        segments.push(hidden(&format!("réponse {line}")));
    }
    segments.push(shown("\n\n  "));
    segments
}

/// Ce que l'écran montre avant la révélation.
fn pieces(segments: &[Segment]) -> Face {
    let pieces = segments
        .iter()
        .map(|segment| match segment {
            Segment::Text(text) => Piece::Text(text.clone()),
            Segment::Hidden(_) => Piece::Gap,
        })
        .collect();
    Face::Cloze { pieces }
}

#[test]
fn a_long_text_keeps_its_layout_and_answers_after_edits() {
    let db = TempDb::new("cloze-layout");
    let (owner, id, mut segments) = {
        let store = Store::open(db.path()).unwrap();
        let (owner, subject, _) = pupil(&store);
        let segments = long_text();
        let new = draft(&subject, cloze(&segments), &[]);
        let card = supports::create(&store, &owner, new).unwrap();
        assert_eq!(card.face, pieces(&segments));
        (owner, card.id, segments)
    };
    let store = Store::open(db.path()).unwrap();
    let original = Answer::Cloze(segments.clone());
    assert_eq!(supports::reveal(&store, &owner, &id), Ok(original.clone()));

    // La correction repart de ce que la révélation rend.
    let unchanged = supports::edit(&store, &owner, &id, 1, cloze(&segments)).unwrap();
    assert_eq!(unchanged.version, 1);
    segments[1] = hidden("-509");
    segments.push(hidden(" fin "));
    let edited = supports::edit(&store, &owner, &id, 1, cloze(&segments)).unwrap();
    assert_eq!((edited.version, &edited.face), (2, &pieces(&segments)));
    assert_eq!(
        supports::reveal(&store, &owner, &id),
        Ok(Answer::Cloze(segments.clone()))
    );
    assert_eq!(
        supports::reveal_revision(&store, &owner, &id, 1),
        Ok(original)
    );

    // Déplacer un trou sans changer le texte est une nouvelle rédaction.
    let moved = [shown("ab ab"), hidden("!")];
    supports::edit(&store, &owner, &id, 2, cloze(&moved)).unwrap();
    let first = [hidden("ab"), shown(" ab!")];
    let second = [shown("ab "), hidden("ab"), shown("!")];
    supports::edit(&store, &owner, &id, 3, cloze(&first)).unwrap();
    let last = supports::edit(&store, &owner, &id, 4, cloze(&second)).unwrap();
    assert_eq!(last.version, 5);
    assert_eq!(
        supports::reveal(&store, &owner, &id),
        Ok(Answer::Cloze(second.to_vec()))
    );
}

#[test]
fn neighbouring_text_is_joined_and_bad_gaps_are_refused() {
    let db = TempDb::new("cloze-input");
    let store = Store::open(db.path()).unwrap();
    let (owner, subject, _) = pupil(&store);
    let split = [shown("Le "), shown(""), shown("roi "), hidden("Tarquin")];
    let new = draft(&subject, cloze(&split), &[]);
    let card = supports::create(&store, &owner, new).unwrap();
    assert_eq!(card.face, pieces(&[shown("Le roi "), hidden("Tarquin")]));

    for (segments, cause) in [
        (vec![], Invalid::NoGap),
        (vec![shown("Sans trou")], Invalid::NoGap),
        (vec![shown("a"), hidden("")], Invalid::EmptyGap),
        (vec![shown("a"), hidden(" \n\t")], Invalid::EmptyGap),
        (vec![hidden("ok"), hidden("\u{200B}")], Invalid::EmptyGap),
        // Accent séparé de sa lettre, famille ou drapeau coupés en deux.
        (vec![hidden("e"), shown("\u{301}")], Invalid::SplitCharacter),
        (
            vec![shown("e"), hidden("\u{301}t")],
            Invalid::SplitCharacter,
        ),
        (
            vec![hidden("👨"), shown("\u{200D}👩")],
            Invalid::SplitCharacter,
        ),
        (vec![shown("🇫"), hidden("🇷")], Invalid::SplitCharacter),
        (vec![hidden("a\r"), shown("\nb")], Invalid::SplitCharacter),
    ] {
        let refused = Err(Error::Invalid(cause));
        let new = draft(&subject, cloze(&segments), &[]);
        assert_eq!(
            supports::create(&store, &owner, new),
            refused,
            "{segments:?}"
        );
        let edited = supports::edit(&store, &owner, &card.id, 1, cloze(&segments));
        assert_eq!(edited, refused, "{segments:?}");
    }
    let kept = supports::library(&store, &owner, Kind::Card, &Filter::default());
    assert_eq!(kept, Ok(vec![card]));
}

#[test]
fn a_card_can_change_form_but_not_become_a_sheet() {
    let db = TempDb::new("cloze-form");
    let store = Store::open(db.path()).unwrap();
    let (owner, subject, _) = pupil(&store);
    let written = Content::Card {
        front: "Qui ?".into(),
        back: "Tarquin".into(),
    };
    let card = supports::create(&store, &owner, draft(&subject, written, &[])).unwrap();
    let deck = supports::create_deck(&store, &owner, &subject, "Rois").unwrap();
    supports::place(&store, &owner, &card.id, Some(&deck.id)).unwrap();
    let holed = cloze(&[hidden("Tarquin")]);
    let changed = supports::edit(&store, &owner, &card.id, 1, holed).unwrap();
    assert_eq!(changed.face, pieces(&[hidden("Tarquin")]));
    assert_eq!(changed.deck_id, Some(deck.id));
    let history = supports::history(&store, &owner, &card.id).unwrap();
    assert_eq!(history[0].face, card.face);
    assert_eq!(history[1].face, changed.face);

    let sheet = Content::Sheet {
        title: "T".into(),
        body: "C".into(),
    };
    let memo = supports::create(&store, &owner, draft(&subject, sheet, &[])).unwrap();
    let refused = supports::edit(&store, &owner, &memo.id, 1, cloze(&[hidden("x")]));
    assert_eq!(refused, Err(Error::Invalid(Invalid::SupportKind)));
    assert_eq!(
        supports::reveal(&store, &owner, &memo.id),
        Err(Error::NotFound)
    );
}

/// Contenu de toutes les tables, pour constater que rien ne bouge.
fn everything(db: &TempDb) -> Vec<(String, Vec<Value>)> {
    let db = Connection::open(db.path()).unwrap();
    let mut statement = db
        .prepare("SELECT name FROM sqlite_schema WHERE type = 'table' ORDER BY name")
        .unwrap();
    let tables: Vec<String> = statement
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(|name| name.unwrap())
        .collect();
    let mut all = Vec::new();
    for table in tables {
        let mut statement = db.prepare(&format!("SELECT * FROM {table}")).unwrap();
        let columns = statement.column_count();
        let mut rows = statement.query([]).unwrap();
        while let Some(row) = rows.next().unwrap() {
            let values = (0..columns).map(|i| row.get(i).unwrap()).collect();
            all.push((table.clone(), values));
        }
    }
    all
}

#[test]
fn nothing_hidden_is_given_before_the_reveal_which_writes_nothing() {
    let db = TempDb::new("cloze-reveal");
    let store = Store::open(db.path()).unwrap();
    let (owner, subject, course) = pupil(&store);
    let segments = [shown("Le roi "), hidden(SECRET), shown(" est chassé.")];
    let new = draft(&subject, cloze(&segments), from_ref(&course));
    let holed = supports::create(&store, &owner, new).unwrap();
    let written = Content::Card {
        front: "Qui ?".into(),
        back: SECRET.into(),
    };
    let new = draft(&subject, written, from_ref(&course));
    let two_sided = supports::create(&store, &owner, new).unwrap();
    let deck = supports::create_deck(&store, &owner, &subject, "Rois").unwrap();
    for card in [&holed, &two_sided] {
        supports::place(&store, &owner, &card.id, Some(&deck.id)).unwrap();
    }
    let cycle = courses::open_cycle(&store, &owner, &course, DAY.parse().unwrap())
        .unwrap()
        .id;
    let session = review::open(&store, &owner, &cycle, J0).unwrap().review.id;
    review::confirm_score(&store, &owner, &session, Score::new(50).unwrap()).unwrap();

    let before = everything(&db);
    let in_deck = Filter {
        deck: Some(deck.id),
        ..Filter::default()
    };
    let in_course = Filter {
        within: Some(course),
        ..Filter::default()
    };
    let listed = |filter| supports::library(&store, &owner, Kind::Card, &filter).unwrap();
    let cards: Vec<Support> = [listed(in_deck), listed(in_course)]
        .into_iter()
        .chain([supports::for_review(&store, &owner, &session).unwrap()])
        .flatten()
        .collect();
    assert_eq!(cards.len(), 6);
    for card in &cards {
        let one = supports::support(&store, &owner, &card.id).unwrap();
        let history = supports::history(&store, &owner, &card.id).unwrap();
        let text = format!("{card:?}{one:?}{history:?}");
        assert!(!text.contains(SECRET), "{text}");
    }
    let new = draft(&subject, cloze(&segments), &[]);
    assert!(!format!("{new:?}").contains(SECRET));

    let answer = supports::reveal(&store, &owner, &holed.id).unwrap();
    assert!(!format!("{answer:?}").contains(SECRET));
    assert_eq!(answer, Answer::Cloze(segments.to_vec()));
    assert_eq!(
        supports::reveal(&store, &owner, &two_sided.id),
        Ok(Answer::Back(SECRET.into()))
    );
    supports::reveal_revision(&store, &owner, &holed.id, 1).unwrap();
    // Ni J validé, ni score, ni historique : aucune ligne n'a changé.
    assert_eq!(everything(&db), before);
}

#[test]
fn another_profile_reveals_and_edits_nothing() {
    let db = TempDb::new("cloze-isolation");
    let store = Store::open(db.path()).unwrap();
    let (owner, subject, _) = pupil(&store);
    let (other, other_subject, _) = pupil(&store);
    let new = draft(&subject, cloze(&[hidden(SECRET)]), &[]);
    let card = supports::create(&store, &owner, new).unwrap();
    let missing = Some(Error::NotFound);
    let id = &card.id;
    assert_eq!(supports::support(&store, &other, id).err(), missing);
    assert_eq!(supports::reveal(&store, &other, id).err(), missing);
    assert_eq!(
        supports::reveal_revision(&store, &other, id, 1).err(),
        missing
    );
    let edited = supports::edit(&store, &other, id, 1, cloze(&[hidden("x")]));
    assert_eq!(edited.err(), missing);
    let elsewhere = draft(&subject, cloze(&[hidden("x")]), &[]);
    assert_eq!(supports::create(&store, &other, elsewhere).err(), missing);
    let listed = Filter {
        subject: Some(other_subject),
        ..Filter::default()
    };
    let listed = supports::library(&store, &other, Kind::Card, &listed);
    assert_eq!(listed, Ok(vec![]));
}
