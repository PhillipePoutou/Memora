//! Sauvegarde et transfert sans compte (MJ-BACKUP-001). Données fictives seulement.
mod common;

use chrono::{NaiveDate, Weekday};
use common::TempDb;
use memora::{
    domain::{
        backup::{Archive, Cell, Export, MAX_BYTES, OnDuplicate, Refusal},
        capacity::{Capacity, Limit},
        course::{ChapterDetails, CourseDetails, NotionDetails},
        cycle::Target,
        engine::Score,
        exam::{ExamDetails, ExamKind, Outcome, Scale},
        new_course::{ChapterChoice, NewCourse, RequestKey},
        preferences::{CardSize, Preferences, Theme},
        profile::{ProfileDetails, ProfileId},
        program::{LyceeGrade, Program},
        redistribution::Origin,
        reminder::{Kind as ReminderKind, Setting},
        sheet::{Block, Figure, Picture},
        subject::{PALETTE, SubjectDetails},
        support::{Answer, Content, Draft, Filter, Kind, Segment, Support, SupportId},
        timetable::{Change, ClockTime, Hours, SlotDetails, WeekLetter},
    },
    storage::Store,
    usecases::{
        backup::{self, Error},
        capacity, courses, engine, exams, new_course, preparations, profiles, redistribution,
        reminders, reschedule, review,
        sheets::{self, Opened},
        subjects, supports, timetable,
    },
};
use rusqlite::{Connection, types::Value};

/// Midi UTC, le 21 décembre 2026, un lundi.
const J0: i64 = 1_797_854_400;
const SECOND: i64 = 86_400;

fn date(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

fn details(name: &str) -> ProfileDetails {
    ProfileDetails {
        name: name.into(),
        program: Some(Program::Lycee {
            grade: LyceeGrade::Terminale,
            track: None,
            specialties: vec!["Spécialité fictive".into()],
        }),
        establishment: Some("Lycée fictif".into()),
        time_zone: "Indian/Reunion".parse().unwrap(),
        preferences: Preferences {
            card_size: CardSize::Large,
            theme: Theme::Light,
        },
    }
}

/// Accents et retour à la ligne : les trous sont comptés en octets.
fn cloze() -> Vec<Segment> {
    vec![
        Segment::Text("L’été,\nla dérivée de ".into()),
        Segment::Hidden("x²".into()),
        Segment::Text(" vaut ".into()),
        Segment::Hidden("2x".into()),
    ]
}

/// Un profil qui remplit toutes les tables, par les cas d'usage.
fn pupil(store: &Store, name: &str) -> ProfileId {
    let owner = profiles::create(store, details(name)).unwrap().id;
    let subject = SubjectDetails {
        teacher: Some("Enseignant fictif".into()),
        ..SubjectDetails::new("Mathématiques", PALETTE[0])
    };
    let maths = subjects::create(store, &owner, subject).unwrap().id;

    let form = NewCourse {
        key: RequestKey::new("saisie-1"),
        subject: Some(maths.clone()),
        chapter: ChapterChoice::Titled("Suites".into()),
        course: CourseDetails::new(date("2026-12-21")),
        notions: vec![NotionDetails::new("Récurrence")],
    };
    let created = new_course::submit(store, &owner, form).unwrap();
    let course = created.course.id.clone();
    let chapter = created.course.chapter_id.clone();
    let notion = courses::notions(store, &owner, &course).unwrap()[0]
        .id
        .clone();
    courses::create_chapter(store, &owner, &maths, ChapterDetails::new("Limites")).unwrap();

    // Une autre matière et un autre cours, cibles des liens faux.
    let physics = SubjectDetails::new("Physique", PALETTE[1]);
    let physics = subjects::create(store, &owner, physics).unwrap().id;
    courses::create_chapter(store, &owner, &physics, ChapterDetails::new("Ondes")).unwrap();
    let limits = courses::chapters(store, &owner, &maths).unwrap()[1]
        .id
        .clone();
    let apart = CourseDetails::new(date("2026-12-20"));
    let apart = courses::create_course(store, &owner, &limits, apart).unwrap();
    courses::add_notion(store, &owner, &apart.id, NotionDetails::new("Asymptote")).unwrap();

    // Trois séances, pour des résultats, des scores et un ajustement d'intervalle.
    for (number, day) in [0, 1, 4].into_iter().enumerate() {
        let now = J0 + day * SECOND;
        let session = review::open(store, &owner, &created.cycle.id, now).unwrap();
        let id = session.review.id.clone();
        let score = Score::new(100).unwrap();
        review::confirm_score(store, &owner, &id, score).unwrap();
        let checked = review::check(store, &owner, &id, &notion, true).unwrap();
        let key = RequestKey::new(format!("validation-{number}"));
        review::finish(store, &owner, &id, checked.version, &key, now).unwrap();
    }

    let mut limits = Capacity::default();
    limits.set_weekly(Weekday::Mon, Some(Limit::new(4)));
    limits
        .add_leave(date("2027-01-02"), date("2027-01-03"))
        .unwrap();
    // La révision qui suit les trois séances tombe un jour indisponible : déplacée.
    limits
        .add_leave(date("2026-12-30"), date("2026-12-30"))
        .unwrap();
    capacity::save(store, &owner, 0, &limits).unwrap();
    let now = J0 + 4 * SECOND;
    let proposal = redistribution::preview(store, &owner, now).unwrap();
    redistribution::accept(store, &owner, &proposal, now).unwrap();
    assert_eq!(
        redistribution::moves(store, &owner, &created.cycle.id)
            .unwrap()
            .len(),
        1
    );

    let mut exam = ExamDetails::new(
        maths.clone(),
        vec![chapter.clone()],
        ExamKind::Test,
        date("2026-12-18"),
    );
    exam.scale = Some(Scale::from_hundredths(2000).unwrap());
    exam.outcome = Some(Outcome::Score(1550));
    exams::create(store, &owner, exam).unwrap();

    // Deux préparations acceptées, une faite et une à faire.
    let chapters = vec![chapter.clone(), apart.chapter_id.clone()];
    let exam = ExamDetails::new(maths.clone(), chapters, ExamKind::Oral, date("2027-01-08"));
    let exam = exams::create(store, &owner, exam).unwrap();
    let proposal = preparations::preview(store, &owner, &exam.id, now).unwrap();
    preparations::accept(store, &owner, &proposal, now).unwrap();
    let accepted = preparations::for_exam(store, &owner, &exam.id).unwrap();
    assert_eq!(accepted.len(), 2);
    preparations::complete(store, &owner, &accepted[0].id, now).unwrap();

    timetable::set_week(store, &owner, date("2026-12-21"), Some(WeekLetter::A)).unwrap();
    let hours = Hours::new(
        ClockTime::from_minutes(480).unwrap(),
        ClockTime::from_minutes(540).unwrap(),
    )
    .unwrap();
    let slot = SlotDetails::new(maths.clone(), Weekday::Mon, hours, date("2026-12-21"));
    let slot = timetable::create_slot(store, &owner, slot).unwrap();
    let occurrence = date("2026-12-28");
    timetable::change(
        store,
        &owner,
        &slot.id,
        slot.version,
        occurrence,
        Change::Cancelled,
    )
    .unwrap();

    let deck = supports::create_deck(store, &owner, &maths, "Paquet").unwrap();
    let card = Draft {
        subject_id: maths.clone(),
        deck_id: Some(deck.id),
        content: Content::Card {
            front: "Recto".into(),
            back: "Verso\nsur deux lignes".into(),
        },
        links: vec![Target::Notion(notion)],
    };
    let card = supports::create(store, &owner, card).unwrap();
    let edited = Content::Card {
        front: "Recto corrigé".into(),
        back: "Verso".into(),
    };
    supports::edit(store, &owner, &card.id, card.version, edited).unwrap();
    let maths_again = maths.clone();
    let sheet = Draft {
        subject_id: maths,
        deck_id: None,
        content: Content::Sheet {
            title: "Fiche".into(),
            body: "Texte".into(),
        },
        links: vec![Target::Chapter(chapter), Target::Course(course)],
    };
    supports::create(store, &owner, sheet).unwrap();
    let cloze = Draft {
        subject_id: maths_again,
        deck_id: None,
        content: Content::Cloze { segments: cloze() },
        links: vec![],
    };
    supports::create(store, &owner, cloze).unwrap();
    block_sheet(store, &owner);
    let setting = Setting {
        enabled: true,
        at: "18:45".parse().unwrap(),
    };
    reminders::set(store, &owner, ReminderKind::Exams, setting).unwrap();
    owner
}

/// Début d'un PNG d'un pixel, avec `pixels` octets de données.
fn png(pixels: u8) -> Vec<u8> {
    let chunk = |name: &[u8], data: &[u8]| {
        let mut chunk = u32::try_from(data.len()).unwrap().to_be_bytes().to_vec();
        chunk.extend_from_slice(name);
        chunk.extend_from_slice(data);
        chunk.extend_from_slice(&[0; 4]);
        chunk
    };
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    png.extend(chunk(b"IHDR", &[0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0]));
    png.extend(chunk(b"IDAT", &vec![7; usize::from(pixels)]));
    png.extend(chunk(b"IEND", &[]));
    png
}

/// Bloc d'une version plus récente, dans une forme que celle-ci ne connaît pas.
const NEWER: &str = r#"{"type":"video","v":1, "at": 1.50}"#;

/// Une fiche en blocs : un bloc inconnu, puis deux rédactions avec leurs images.
fn block_sheet(store: &Store, owner: &ProfileId) -> SupportId {
    let subject = subjects::list(store, owner).unwrap()[0].id.clone();
    let file = format!(
        r#"{{"format":"memora.fiche","version":1,"title":"Fiche en blocs","blocks":[{NEWER}]}}"#
    );
    let id = sheets::import(store, owner, &subject, file.as_bytes())
        .unwrap()
        .id;
    let mut sheet = sheets::open(store, owner, &id).unwrap().sheet;
    for (version, pixels) in [(1, 1), (2, 2)] {
        sheet.blocks.push(Block::Schema(Figure {
            picture: Picture::new(&png(pixels)).unwrap(),
            alt: "Schéma".into(),
            caption: "Légende".into(),
        }));
        sheets::save(store, owner, &id, version, sheet.clone()).unwrap();
    }
    id
}

/// Ce qu'une fiche montre : bibliothèque, toutes ses rédactions et son fichier.
fn sheets_of(store: &Store, owner: &ProfileId) -> Vec<(Support, Vec<Opened>, String)> {
    supports::library(store, owner, Kind::Sheet, &Filter::default())
        .unwrap()
        .into_iter()
        .map(|sheet| {
            let revisions = (1..=sheet.version)
                .map(|version| sheets::revision(store, owner, &sheet.id, version).unwrap())
                .collect();
            let file = sheets::export(store, owner, &sheet.id).unwrap();
            (sheet, revisions, file)
        })
        .collect()
}

#[test]
fn block_sheets_travel_with_their_pictures_and_newer_blocks() {
    let (from, to) = (TempDb::new("backup-sheet"), TempDb::new("restore-sheet"));
    let store = Store::open(from.path()).unwrap();
    let owner = pupil(&store, "Élève");
    let export = exported(&store, &owner);
    // Les deux fiches, saisie en texte et en blocs, et les deux cartes.
    assert_eq!(export.summary.supports, 4);

    let other = Store::open(to.path()).unwrap();
    assert_eq!(
        backup::inspect(&other, &export.bytes).unwrap().summary,
        export.summary
    );
    let restored = backup::restore(&other, &export.bytes, OnDuplicate::Refuse)
        .unwrap()
        .id;
    let sheets = sheets_of(&other, &restored);
    assert_eq!(sheets, sheets_of(&store, &owner));
    let blocks = &sheets[1];
    assert_eq!(blocks.1.len(), 3);
    assert!(blocks.2.contains(NEWER));
    assert_eq!(content(&to, &restored), content(&from, &owner));

    // Restaurée à côté d'elle-même, la copie reçoit ses propres identifiants.
    let copy = backup::restore(&store, &export.bytes, OnDuplicate::KeepBoth)
        .unwrap()
        .id;
    let copied = sheets_of(&store, &copy);
    assert_ne!(copied[1].0.id, blocks.0.id);
    assert_eq!((&copied[1].1, &copied[1].2), (&blocks.1, &blocks.2));
}

#[test]
fn an_archive_with_damaged_blocks_is_refused() {
    let db = TempDb::new("backup-blocks");
    let store = Store::open(db.path()).unwrap();
    let owner = pupil(&store, "Élève");
    let export = exported(&store, &owner);
    let target = TempDb::new("backup-blocks-to");
    let other = Store::open(target.path()).unwrap();
    let before = dump(&target);

    // La table des éléments gardés à part : le bloc inconnu, puis les deux images.
    let parts = |archive: &Archive| {
        let table = archive.tables.iter().find(|t| t.name == "support_parts");
        table.unwrap().rows.len()
    };
    assert_eq!(parts(&Archive::decode(&export.bytes).unwrap()), 3);
    let damages: [&dyn Fn(&mut Archive); 5] = [
        // Une image ou un bloc gardé à part qui manque.
        &|a| remove(a, "support_parts", 2),
        &|a| remove(a, "support_parts", 0),
        // Une image d'une rédaction passée qui n'en est plus une.
        &|a| set(a, "support_parts", 1, "data", text("PHN2Zz4=")),
        // Un bloc gardé à part qui n'est plus un bloc.
        &|a| set(a, "support_parts", 0, "data", text("[]")),
        // Un numéro qui ferait déborder le suivant.
        &|a| set(a, "support_parts", 0, "number", Cell::Integer(1 << 40)),
    ];
    for (index, damage) in damages.iter().enumerate() {
        let bytes = forged(&export, |archive| damage(archive));
        assert_eq!(refusal(&other, &bytes), Refusal::Inconsistent, "{index}");
    }
    assert_eq!(dump(&target), before);
}

fn remove(archive: &mut Archive, table: &str, row: usize) {
    let found = archive.tables.iter_mut().find(|t| t.name == table);
    found.unwrap().rows.remove(row);
}

/// Des rédactions qui citent toutes les mêmes grandes images se vérifient vite.
#[test]
fn many_revisions_of_a_sheet_are_checked_quickly() {
    let db = TempDb::new("backup-revisions");
    let store = Store::open(db.path()).unwrap();
    let owner = pupil(&store, "Élève");
    let id = block_sheet(&store, &owner);
    let mut sheet = sheets::open(&store, &owner, &id).unwrap().sheet;
    for number in 0..200 {
        sheet.title = format!("Fiche {number}");
        let version = 3 + number;
        sheets::save(&store, &owner, &id, version, sheet.clone()).unwrap();
    }
    let start = std::time::Instant::now();
    let export = exported(&store, &owner);
    backup::inspect(&store, &export.bytes).unwrap();
    assert!(start.elapsed().as_secs() < 30);
}

/// Tout le contenu de la base, profil actif compris, pour comparer avant et après.
fn dump(db: &TempDb) -> Vec<(String, Vec<Vec<Value>>)> {
    let db = Connection::open(db.path()).unwrap();
    let mut tables = db
        .prepare("SELECT name FROM sqlite_schema WHERE type = 'table' ORDER BY name")
        .unwrap();
    let tables: Vec<String> = tables
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    tables
        .into_iter()
        .map(|table| {
            let mut statement = db.prepare(&format!("SELECT * FROM {table}")).unwrap();
            let width = statement.column_count();
            let rows = statement
                .query_map([], |r| (0..width).map(|i| r.get(i)).collect())
                .unwrap()
                .map(Result::unwrap)
                .collect();
            (table, rows)
        })
        .collect()
}

/// Lignes d'un profil, sans son identifiant, qui seul change à la restauration.
fn content(db: &TempDb, owner: &ProfileId) -> Vec<(String, Vec<Vec<Value>>)> {
    let owner = Value::Text(owner.as_str().to_owned());
    dump(db)
        .into_iter()
        .filter(|(table, _)| table != "active_profile")
        .map(|(table, rows)| {
            let rows = rows
                .into_iter()
                .filter(|row| row.contains(&owner))
                .map(|row| row.into_iter().filter(|v| *v != owner).collect())
                .collect();
            (table, rows)
        })
        .collect()
}

fn exported(store: &Store, owner: &ProfileId) -> Export {
    backup::export(store, owner, J0).unwrap()
}

/// Archive dont les sommes sont justes mais le contenu modifié.
fn forged(export: &Export, change: impl FnOnce(&mut Archive)) -> Vec<u8> {
    let mut archive = Archive::decode(&export.bytes).unwrap();
    change(&mut archive);
    archive.encode().unwrap()
}

fn set(archive: &mut Archive, table: &str, row: usize, column: &str, value: Cell) {
    let table = archive.tables.iter_mut().find(|t| t.name == table).unwrap();
    let column = table.columns.iter().position(|c| c == column).unwrap();
    table.rows[row][column] = value;
}

/// Valeur d'une colonne dans la ligne dont `key` vaut `value`.
fn find(archive: &Archive, table: &str, key: &str, value: &str, column: &str) -> Cell {
    let table = archive.tables.iter().find(|t| t.name == table).unwrap();
    let at = |name: &str| table.columns.iter().position(|c| c == name).unwrap();
    let row = table.rows.iter().find(|row| row[at(key)] == text(value));
    row.unwrap()[at(column)].clone()
}

/// Ligne de la préparation qui n'est pas encore faite.
fn to_do(archive: &Archive) -> usize {
    let table = archive.tables.iter().find(|t| t.name == "preparations");
    let table = table.unwrap();
    let done = table.columns.iter().position(|c| c == "done_day").unwrap();
    let pending = table.rows.iter().position(|row| row[done] == Cell::Null);
    pending.unwrap()
}

/// Remplace un identifiant partout : les liens tiennent encore.
fn rename(archive: &mut Archive, old: &Cell, new: Cell) {
    for table in &mut archive.tables {
        for row in &mut table.rows {
            for cell in row.iter_mut().filter(|cell| *cell == old) {
                *cell = new.clone();
            }
        }
    }
}

fn text(value: &str) -> Cell {
    Cell::Text(value.into())
}

fn refusal(store: &Store, bytes: &[u8]) -> Refusal {
    let inspected = backup::inspect(store, bytes);
    let Err(Error::Refused(seen)) = inspected else {
        panic!("archive acceptée à l'examen");
    };
    for choice in [OnDuplicate::Refuse, OnDuplicate::KeepBoth] {
        let Err(Error::Refused(cause)) = backup::restore(store, bytes, choice) else {
            panic!("archive restaurée");
        };
        assert_eq!(cause, seen);
    }
    seen
}

#[test]
fn another_computer_gets_the_same_dates_scores_texts_and_links() {
    let (first, second, usb) = (
        TempDb::new("export"),
        TempDb::new("import"),
        TempDb::new("usb"),
    );
    let source = Store::open(first.path()).unwrap();
    let owner = pupil(&source, "Élève");
    let original = content(&first, &owner);
    for (table, rows) in &original {
        assert!(!rows.is_empty(), "{table} absente du jeu d'essai");
    }

    let export = exported(&source, &owner);
    assert_eq!(export.summary.profile_name, "Élève");
    assert_eq!(
        (export.summary.results, export.summary.supports),
        (3, 4),
        "{:?}",
        export.summary
    );
    let file = usb.path().with_file_name(export.summary.file_name());
    backup::write::<()>(&export, &file).unwrap();

    let target = Store::open(second.path()).unwrap();
    let bytes = backup::read::<()>(&file).unwrap();
    assert!(bytes == export.bytes);
    let preview = backup::inspect(&target, &bytes).unwrap();
    assert_eq!(preview.summary, export.summary);
    assert_eq!(preview.duplicates, []);
    let restored = backup::restore(&target, &bytes, OnDuplicate::Refuse).unwrap();

    assert_eq!(content(&second, &restored.id), original);
    assert_eq!(
        profiles::program_history(&target, &restored.id),
        profiles::program_history(&source, &owner)
    );
    let maths = subjects::list(&source, &owner).unwrap();
    assert_eq!(subjects::list(&target, &restored.id).unwrap(), maths);
    for kind in [Kind::Card, Kind::Sheet] {
        let library = |store, owner| supports::library(store, owner, kind, &Filter::default());
        let cards = library(&source, &owner).unwrap();
        assert_eq!(library(&target, &restored.id).unwrap(), cards);
        for card in cards {
            assert_eq!(
                supports::history(&target, &restored.id, &card.id),
                supports::history(&source, &owner, &card.id)
            );
        }
    }
    let chapters = courses::chapters(&source, &owner, &maths[0].id).unwrap();
    let course = courses::courses(&source, &owner, &chapters[0].id).unwrap()[0].clone();
    let followed = Target::Course(course.id.clone());
    let cycles = courses::cycles(&source, &owner, &followed).unwrap();
    assert_eq!(
        courses::cycles(&target, &restored.id, &followed).unwrap(),
        cycles
    );
    assert_eq!(
        engine::attempts(&target, &restored.id, &cycles[0].id),
        engine::attempts(&source, &owner, &cycles[0].id)
    );
    let agenda = |store, owner| {
        let (from, to) = (date("2026-12-01"), date("2027-01-31"));
        exams::agenda(store, owner, from, to).unwrap()
    };
    for exam in agenda(&source, &owner) {
        assert_eq!(
            preparations::for_exam(&target, &restored.id, &exam.id),
            preparations::for_exam(&source, &owner, &exam.id)
        );
    }
    // La saisie rejouée rend le même cours, et la révision suivante se fait.
    let replayed = NewCourse {
        key: RequestKey::new("saisie-1"),
        subject: Some(maths[0].id.clone()),
        chapter: ChapterChoice::Titled("Suites".into()),
        course: CourseDetails::new(date("2026-12-21")),
        notions: vec![],
    };
    let replayed = new_course::submit(&target, &restored.id, replayed).unwrap();
    assert_eq!(replayed.course, course);
    let due = cycles[0].due.unwrap();
    let days = (due - date("2026-12-21")).num_days();
    review::open(&target, &restored.id, &cycles[0].id, J0 + days * SECOND).unwrap();
    // Le profil actif reste celui de l'appareil.
    assert_eq!(profiles::Profiles::active(&target), Ok(None));
}

#[test]
fn a_cloze_card_keeps_its_gaps_and_solutions() {
    let (first, second) = (TempDb::new("cloze"), TempDb::new("cloze-target"));
    let source = Store::open(first.path()).unwrap();
    let owner = pupil(&source, "Élève");
    let export = exported(&source, &owner);
    let target = Store::open(second.path()).unwrap();
    let restored = backup::restore(&target, &export.bytes, OnDuplicate::Refuse).unwrap();
    let library = |store: &Store, owner: &ProfileId| {
        supports::library(store, owner, Kind::Card, &Filter::default()).unwrap()
    };
    let cards = library(&source, &owner);
    assert_eq!(library(&target, &restored.id), cards);
    let answers: Vec<Answer> = cards
        .iter()
        .map(|card| supports::reveal(&target, &restored.id, &card.id).unwrap())
        .collect();
    assert!(answers.contains(&Answer::Cloze(cloze())));
}

#[test]
fn a_moved_review_keeps_its_dates_and_origin() {
    let (first, second) = (TempDb::new("moved"), TempDb::new("moved-target"));
    let source = Store::open(first.path()).unwrap();
    let owner = pupil(&source, "Élève");
    let export = exported(&source, &owner);
    let target = Store::open(second.path()).unwrap();
    let restored = backup::restore(&target, &export.bytes, OnDuplicate::Refuse).unwrap();
    let maths = subjects::list(&target, &restored.id).unwrap()[0].id.clone();
    let chapters = courses::chapters(&target, &restored.id, &maths).unwrap();
    let course = courses::courses(&target, &restored.id, &chapters[0].id).unwrap()[0]
        .id
        .clone();
    let cycle = courses::cycles(&target, &restored.id, &Target::Course(course)).unwrap()[0].clone();
    let moves = redistribution::moves(&target, &restored.id, &cycle.id).unwrap();
    let [moved] = &moves[..] else {
        panic!("{moves:?}");
    };
    assert_eq!(moved.origin, Origin::Redistribution);
    assert_eq!(moved.from, date("2026-12-30"));
    assert_eq!(cycle.due, Some(moved.to));
    assert_ne!(moved.from, moved.to);
    assert_eq!(
        redistribution::moves(&source, &owner, &cycle.id),
        Ok(moves.clone())
    );
}

/// Date choisie par l'élève (#18) : le J la garde, reste protégé et s'annule
/// encore après la restauration. Une annulation faite avant l'export se restaure.
#[test]
fn a_chosen_date_stays_protected_and_can_still_be_undone() {
    let (first, second, third) = (
        TempDb::new("chosen"),
        TempDb::new("chosen-target"),
        TempDb::new("chosen-undone"),
    );
    let source = Store::open(first.path()).unwrap();
    let owner = pupil(&source, "Élève");
    let followed = |store: &Store, owner: &ProfileId| {
        let maths = subjects::list(store, owner).unwrap()[0].id.clone();
        let chapters = courses::chapters(store, owner, &maths).unwrap();
        let course = courses::courses(store, owner, &chapters[0].id).unwrap()[0]
            .id
            .clone();
        courses::cycles(store, owner, &Target::Course(course)).unwrap()[0].clone()
    };
    let id = followed(&source, &owner).id;
    let now = J0 + 4 * SECOND;
    let preview = reschedule::preview(&source, &owner, &id, date("2027-01-02"), now).unwrap();
    reschedule::confirm(&source, &owner, &preview, true, now).unwrap();
    let chosen = reschedule::current(&source, &owner, &id).unwrap().unwrap();
    assert_eq!(chosen.origin, Origin::Manual);

    let export = exported(&source, &owner);
    let target = Store::open(second.path()).unwrap();
    let restored = backup::restore(&target, &export.bytes, OnDuplicate::Refuse).unwrap();
    assert_eq!(content(&second, &restored.id), content(&first, &owner));
    let cycle = followed(&target, &restored.id);
    assert_eq!(cycle.due, Some(date("2027-01-02")));
    assert_eq!(
        reschedule::current(&target, &restored.id, &cycle.id),
        Ok(Some(chosen))
    );
    let undone = reschedule::undo(&target, &restored.id, &cycle.id, cycle.version).unwrap();
    assert_eq!(undone.due, Some(chosen.previous));

    // Après annulation, la ligne manque mais la version a avancé.
    let export = exported(&target, &restored.id);
    let other = Store::open(third.path()).unwrap();
    let again = backup::restore(&other, &export.bytes, OnDuplicate::Refuse).unwrap();
    assert_eq!(content(&third, &again.id), content(&second, &restored.id));
}

#[test]
fn a_damaged_or_unknown_archive_leaves_the_base_untouched() {
    let (first, second) = (TempDb::new("good"), TempDb::new("kept"));
    let source = Store::open(first.path()).unwrap();
    let owner = pupil(&source, "Élève");
    let export = exported(&source, &owner);
    let target = Store::open(second.path()).unwrap();
    pupil(&target, "Autre");
    let before = dump(&second);
    let bytes = &export.bytes;

    let mut flipped = bytes.clone();
    flipped[bytes.len() / 2] ^= 1;
    let mut newer = bytes.clone();
    newer[b"MEMORA-ARCHIVE ".len()] = b'2';
    let cases = [
        (Vec::new(), Refusal::NotAnArchive),
        (b"{}".to_vec(), Refusal::NotAnArchive),
        (flipped, Refusal::Corrupted),
        (bytes[..bytes.len() - 1].to_vec(), Refusal::Corrupted),
        (bytes[..bytes.len() / 2].to_vec(), Refusal::Corrupted),
        (vec![b'x'; MAX_BYTES + 1], Refusal::TooLarge),
        (newer, Refusal::UnknownVersion),
        (forged(&export, |a| a.schema += 1), Refusal::UnknownVersion),
        (forged(&export, |a| a.schema = 14), Refusal::UnknownVersion),
    ];
    for (bytes, expected) in cases {
        assert_eq!(refusal(&target, &bytes), expected);
    }
    assert_eq!(dump(&second), before);
}

#[test]
fn inconsistent_content_is_refused_even_with_valid_checksums() {
    let (first, second) = (TempDb::new("source"), TempDb::new("hostile"));
    let source = Store::open(first.path()).unwrap();
    let owner = pupil(&source, "Élève");
    let export = exported(&source, &owner);
    let target = Store::open(second.path()).unwrap();
    let other = pupil(&target, "Autre");
    let before = dump(&second);
    // Une matière bien réelle, d'un autre profil de l'appareil.
    let foreign = subjects::list(&target, &other).unwrap()[0].id.clone();
    let absent = "0".repeat(32);

    type Change<'a> = Box<dyn FnOnce(&mut Archive) + 'a>;
    fn cell<'a>(table: &'a str, column: &'a str, value: Cell) -> Change<'a> {
        Box::new(move |a| set(a, table, 0, column, value))
    }
    fn renamed<'a>(new: Cell) -> Change<'a> {
        Box::new(move |a| {
            let old = find(a, "subjects", "name", "Mathématiques", "id");
            rename(a, &old, new);
        })
    }
    fn relinked<'a>(
        table: &'a str,
        row: usize,
        column: &'a str,
        (other, key, value): (&'a str, &'a str, &'a str),
    ) -> Change<'a> {
        Box::new(move |a| {
            let target = find(a, other, key, value, "id");
            set(a, table, row, column, target);
        })
    }
    let cases: Vec<Change> = vec![
        // Liens rompus, ou vers un autre profil.
        cell("chapters", "subject_id", text(&absent)),
        cell("chapters", "subject_id", text(foreign.as_str())),
        // Identifiants mal formés, liens intacts.
        renamed(text("../../etc/passwd")),
        renamed(text(&"A".repeat(32))),
        // Liens que les clés étrangères ne voient pas.
        relinked(
            "exam_chapters",
            0,
            "chapter_id",
            ("chapters", "title", "Ondes"),
        ),
        relinked(
            "support_links",
            1,
            "chapter_id",
            ("chapters", "title", "Ondes"),
        ),
        relinked(
            "review_items",
            0,
            "notion_id",
            ("notions", "title", "Asymptote"),
        ),
        relinked(
            "course_requests",
            0,
            "course_id",
            ("courses", "day", "2026-12-20"),
        ),
        // Séance restée ouverte sur une version que le cycle n'a pas atteinte.
        Box::new(|a| {
            for column in ["request_key", "reason", "next_step", "next_due"] {
                set(a, "reviews", 0, column, Cell::Null);
            }
            set(a, "reviews", 0, "cycle_version", Cell::Integer(99));
        }),
        // Résultats sur des versions que le cycle, sans séance, n'a pas passées.
        Box::new(|a| {
            for name in ["review_items", "reviews", "review_moves"] {
                let table = a.tables.iter_mut().find(|t| t.name == name).unwrap();
                table.rows.clear();
            }
            set(a, "cycles", 0, "version", Cell::Integer(1));
        }),
        cell("reviews", "score", Cell::Null),
        cell("reviews", "next_step", Cell::Integer(2)),
        cell("cycles", "version", Cell::Integer(1 << 53)),
        cell("notions", "position", Cell::Integer(1 << 53)),
        Box::new(|a| {
            // Séance terminée dont le résultat a disparu, avec son motif.
            for name in ["interval_adjustments", "cycle_results"] {
                let table = a.tables.iter_mut().find(|t| t.name == name).unwrap();
                table.rows.clear();
            }
        }),
        // Déplacement d'une version que le cycle n'a pas atteinte, ou illisible.
        // La version courante du cycle est déjà une de trop.
        Box::new(|a| {
            let id = find(a, "review_moves", "origin", "redistribution", "cycle_id");
            let cycles = a.tables.iter().find(|t| t.name == "cycles").unwrap();
            let at = |name: &str| cycles.columns.iter().position(|c| c == name).unwrap();
            let cycle = cycles.rows.iter().find(|row| row[at("id")] == id);
            let current = cycle.unwrap()[at("version")].clone();
            set(a, "review_moves", 0, "cycle_version", current);
        }),
        cell("review_moves", "origin", text("autre")),
        cell("review_moves", "to_day", text("2026-02-30")),
        // Préparation d'un contrôle annulé, à faire pour un contrôle déjà noté, trop
        // tard ou pour un chapitre qui n'en fait pas partie, ou de date illisible.
        Box::new(|a| set(a, "exams", 1, "outcome", text("absent"))),
        Box::new(|a| set(a, "exams", 1, "state", text("cancelled"))),
        Box::new(|a| {
            let row = to_do(a);
            set(a, "preparations", row, "day", text("2027-01-08"));
        }),
        Box::new(|a| {
            let row = to_do(a);
            let outside = find(a, "chapters", "title", "Ondes", "id");
            set(a, "preparations", row, "chapter_id", outside);
        }),
        cell("preparations", "day", text("2026-02-30")),
        // Trous qui ne découpent pas le texte.
        Box::new(|a| {
            let table = a.tables.iter().find(|t| t.name == "support_versions");
            let gaps = table.unwrap().columns.iter().position(|c| c == "gaps");
            let rows = &table.unwrap().rows;
            let row = rows.iter().position(|row| row[gaps.unwrap()] != Cell::Null);
            set(a, "support_versions", row.unwrap(), "gaps", text("0-999"));
        }),
        // Séance ouverte sans score mais avec sa checklist.
        Box::new(|a| {
            for column in ["score", "request_key", "reason", "next_step", "next_due"] {
                set(a, "reviews", 0, column, Cell::Null);
            }
        }),
        // Valeurs que les lecteurs ne comprendraient pas.
        cell("subjects", "color", text("rouge")),
        cell("subjects", "coefficient", text("beaucoup")),
        cell("profiles", "time_zone", text("Ailleurs")),
        cell("profile_programs", "kind", text("inconnu")),
        cell("cycles", "step", Cell::Integer(2)),
        cell("cycles", "due_day", Cell::Null),
        cell("cycles", "version", Cell::Integer(1)),
        cell("courses", "day", text("2026-02-30")),
        cell("support_versions", "version", Cell::Integer(9)),
        cell("cycle_results", "created_utc", text("hier")),
        // Forme du contenu.
        Box::new(|a| {
            let row = a.tables[0].rows[0].clone();
            a.tables[0].rows.push(row);
        }),
        Box::new(|a| a.tables[0].rows.clear()),
        Box::new(|a| a.tables[1].name = "active_profile".into()),
        Box::new(|a| a.tables[1].name = "sqlite_schema".into()),
        Box::new(|a| a.tables[0].columns[0] = "id".into()),
        Box::new(|a| {
            a.tables.pop();
        }),
        Box::new(|a| {
            let table = a.tables[0].clone();
            a.tables.push(table);
        }),
        // Un doublon de ligne heurte la clé primaire.
        Box::new(|a| {
            let row = a.tables[4].rows[0].clone();
            a.tables[4].rows.push(row);
        }),
    ];
    for (number, change) in cases.into_iter().enumerate() {
        let bytes = forged(&export, change);
        assert_eq!(refusal(&target, &bytes), Refusal::Inconsistent, "{number}");
    }
    assert_eq!(dump(&second), before);
}

#[test]
fn a_failure_in_the_middle_of_a_restore_writes_nothing() {
    let (first, second) = (TempDb::new("full"), TempDb::new("failing"));
    let source = Store::open(first.path()).unwrap();
    let owner = pupil(&source, "Élève");
    let export = exported(&source, &owner);
    let target = Store::open(second.path()).unwrap();
    // La dernière table écrite échoue, après toutes les autres.
    Connection::open(second.path())
        .unwrap()
        .execute_batch(
            "CREATE TRIGGER panne BEFORE INSERT ON support_links
             BEGIN SELECT RAISE(ABORT, 'panne'); END",
        )
        .unwrap();
    let before = dump(&second);
    let failed = backup::restore(&target, &export.bytes, OnDuplicate::Refuse);
    assert!(matches!(failed, Err(Error::Storage(_))));
    assert_eq!(dump(&second), before);
}

#[test]
fn duplicates_are_shown_and_never_merged() {
    let db = TempDb::new("duplicates");
    let store = Store::open(db.path()).unwrap();
    let owner = pupil(&store, "Élève");
    let export = exported(&store, &owner);
    let before = dump(&db);

    let preview = backup::inspect(&store, &export.bytes).unwrap();
    let [duplicate] = &preview.duplicates[..] else {
        panic!("{preview:?}");
    };
    assert_eq!(duplicate.profile, owner);
    assert!(duplicate.same_name);
    assert!(duplicate.shared > 10);
    let refused = backup::restore(&store, &export.bytes, OnDuplicate::Refuse);
    assert!(!format!("{refused:?}").contains("Élève"));
    assert!(matches!(refused, Err(Error::Duplicates(seen)) if seen == preview));
    assert_eq!(dump(&db), before);

    // À côté : identifiants neufs, mêmes liens, et l'original intact.
    let kept = content(&db, &owner);
    let copy = backup::restore(&store, &export.bytes, OnDuplicate::KeepBoth).unwrap();
    assert_ne!(copy.id, owner);
    assert_eq!(content(&db, &owner), kept);
    let again = backup::export(&store, &copy.id, J0).unwrap();
    let (a, b) = (
        Archive::decode(&export.bytes).unwrap(),
        Archive::decode(&again.bytes).unwrap(),
    );
    for (a, b) in a.tables.iter().zip(&b.tables) {
        assert_eq!(a.rows.len(), b.rows.len(), "{}", a.name);
        for (a_row, b_row) in a.rows.iter().zip(&b.rows) {
            for (column, (x, y)) in a.columns.iter().zip(a_row.iter().zip(b_row)) {
                let identifier = column == "id" || column.ends_with("_id");
                if identifier && *x != Cell::Null {
                    assert!(x != y, "{}.{column} partagé", a.name);
                } else {
                    assert!(x == y, "{}.{column} changé", a.name);
                }
            }
        }
    }
}

#[test]
fn only_the_chosen_profile_leaves_and_no_secret_with_it() {
    let db = TempDb::new("alone");
    let store = Store::open(db.path()).unwrap();
    let owner = pupil(&store, "Élève");
    let other = profiles::create(&store, details("ZZAUTRE")).unwrap().id;
    let subject = SubjectDetails::new("ZZAUTRE matière", PALETTE[1]);
    subjects::create(&store, &other, subject).unwrap();
    Connection::open(db.path())
        .unwrap()
        .execute(
            "INSERT INTO profile_preferences VALUES (?, 'jeton', 'ZZSECRET')",
            [owner.as_str()],
        )
        .unwrap();
    let export = exported(&store, &owner);
    let written = String::from_utf8(export.bytes).unwrap();
    for absent in ["ZZAUTRE", "ZZSECRET", owner.as_str(), other.as_str()] {
        assert!(!written.contains(absent), "{absent}");
    }
    let unknown = backup::export(&store, &ProfileId::new("inconnu"), J0);
    assert!(matches!(unknown, Err(Error::NotFound)));
}

/// Une préférence ajoutée ne compile pas ici tant qu'elle n'est pas essayée.
#[test]
fn every_preference_travels() {
    let (first, second) = (
        TempDb::new("preferences"),
        TempDb::new("preferences-target"),
    );
    let source = Store::open(first.path()).unwrap();
    // Aucune valeur par défaut, qui ne serait pas écrite.
    let Preferences { card_size, theme } = details("Élève").preferences;
    assert_ne!(card_size, Preferences::default().card_size);
    assert_ne!(theme, Preferences::default().theme);
    let owner = profiles::create(&source, details("Élève")).unwrap();
    let export = exported(&source, &owner.id);
    let target = Store::open(second.path()).unwrap();
    let restored = backup::restore(&target, &export.bytes, OnDuplicate::Refuse).unwrap();
    let restored = profiles::Profiles::load(&target, &restored.id).unwrap();
    assert_eq!(restored.unwrap().details, owner.details);
}

#[test]
fn reminder_settings_travel() {
    let (first, second) = (TempDb::new("reminders"), TempDb::new("reminders-target"));
    let source = Store::open(first.path()).unwrap();
    let owner = profiles::create(&source, details("Élève")).unwrap().id;
    for (kind, enabled, at) in [
        (ReminderKind::DueReviews, true, "07:15"),
        (ReminderKind::Exams, false, "00:00"),
        (ReminderKind::Reorganisation, true, "23:59"),
    ] {
        let at = at.parse().unwrap();
        reminders::set(&source, &owner, kind, Setting { enabled, at }).unwrap();
    }
    let export = exported(&source, &owner);
    let target = Store::open(second.path()).unwrap();
    let restored = backup::restore(&target, &export.bytes, OnDuplicate::Refuse).unwrap();
    assert_eq!(
        reminders::settings(&target, &restored.id),
        reminders::settings(&source, &owner)
    );
    assert_eq!(content(&second, &restored.id), content(&first, &owner));
}

#[test]
fn a_profile_without_content_travels_too() {
    let (first, second) = (TempDb::new("empty"), TempDb::new("empty-target"));
    let source = Store::open(first.path()).unwrap();
    let owner = profiles::create(&source, details("Neuf")).unwrap().id;
    let export = exported(&source, &owner);
    let target = Store::open(second.path()).unwrap();
    let restored = backup::restore(&target, &export.bytes, OnDuplicate::Refuse).unwrap();
    assert_eq!(content(&second, &restored.id), content(&first, &owner));
}

#[test]
fn a_text_too_long_to_be_read_back_is_not_exported() {
    let db = TempDb::new("long");
    let store = Store::open(db.path()).unwrap();
    let owner = profiles::create(&store, details(&"x".repeat(2 << 20)))
        .unwrap()
        .id;
    let refused = backup::export(&store, &owner, J0);
    assert!(matches!(refused, Err(Error::Refused(Refusal::TooLarge))));
}

#[test]
fn files_are_never_replaced_nor_followed() {
    let db = TempDb::new("files");
    let store = Store::open(db.path()).unwrap();
    let owner = profiles::create(&store, details("Élève")).unwrap().id;
    let export = exported(&store, &owner);
    let folder = db.path().parent().unwrap().to_owned();
    let existing = folder.join("notes.txt");
    std::fs::write(&existing, "gardé").unwrap();
    let replaced = backup::write::<()>(&export, &existing);
    assert!(matches!(replaced, Err(Error::File(_))));
    assert_eq!(std::fs::read_to_string(&existing).unwrap(), "gardé");
    assert!(matches!(backup::read::<()>(&folder), Err(Error::File(_))));
    let big = folder.join("grosse.memora");
    let file = std::fs::File::create(&big).unwrap();
    file.set_len(MAX_BYTES as u64 + 1).unwrap();
    assert!(matches!(
        backup::read::<()>(&big),
        Err(Error::Refused(Refusal::TooLarge))
    ));

    #[cfg(unix)]
    {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let link = folder.join("lien.memora");
        symlink(&existing, &link).unwrap();
        assert!(matches!(backup::read::<()>(&link), Err(Error::File(_))));
        let dangling = folder.join("pendant.memora");
        symlink(folder.join("ailleurs"), &dangling).unwrap();
        let followed = backup::write::<()>(&export, &dangling);
        assert!(matches!(followed, Err(Error::File(_))));
        assert!(!folder.join("ailleurs").exists());
        let private = folder.join("privee.memora");
        backup::write::<()>(&export, &private).unwrap();
        let mode = std::fs::metadata(&private).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}

/// Archives écrites par le premier schéma, par celui des fiches en blocs, par celui
/// des préparations et par celui des rappels, que toute version suivante doit savoir
/// restaurer. Données fictives.
#[test]
fn an_archive_of_an_earlier_schema_is_still_restored() {
    still_restored(15, include_bytes!("data/schema-15.memora"));
    still_restored(16, include_bytes!("data/schema-16.memora"));
    still_restored(17, include_bytes!("data/schema-17.memora"));
    still_restored(18, include_bytes!("data/schema-18.memora"));
}

fn still_restored(schema: i64, bytes: &[u8]) {
    let db = TempDb::new("earlier-schema");
    let store = Store::open(db.path()).unwrap();
    assert_eq!(Archive::decode(bytes).map(|a| a.schema), Ok(schema));
    let restored = backup::restore(&store, bytes, OnDuplicate::Refuse).unwrap();
    assert_eq!(restored.name, "Élève");

    // Dates, scores et liens : chaque colonne de la référence revient à
    // l'identique. Les colonnes ajoutées depuis ne sont pas comparées.
    let reference = Archive::decode(bytes).unwrap();
    let again = Archive::decode(&exported(&store, &restored.id).bytes).unwrap();
    for old in &reference.tables {
        let new = again.tables.iter().find(|t| t.name == old.name).unwrap();
        assert_eq!(new.rows.len(), old.rows.len(), "{}", old.name);
        for (at, column) in old.columns.iter().enumerate() {
            let same = new.columns.iter().position(|c| c == column).unwrap();
            for (old_row, new_row) in old.rows.iter().zip(&new.rows) {
                assert!(old_row[at] == new_row[same], "{}.{column}", old.name);
            }
        }
    }
}

#[test]
#[ignore = "écrit la référence, une seule fois par schéma"]
fn write_reference_archive() {
    let db = TempDb::new("reference");
    let store = Store::open(db.path()).unwrap();
    let owner = pupil(&store, "Élève");
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/schema-18.memora.new");
    backup::write::<()>(&exported(&store, &owner), &path).unwrap();
}

/// Une archive retouchée ne fait accepter aucune rédaction qui ne se rouvrirait
/// pas, quand bien même chaque élément cité est valable pris une fois.
#[test]
fn a_revision_that_would_not_reopen_is_refused() {
    let db = TempDb::new("backup-repeated");
    let store = Store::open(db.path()).unwrap();
    let owner = pupil(&store, "Élève");
    let export = exported(&store, &owner);
    let target = TempDb::new("backup-repeated-to");
    let other = Store::open(target.path()).unwrap();
    let before = dump(&target);

    // La dernière rédaction de la fiche en blocs : un bloc inconnu et deux images.
    let rewrite = |blocks: String, kept: Option<String>| {
        forged(&export, |archive| {
            let table = archive
                .tables
                .iter()
                .find(|t| t.name == "support_versions")
                .unwrap();
            let row = table.rows.len() - 1;
            let document = format!(
                r#"{{"format":"memora.fiche","version":1,"title":"Fiche en blocs","blocks":[{blocks}]}}"#
            );
            set(archive, "support_versions", row, "blocks", text(&document));
            if let Some(kept) = &kept {
                set(archive, "support_parts", 0, "data", text(kept));
            }
        })
    };
    let repeated = |count: usize| vec![r#"{"part":1}"#; count].join(",");
    let schema = r#"{"type":"schema","v":1,"image":2,"alt":"a","caption":""}"#;
    let spans = vec![r#"{"t":"x"}"#; 3000].join(",");
    let long = format!(r#"{{"type":"text","v":1,"text":[{spans}]}}"#);
    let large = format!(r#"{{"type":"x","v":1,"d":"{}"}}"#, "a".repeat(900 * 1024));
    let titled = r#"{"type":"heading","v":1,"level":9,"text":[{"t":"x"}]}"#;
    for (index, bytes) in [
        rewrite(repeated(13), Some(schema.into())),
        rewrite(repeated(2), Some(long)),
        rewrite(repeated(20), Some(large)),
        rewrite(titled.into(), None),
        rewrite(repeated(1), Some(titled.into())),
    ]
    .iter()
    .enumerate()
    {
        assert_eq!(refusal(&other, bytes), Refusal::Inconsistent, "{index}");
    }
    assert_eq!(dump(&target), before);
    // Deux blocs inconnus identiques partagent un numéro : la citation répétée
    // reste admise.
    let twice = rewrite(repeated(2), None);
    assert!(backup::restore(&other, &twice, OnDuplicate::Refuse).is_ok());
}
