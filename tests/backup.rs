//! Sauvegarde et transfert sans compte (MJ-BACKUP-001). Données fictives seulement.
mod common;
#[path = "common/pictures.rs"]
mod pictures;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use chrono::{NaiveDate, Weekday};
use common::TempDb;
use memora::{
    domain::{
        backup::{
            Archive, Cell, Item, OnDuplicate, PictureWeight, Pictures, Preview, Refusal, Summary,
        },
        capacity::{Capacity, Limit},
        course::{ChapterDetails, CourseDetails, NotionDetails},
        cycle::{CycleId, Target},
        cycle_line::{Line, Outcome as Done, Sitting, Ticked},
        document::{Change as PageChange, DocumentId, NewPage, PageEdit, Zone},
        engine::Score,
        envelope::{NewPassphrase, Passphrase},
        exam::{ExamDetails, ExamKind, Outcome, Scale},
        new_course::{ChapterChoice, NewCourse, RequestKey},
        preferences::{CardSize, Preferences, Theme},
        profile::{ProfileDetails, ProfileId, ProfileSummary},
        program::{LyceeGrade, Program},
        redistribution::Origin,
        reminder::{Kind as ReminderKind, Setting},
        school_import::{Choices, SchoolId, SlotChoice},
        sheet::{Block, Figure, MAX_DOCUMENT_BYTES, MAX_IMAGE_BYTES, MAX_PICTURES, Picture, Sheet},
        subject::{PALETTE, SubjectDetails},
        support::{Answer, Content, Draft, Filter, Kind, Segment, Support, SupportId},
        sync::Dispute,
        timetable::{Change, ClockTime, Hours, SlotDetails, WeekLetter},
    },
    school::{self, FakeSource, Reading},
    storage::{Store, StoreError},
    usecases::{
        backup::{self, Error, Locked, Recognized, Unlocked},
        capacity, courses, disputes, documents, engine, exams, new_course, preparations, profiles,
        redistribution, reminders, reschedule, review,
        school_import::{self, Import},
        sheets::{self, Opened},
        subjects, supports, timetable,
    },
};
use rusqlite::{Connection, types::Value};
use std::{
    io::{Cursor, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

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
    school(store, &owner);
    owner
}

/// Un cours, une note et un créneau saisi suivi, venus d'un import fictif.
fn school(store: &Store, owner: &ProfileId) -> SchoolId {
    let id = school_import::declare_consent(store, owner, None, J0)
        .unwrap()
        .id;
    school_import::connected(store, owner, &id).unwrap();
    let wait = std::time::Duration::from_secs(60);
    school_import::postpone(store, owner, &id, wait, 0).unwrap();
    let lesson = |day: &str, start: &str, end: &str| school::Lesson {
        external_id: format!("{day}T{start}|mathematiques"),
        subject_id: Some("mathematiques".into()),
        date: day.into(),
        start: start.into(),
        end: end.into(),
        place: Some("Salle fictive".into()),
        cancelled: Some(false),
    };
    let source = FakeSource {
        subjects: Ok(Reading::Available(vec![school::Subject {
            external_id: "mathematiques".into(),
            label: "MATHEMATIQUES".into(),
        }])),
        lessons: Ok(Reading::Available(vec![
            lesson("2026-12-22", "10:00", "11:00"),
            lesson("2027-01-04", "08:00", "08:55"),
        ])),
        grades: Ok(Reading::Available(vec![school::Grade {
            external_id: "2026-11-02|mathematiques|0".into(),
            subject_id: Some("mathematiques".into()),
            date: "2026-11-02".into(),
            mark: school::Mark::Points {
                value: 13.5,
                out_of: 20.0,
            },
            coefficient: Some(1.0),
            bonus: false,
            optional: false,
        }])),
        ..FakeSource::demo()
    };
    let batch = school_import::fetch(&source, date("2026-12-21")).unwrap();
    let typed = timetable::slots(store, owner).unwrap()[0].id.clone();
    let choices = Choices {
        slots: [(typed, SlotChoice::Follow)].into(),
        ..Choices::default()
    };
    let done = school_import::import(store, owner, &id, &batch, &choices, J0).unwrap();
    assert!(
        matches!(&done, Import::Done(r) if r.lessons_added == 1 && r.lessons_linked == 1
            && r.grades_added == 1),
        "{done:?}"
    );
    id
}

/// Les correspondances suivent le profil, pas l'accord ni la connexion.
#[test]
fn a_restored_profile_is_disconnected_and_imports_without_a_duplicate() {
    let db = TempDb::new("backup-school");
    let store = Store::open(db.path()).unwrap();
    let owner = pupil(&store, "Élève");
    let export = exported(&store, &owner);
    let archive = Archive::decode(&export.bytes).unwrap();
    let schools = archive.tables.iter().find(|t| t.name == "schools").unwrap();
    for column in ["consent_utc", "connected", "retry_utc"] {
        assert!(!schools.columns.iter().any(|c| c == column), "{column}");
    }
    let target = TempDb::new("backup-school-to");
    let other = Store::open(target.path()).unwrap();
    let restored = restore(&other, &export.bytes, OnDuplicate::Refuse)
        .unwrap()
        .id;
    let known = school_import::schools(&other, &restored).unwrap();
    assert_eq!(known.len(), 1);
    assert_eq!((known[0].connected, known[0].consent_utc), (false, None));
    assert_eq!(known[0].last_success_utc, Some(J0));
    assert_eq!(school_import::waiting(&other, 0), Ok(None));

    // Le même lot, une fois reconnecté, n'ajoute rien.
    let id = &known[0].id;
    school_import::declare_consent(&other, &restored, Some(id), J0).unwrap();
    school_import::connected(&other, &restored, id).unwrap();
    let day = date("2026-12-21");
    let before = exams::agenda(&other, &restored, day - chrono::Days::new(60), day).unwrap();
    assert_eq!(
        before
            .iter()
            .filter(|e| e.details.chapters.is_empty())
            .count(),
        1
    );
    let grade = school::Grade {
        external_id: "2026-11-02|mathematiques|0".into(),
        subject_id: Some("mathematiques".into()),
        date: "2026-11-02".into(),
        mark: school::Mark::Points {
            value: 13.5,
            out_of: 20.0,
        },
        coefficient: Some(1.0),
        bonus: false,
        optional: false,
    };
    let source = FakeSource {
        subjects: Ok(Reading::Available(vec![school::Subject {
            external_id: "mathematiques".into(),
            label: "MATHEMATIQUES".into(),
        }])),
        lessons: Ok(Reading::Available(vec![])),
        grades: Ok(Reading::Available(vec![grade])),
        ..FakeSource::demo()
    };
    let batch = school_import::fetch(&source, day).unwrap();
    let done = school_import::import(&other, &restored, id, &batch, &Choices::default(), J0);
    assert_eq!(done, Ok(Import::Done(Default::default())));
}

/// Début d'un PNG d'un pixel, avec `pixels` octets de données.
fn png(pixels: u8) -> Vec<u8> {
    png_of(&vec![7; usize::from(pixels)])
}

fn png_of(data: &[u8]) -> Vec<u8> {
    let chunk = |name: &[u8], data: &[u8]| {
        let mut chunk = u32::try_from(data.len()).unwrap().to_be_bytes().to_vec();
        chunk.extend_from_slice(name);
        chunk.extend_from_slice(data);
        chunk.extend_from_slice(&[0; 4]);
        chunk
    };
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    png.extend(chunk(b"IHDR", &[0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0]));
    png.extend(chunk(b"IDAT", data));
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
        inspect(&other, &export.bytes).unwrap().summary,
        export.summary
    );
    let restored = restore(&other, &export.bytes, OnDuplicate::Refuse)
        .unwrap()
        .id;
    let sheets = sheets_of(&other, &restored);
    assert_eq!(sheets, sheets_of(&store, &owner));
    let blocks = &sheets[1];
    assert_eq!(blocks.1.len(), 3);
    assert!(blocks.2.contains(NEWER));
    assert_eq!(content(&to, &restored), content(&from, &owner));

    // Restaurée à côté d'elle-même, la copie reçoit ses propres identifiants.
    let copy = restore(&store, &export.bytes, OnDuplicate::KeepBoth)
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
    inspect(&store, &export.bytes).unwrap();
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

/// Lignes d'un profil, sans son identifiant, qui seul change à la restauration. Le
/// profil actif, le rattachement à un compte, la synchronisation (`tests/account.rs`,
/// `tests/sync.rs`), l'analyse des documents, les brouillons de cours et de supports, les
/// copies corrigées et les sujets blancs restent sur l'appareil.
fn content(db: &TempDb, owner: &ProfileId) -> Vec<(String, Vec<Vec<Value>>)> {
    let owner = Value::Text(owner.as_str().to_owned());
    dump(db)
        .into_iter()
        .filter(|(table, _)| {
            let kept = [
                "active_profile",
                "account_links",
                "settled_lines",
                "course_drafts",
                "profile_removals",
                "orphan_erasures",
            ];
            !kept.contains(&table.as_str())
                && !table.starts_with("sync_")
                && !table.starts_with("extraction")
                && !table.starts_with("cop")
                && !table.starts_with("mock_")
                && !table.starts_with("format_")
                && !table.starts_with("support_draft")
        })
        .map(|(table, rows)| {
            let rows = rows
                .into_iter()
                .filter(|row| row.contains(&owner))
                .map(|row| row.into_iter().filter(|v| *v != owner))
                // Accord, connexion et attente restent à l'appareil.
                .map(|row| match table.as_str() {
                    "schools" => row.take(4).collect(),
                    _ => row.collect(),
                })
                .collect();
            (table, rows)
        })
        .collect()
}

/// Archive écrite puis relue en entier, pour l'examiner et la modifier.
struct Export {
    summary: Summary,
    bytes: Vec<u8>,
}

/// Fichier neuf à côté de la base d'un essai, retiré avec elle.
fn fresh(db: &TempDb) -> PathBuf {
    static NUMBER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let number = NUMBER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    db.path().with_file_name(format!("{number}.memora"))
}

fn export_with(store: &Store, owner: &ProfileId, pictures: Pictures) -> Export {
    let folder = TempDb::new("export-file");
    let file = fresh(&folder);
    let summary = backup::export(store, owner, J0, pictures, &file).unwrap();
    Export {
        summary,
        bytes: std::fs::read(&file).unwrap(),
    }
}

fn exported(store: &Store, owner: &ProfileId) -> Export {
    export_with(store, owner, Pictures::Included)
}

fn inspect(store: &Store, bytes: &[u8]) -> Result<Preview, Error<StoreError>> {
    backup::inspect(store, &mut Cursor::new(bytes))
}

fn restore(
    store: &Store,
    bytes: &[u8],
    duplicates: OnDuplicate,
) -> Result<ProfileSummary, Error<StoreError>> {
    backup::restore(store, &mut Cursor::new(bytes), duplicates)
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
    let inspected = inspect(store, bytes);
    let Err(Error::Refused(seen)) = inspected else {
        panic!("archive acceptée à l'examen");
    };
    for choice in [OnDuplicate::Refuse, OnDuplicate::KeepBoth] {
        let Err(Error::Refused(cause)) = restore(store, bytes, choice) else {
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
    disputed(&first, &owner);
    with_document(&source, &owner);
    let original = content(&first, &owner);
    for (table, rows) in &original {
        assert!(!rows.is_empty(), "{table} absente du jeu d'essai");
    }

    let export = export_with(&source, &owner, Pictures::WithDocuments);
    assert_eq!(export.summary.profile_name, "Élève");
    assert_eq!(
        (export.summary.results, export.summary.supports),
        (3, 4),
        "{:?}",
        export.summary
    );
    let file = usb.path().with_file_name(export.summary.file_name());
    backup::export(&source, &owner, J0, Pictures::WithDocuments, &file).unwrap();

    let target = Store::open(second.path()).unwrap();
    let bytes = std::fs::read(&file).unwrap();
    assert!(bytes == export.bytes);
    let mut opened = backup::open::<()>(&file).unwrap();
    let from_file = backup::inspect(&target, &mut opened).unwrap();
    assert_eq!(from_file.summary, export.summary);
    let preview = inspect(&target, &bytes).unwrap();
    assert_eq!(preview.summary, export.summary);
    assert_eq!(preview.duplicates, []);
    let restored = restore(&target, &bytes, OnDuplicate::Refuse).unwrap();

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
    let restored = restore(&target, &export.bytes, OnDuplicate::Refuse).unwrap();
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
    let restored = restore(&target, &export.bytes, OnDuplicate::Refuse).unwrap();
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
    let restored = restore(&target, &export.bytes, OnDuplicate::Refuse).unwrap();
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
    let again = restore(&other, &export.bytes, OnDuplicate::Refuse).unwrap();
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
        (b"a".to_vec(), Refusal::NotAnArchive),
        (flipped, Refusal::Corrupted),
        (bytes[..bytes.len() - 1].to_vec(), Refusal::Corrupted),
        (bytes[..bytes.len() / 2].to_vec(), Refusal::Corrupted),
        // Une ligne sans fin, et un fichier qui continue après la dernière table.
        (
            [b"MEMORA-ARCHIVE ".as_slice(), &[b'1'; 1000]].concat(),
            Refusal::TooLarge,
        ),
        ([bytes.as_slice(), b"[]\n"].concat(), Refusal::Corrupted),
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
    let failed = restore(&target, &export.bytes, OnDuplicate::Refuse);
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

    let preview = inspect(&store, &export.bytes).unwrap();
    let [duplicate] = &preview.duplicates[..] else {
        panic!("{preview:?}");
    };
    assert_eq!(duplicate.profile, owner);
    assert!(duplicate.same_name);
    assert!(duplicate.shared > 10);
    let refused = restore(&store, &export.bytes, OnDuplicate::Refuse);
    assert!(!format!("{refused:?}").contains("Élève"));
    assert!(matches!(refused, Err(Error::Duplicates(seen)) if *seen == preview));
    assert_eq!(dump(&db), before);

    // À côté : identifiants neufs, mêmes liens, et l'original intact.
    let kept = content(&db, &owner);
    let copy = restore(&store, &export.bytes, OnDuplicate::KeepBoth).unwrap();
    assert_ne!(copy.id, owner);
    assert_eq!(content(&db, &owner), kept);
    let again = exported(&store, &copy.id);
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
    let unknown = ProfileId::new("inconnu");
    let file = fresh(&db);
    let refused = backup::export(&store, &unknown, J0, Pictures::Included, &file);
    assert!(matches!(refused, Err(Error::NotFound)));
    assert!(!file.exists());
    let weight = backup::pictures(&store, &unknown);
    assert!(matches!(weight, Err(Error::NotFound)));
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
    let restored = restore(&target, &export.bytes, OnDuplicate::Refuse).unwrap();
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
    let restored = restore(&target, &export.bytes, OnDuplicate::Refuse).unwrap();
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
    let restored = restore(&target, &export.bytes, OnDuplicate::Refuse).unwrap();
    assert_eq!(content(&second, &restored.id), content(&first, &owner));
}

/// Bien au-delà de ce qui se saisit à la main, et sous la borne.
#[test]
fn a_very_long_text_is_exported_and_restored() {
    let (from, to) = (TempDb::new("long"), TempDb::new("long-target"));
    let store = Store::open(from.path()).unwrap();
    // Guillemets et retours à la ligne doublent dans l'archive.
    let long = "é\"\n".repeat(1 << 20);
    let owner = profiles::create(&store, details(&"x".repeat(2 << 20)))
        .unwrap()
        .id;
    let subject = SubjectDetails::new("Histoire", PALETTE[0]);
    let subject = subjects::create(&store, &owner, subject).unwrap().id;
    let card = Draft {
        subject_id: subject,
        deck_id: None,
        content: Content::Card {
            front: long.clone(),
            back: long,
        },
        links: vec![],
    };
    supports::create(&store, &owner, card).unwrap();

    let export = exported(&store, &owner);
    let other = Store::open(to.path()).unwrap();
    let restored = restore(&other, &export.bytes, OnDuplicate::Refuse)
        .unwrap()
        .id;
    assert_eq!(content(&to, &restored), content(&from, &owner));
}

/// Le refus vient ici de la relecture, une fois le fichier écrit.
#[test]
fn a_file_refused_once_written_is_removed() {
    let db = TempDb::new("unreadable");
    let store = Store::open(db.path()).unwrap();
    let owner = profiles::create(&store, details("Élève")).unwrap().id;
    Connection::open(db.path())
        .unwrap()
        .execute("UPDATE profiles SET time_zone = 'Ailleurs'", [])
        .unwrap();
    let file = fresh(&db);
    let refused = backup::export(&store, &owner, J0, Pictures::Included, &file);
    assert!(matches!(
        refused,
        Err(Error::Refused(Refusal::Inconsistent))
    ));
    assert!(!file.exists());
}

/// Un texte au-delà de la borne est refusé en nommant ce qui le porte, sans rien
/// modifier.
#[test]
fn a_text_over_the_bound_names_what_to_shorten() {
    let db = TempDb::new("over");
    let store = Store::open(db.path()).unwrap();
    let owner = profiles::create(&store, details("Élève")).unwrap().id;
    let subject = SubjectDetails::new("Histoire", PALETTE[0]);
    let subject = subjects::create(&store, &owner, subject).unwrap().id;
    let card = Draft {
        subject_id: subject,
        deck_id: None,
        content: Content::Card {
            front: "La Révolution".into(),
            back: "x".repeat(17 << 20),
        },
        links: vec![],
    };
    let card = supports::create(&store, &owner, card).unwrap();
    // Corriger la carte ne suffit pas : l'ancienne rédaction reste.
    let shorter = Content::Card {
        front: "La Révolution".into(),
        back: "1789".into(),
    };
    let card = supports::edit(&store, &owner, &card.id, card.version, shorter).unwrap();
    let before = dump(&db);
    let file = fresh(&db);
    let write = || backup::export(&store, &owner, J0, Pictures::Included, &file);
    let Err(Error::TooLong(found)) = write() else {
        panic!("exporté");
    };
    assert_eq!((found.item, &*found.label), (Item::Card, "La Révolution"));
    assert_eq!(
        found.to_string(),
        "un texte trop long empêche la sauvegarde dans la carte « La Révolution » : \
         recopiez-la en plus court, puis supprimez-la"
    );
    assert!(!format!("{found:?}").contains("Révolution"));
    assert!(!file.exists());
    assert_eq!(dump(&db), before);
    supports::delete(&store, &owner, &card.id, card.version).unwrap();
    write().unwrap();
}

#[test]
fn files_are_never_replaced_nor_followed() {
    let db = TempDb::new("files");
    let store = Store::open(db.path()).unwrap();
    let owner = profiles::create(&store, details("Élève")).unwrap().id;
    let folder = db.path().parent().unwrap().to_owned();
    let existing = folder.join("notes.txt");
    std::fs::write(&existing, "gardé").unwrap();
    let write = |path: &Path| backup::export(&store, &owner, J0, Pictures::Included, path);
    assert!(matches!(write(&existing), Err(Error::File(_))));
    assert_eq!(std::fs::read_to_string(&existing).unwrap(), "gardé");
    assert!(matches!(backup::open::<()>(&folder), Err(Error::File(_))));

    #[cfg(unix)]
    {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let link = folder.join("lien.memora");
        symlink(&existing, &link).unwrap();
        assert!(matches!(backup::open::<()>(&link), Err(Error::File(_))));
        let dangling = folder.join("pendant.memora");
        symlink(folder.join("ailleurs"), &dangling).unwrap();
        assert!(matches!(write(&dangling), Err(Error::File(_))));
        assert!(!folder.join("ailleurs").exists());
        let private = folder.join("privee.memora");
        write(&private).unwrap();
        let mode = std::fs::metadata(&private).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}

/// Le dernier J de l'élève a aussi été terminé ailleurs, avec 40 % (#44). Son cycle en
/// reprend un plus ancien.
fn disputed(db: &TempDb, owner: &ProfileId) -> CycleId {
    let db = Connection::open(db.path()).unwrap();
    let id = |sql: &str| -> String {
        let id = db.query_row(sql, [owner.as_str()], |r| r.get(0));
        id.unwrap()
    };
    let cycle = id("SELECT cycle_id FROM cycle_results WHERE profile_id = ? LIMIT 1");
    let notion = id("SELECT notion_id FROM review_items WHERE profile_id = ? LIMIT 1");
    for sql in [
        "INSERT INTO cycles(id, profile_id, chapter_id, course_id, notion_id, start_day, state)
         SELECT ?2, profile_id, chapter_id, course_id, notion_id, '2026-09-01', 'archived'
         FROM cycles WHERE id = ?1",
        "INSERT INTO cycle_links(profile_id, cycle_id, previous_id)
         SELECT profile_id, id, ?2 FROM cycles WHERE id = ?1",
    ] {
        assert_eq!(db.execute(sql, [&cycle, &"0d".repeat(16)]).unwrap(), 1);
    }
    let mut results = db
        .prepare(
            "SELECT id, cycle_version, day, rule_version, step, threshold, due_day
             FROM cycle_results WHERE cycle_id = ? ORDER BY cycle_version",
        )
        .unwrap();
    let results = results.query_map([&cycle], |r| {
        Ok(Done {
            id: r.get(0)?,
            cycle_version: r.get(1)?,
            created_utc: J0,
            day: r.get(2)?,
            rule_version: r.get(3)?,
            step: r.get(4)?,
            threshold: r.get(5)?,
            score: 100,
            due_day: r.get(6)?,
            adjustment: None,
        })
    });
    let mut outcomes: Vec<_> = results.unwrap().map(Result::unwrap).collect();
    let last = outcomes.last_mut().unwrap();
    (last.id, last.score) = ("0f".repeat(16), 40);
    let sitting = Sitting {
        id: "0e".repeat(16),
        cycle_version: last.cycle_version,
        version: 3,
        created_utc: J0,
        score: Some(40),
        reason: Some("below_threshold".into()),
        next_step: Some(last.step),
        next_lost: None,
        next_due: Some("2026-12-26".into()),
        items: vec![Ticked {
            notion_id: notion,
            position: 0,
            title: "Récurrence".into(),
            checked: 1,
        }],
    };
    let line = Line {
        start_day: "2026-12-21".into(),
        state: "active".into(),
        version: last.cycle_version + 1,
        rule_version: last.rule_version,
        step: last.step,
        lost_step: None,
        due_day: Some("2026-12-26".into()),
        shifts: Vec::new(),
        sittings: vec![sitting],
        outcomes,
    };
    db.execute(
        "INSERT INTO cycle_disputes(id, profile_id, cycle_id, content) VALUES (?, ?, ?, ?)",
        [
            "0f".repeat(16),
            owner.as_str().into(),
            cycle.clone(),
            serde_json::to_string(&line).unwrap(),
        ],
    )
    .unwrap();
    CycleId::new(cycle)
}

/// Résultats encore à départager : ils se restaurent, et le choix reste possible.
#[test]
fn results_awaiting_a_choice_travel_with_the_profile() {
    let db = TempDb::new("backup-dispute");
    let store = Store::open(db.path()).unwrap();
    let owner = pupil(&store, "Élève");
    let cycle = disputed(&db, &owner);
    let shown = disputes::list(&store, &owner).unwrap();
    let scores = |of: &Dispute| {
        of.choices
            .iter()
            .map(|c| c.attempt.score.percent())
            .collect()
    };
    let both: Vec<u8> = scores(&shown[0]);
    assert_eq!((shown.len(), both), (1, vec![100, 40]));
    let export = exported(&store, &owner);

    let target = TempDb::new("backup-dispute-to");
    let other = Store::open(target.path()).unwrap();
    let restored = restore(&other, &export.bytes, OnDuplicate::Refuse)
        .unwrap()
        .id;
    assert_eq!(disputes::list(&other, &restored).unwrap(), shown);
    // À côté de l'original, la copie a ses propres identifiants.
    let copy = restore(&store, &export.bytes, OnDuplicate::KeepBoth)
        .unwrap()
        .id;
    let copied = disputes::list(&store, &copy).unwrap().remove(0);
    assert!(copied.cycle != cycle && copied.choices[1].id != shown[0].choices[1].id);
    let choice = &copied.choices[1].id;
    disputes::choose(&store, &copy, &copied.cycle, copied.version, choice).unwrap();
    assert!(disputes::list(&store, &copy).unwrap().is_empty());
    assert_eq!(disputes::list(&store, &owner).unwrap(), shown);

    // Une suite que l'application ne saurait pas rouvrir est refusée.
    let archive = Archive::decode(&export.bytes).unwrap();
    let table = archive.tables.iter().find(|t| t.name == "cycle_disputes");
    let Cell::Text(line) = &table.unwrap().rows[0][2] else {
        panic!("contenu attendu");
    };
    for (from, to) in [
        ("\"score\":40", "\"score\":140"),
        ("2026-12-26", "2026-13-26"),
        ("\"state\":\"active\"", "\"state\":\"zz\""),
        ("\"start_day\"", "\"autre\""),
        ("below_threshold", "zz"),
        ("\"checked\":1", "\"checked\":7"),
    ] {
        assert!(line.contains(from), "{from}");
        let changed = line.replace(from, to);
        let bytes = forged(&export, |a| {
            set(a, "cycle_disputes", 0, "content", text(&changed));
        });
        assert_eq!(refusal(&other, &bytes), Refusal::Inconsistent, "{from}");
    }
}

/// Archives écrites par le premier schéma, par celui des fiches en blocs, par celui
/// des préparations, par ceux des rappels, du rattachement, des documents, de l'import
/// scolaire, de la synchronisation, des copies corrigées, des sujets blancs, des supports
/// assistés, du format par enseignant et de la suppression d'un profil, que toute version suivante doit savoir restaurer.
/// Données fictives.
#[test]
fn an_archive_of_an_earlier_schema_is_still_restored() {
    still_restored(15, include_bytes!("data/schema-15.memora"));
    still_restored(16, include_bytes!("data/schema-16.memora"));
    still_restored(17, include_bytes!("data/schema-17.memora"));
    still_restored(18, include_bytes!("data/schema-18.memora"));
    still_restored(19, include_bytes!("data/schema-19.memora"));
    still_restored(20, include_bytes!("data/schema-20.memora"));
    still_restored(21, include_bytes!("data/schema-21.memora"));
    still_restored(22, include_bytes!("data/schema-22.memora"));
    still_restored(23, include_bytes!("data/schema-23.memora"));
    still_restored(24, include_bytes!("data/schema-24.memora"));
    still_restored(25, include_bytes!("data/schema-25.memora"));
    still_restored(26, include_bytes!("data/schema-26.memora"));
    still_restored(27, include_bytes!("data/schema-27.memora"));
    still_restored(28, include_bytes!("data/schema-28.memora"));
}

fn still_restored(schema: i64, bytes: &[u8]) {
    let db = TempDb::new("earlier-schema");
    let store = Store::open(db.path()).unwrap();
    assert_eq!(Archive::decode(bytes).map(|a| a.schema), Ok(schema));
    let restored = restore(&store, bytes, OnDuplicate::Refuse).unwrap();
    assert_eq!(restored.name, "Élève");

    // Dates, scores et liens : chaque colonne de la référence revient à
    // l'identique. Les colonnes ajoutées depuis ne sont pas comparées.
    let reference = Archive::decode(bytes).unwrap();
    let again = export_with(&store, &restored.id, Pictures::WithDocuments);
    let again = Archive::decode(&again.bytes).unwrap();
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
    disputed(&db, &owner);
    with_document(&store, &owner);
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/schema-28.memora.new");
    backup::export(&store, &owner, J0, Pictures::WithDocuments, &path).unwrap();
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
        // Plus de blocs qu'une fiche n'en a, puis un document valable mais plus long
        // que ce que l'application écrit.
        rewrite(vec![r#"{"type":"x","v":1}"#; 501].join(","), None),
        rewrite(" ".repeat(MAX_DOCUMENT_BYTES) + &repeated(1), None),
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
    assert!(restore(&other, &twice, OnDuplicate::Refuse).is_ok());
}

fn figure(picture: Vec<u8>) -> Block {
    Block::Illustration(Figure {
        picture: Picture::new(&picture).unwrap(),
        alt: "Photo du tableau".into(),
        caption: "Cours du lundi".into(),
    })
}

fn pictures_of(sheet: &Sheet) -> Vec<&Picture> {
    sheet
        .blocks
        .iter()
        .filter_map(|block| match block {
            Block::Illustration(figure) | Block::Schema(figure) => Some(&figure.picture),
            _ => None,
        })
        .collect()
}

/// La fiche en blocs du profil d'essai, telle qu'elle est aujourd'hui.
fn blocks_sheet(store: &Store, owner: &ProfileId) -> (SupportId, Opened) {
    let library = supports::library(store, owner, Kind::Sheet, &Filter::default()).unwrap();
    let id = library[1].id.clone();
    let opened = sheets::open(store, owner, &id).unwrap();
    (id, opened)
}

#[test]
fn without_pictures_the_sheets_show_them_as_absent_and_stay_editable() {
    let (from, to) = (TempDb::new("omit"), TempDb::new("omit-target"));
    let store = Store::open(from.path()).unwrap();
    let owner = pupil(&store, "Élève");
    let before = dump(&from);

    let weight = backup::pictures(&store, &owner).unwrap();
    assert_eq!(weight.count, 2);
    let full = export_with(&store, &owner, Pictures::Included);
    assert_eq!(full.summary.pictures, weight);
    assert_eq!(full.summary.absent_pictures, 0);
    assert_eq!(full.summary.bytes, full.bytes.len() as u64);
    let light = export_with(&store, &owner, Pictures::Omitted);
    assert_eq!(light.summary.pictures, PictureWeight::default());
    assert_eq!(light.summary.absent_pictures, 2);
    // L'appareil garde tout.
    assert_eq!(dump(&from), before);

    let other = Store::open(to.path()).unwrap();
    assert_eq!(
        inspect(&other, &light.bytes).unwrap().summary,
        light.summary
    );
    let restored = restore(&other, &light.bytes, OnDuplicate::Refuse)
        .unwrap()
        .id;
    let (id, mut opened) = blocks_sheet(&other, &restored);
    let pictures = pictures_of(&opened.sheet);
    assert_eq!(pictures.len(), 2);
    assert!(pictures.iter().all(|picture| picture.is_absent()));

    // Tout le reste est là : descriptions, légendes, bloc inconnu et rédactions.
    let (original, source) = blocks_sheet(&store, &owner);
    let words = |sheet: &Sheet| sheet.plain();
    assert_eq!(words(&opened.sheet), words(&source.sheet));
    assert_eq!(opened.sheet.blocks[0], source.sheet.blocks[0]);
    assert_eq!(
        supports::history(&other, &restored, &id).unwrap().len(),
        supports::history(&store, &owner, &original).unwrap().len()
    );

    // Rouvrir puis enregistrer sans rien changer n'ajoute pas de rédaction.
    let kept = sheets::save(&other, &restored, &id, opened.version, opened.sheet.clone()).unwrap();
    assert_eq!(kept.version, opened.version);

    // La fiche s'enregistre, se transfère, s'imprime et repart en sauvegarde.
    opened.sheet.title = "Fiche retrouvée".into();
    sheets::save(&other, &restored, &id, opened.version, opened.sheet.clone()).unwrap();
    assert_eq!(
        sheets::open(&other, &restored, &id).unwrap().sheet,
        opened.sheet
    );
    sheets::export(&other, &restored, &id).unwrap();
    sheets::print(&other, &restored, &id).unwrap();
    let again = exported(&other, &restored);
    assert_eq!(again.summary.absent_pictures, 2);
    assert_eq!(again.summary.pictures.count, 0);

    // Une photo reprise remplace la vignette.
    let version = sheets::open(&other, &restored, &id).unwrap().version;
    opened.sheet.blocks[1] = figure(png(9));
    sheets::save(&other, &restored, &id, version, opened.sheet).unwrap();
    let again = exported(&other, &restored);
    assert_eq!(again.summary.absent_pictures, 1);
    assert_eq!(again.summary.pictures.count, 1);
}

#[test]
fn a_picture_removed_from_a_sheet_stays_on_the_device_only() {
    let (from, to) = (TempDb::new("retired"), TempDb::new("retired-target"));
    let store = Store::open(from.path()).unwrap();
    let owner = pupil(&store, "Élève");
    let (id, mut opened) = blocks_sheet(&store, &owner);
    let old_version = opened.version;
    let removed = opened.sheet.blocks.remove(1);
    sheets::save(&store, &owner, &id, old_version, opened.sheet).unwrap();
    let before = dump(&from);

    assert_eq!(backup::pictures(&store, &owner).unwrap().count, 1);
    let export = exported(&store, &owner);
    assert_eq!(export.summary.pictures.count, 1);
    assert_eq!(export.summary.absent_pictures, 0);
    let Block::Schema(removed) = removed else {
        panic!("{removed:?}");
    };
    let carried = |bytes: &[u8]| {
        let archive = Archive::decode(bytes).unwrap();
        let parts = archive.tables.iter().find(|t| t.name == "support_parts");
        parts.unwrap().rows.clone()
    };
    // Le bloc inconnu et les deux images gardent leur numéro : la retirée n'est
    // plus qu'une vignette, bien plus courte que la suivante n'est longue.
    let parts = carried(&export.bytes);
    assert_eq!(parts.len(), 3);
    let original = Cell::Text(STANDARD.encode(removed.picture.bytes()));
    assert!(parts.iter().all(|row| row[2] != original));
    assert_eq!(dump(&from), before);
    let old = sheets::revision(&store, &owner, &id, old_version).unwrap();
    assert_eq!(pictures_of(&old.sheet)[0], &removed.picture);

    let other = Store::open(to.path()).unwrap();
    let restored = restore(&other, &export.bytes, OnDuplicate::Refuse)
        .unwrap()
        .id;
    let (copy, current) = blocks_sheet(&other, &restored);
    assert_eq!(current.sheet, blocks_sheet(&store, &owner).1.sheet);
    // L'ancienne rédaction reste lisible, son image retirée signalée absente.
    let old = sheets::revision(&other, &restored, &copy, old_version).unwrap();
    let pictures = pictures_of(&old.sheet);
    assert!(pictures[0].is_absent());
    assert!(!pictures[1].is_absent());
}

/// Profil de `count` images distinctes, aussi grandes que l'application les admet.
fn voluminous(store: &Store, count: usize) -> ProfileId {
    let owner = profiles::create(store, details("Élève")).unwrap().id;
    let subject = SubjectDetails::new("Histoire", PALETTE[0]);
    let subject = subjects::create(store, &owner, subject).unwrap().id;
    let numbers: Vec<usize> = (0..count).collect();
    for group in numbers.chunks(MAX_PICTURES) {
        let blocks = group
            .iter()
            .map(|number| {
                let mut data = vec![7; MAX_IMAGE_BYTES - 100];
                data[..8].copy_from_slice(&(*number as u64).to_be_bytes());
                figure(png_of(&data))
            })
            .collect();
        let sheet = Sheet {
            title: "Fiche".into(),
            blocks,
        };
        sheets::create(store, &owner, &subject, sheet, &[]).unwrap();
    }
    owner
}

/// Exporte et restaure un profil de `count` images, en donnant les durées.
/// `compare` relit les deux bases en mémoire : hors des mesures.
fn round_trip(count: usize, compare: bool, encrypted: bool) {
    let (from, to) = (TempDb::new("heavy"), TempDb::new("heavy-target"));
    let store = Store::open(from.path()).unwrap();
    let owner = voluminous(&store, count);
    let other = Store::open(to.path()).unwrap();
    let file = fresh(&to);
    let mut start = std::time::Instant::now();
    let mut step = |name: &str| {
        println!("{name} : {:.1} s", start.elapsed().as_secs_f32());
        start = std::time::Instant::now();
    };

    let summary = if encrypted {
        backup::export_encrypted(&store, &owner, J0, Pictures::Included, &file, &chosen())
    } else {
        backup::export(&store, &owner, J0, Pictures::Included, &file)
    };
    let summary = summary.unwrap();
    step("export et relecture");
    assert_eq!(summary.pictures.count, count);
    assert_eq!(summary.supports, count.div_ceil(MAX_PICTURES));
    let written = std::fs::metadata(&file).unwrap().len();
    if encrypted {
        assert!(written > summary.bytes && written < summary.bytes + summary.bytes / 1000);
    } else {
        assert_eq!(written, summary.bytes);
    }
    // Plus que la limite d'une archive avant #42.
    assert!(summary.bytes > 64 * 1024 * 1024);
    println!("{} images, {} octets", count, summary.bytes);
    let mut opened: Box<dyn backup::Source> = if encrypted {
        Box::new(unlocked(&file))
    } else {
        Box::new(backup::open::<()>(&file).unwrap())
    };
    assert_eq!(
        backup::inspect(&other, &mut *opened).unwrap().summary,
        summary
    );
    step("examen");
    let restored = backup::restore(&other, &mut *opened, OnDuplicate::Refuse)
        .unwrap()
        .id;
    step("restauration");
    if compare {
        assert_eq!(content(&to, &restored), content(&from, &owner));
    }

    let light = fresh(&to);
    let summary = backup::export(&store, &owner, J0, Pictures::Omitted, &light).unwrap();
    step("export sans images");
    assert_eq!(summary.absent_pictures, count);
    assert!(summary.bytes < 1024 * 1024);
}

#[test]
fn a_profile_full_of_pictures_is_still_exported_and_restored() {
    round_trip(96, true, false);
}

#[test]
fn a_profile_full_of_pictures_travels_encrypted_too() {
    round_trip(96, true, true);
}

/// Mesures, à lancer en version optimisée, avec `/usr/bin/time -l` pour le pic de
/// mémoire : `MEMORA_IMAGES=500 cargo test --release --test backup -- --ignored
/// measure --nocapture`. `MEMORA_ENCRYPTED=1` mesure l'archive chiffrée.
#[test]
#[ignore = "mesure, sur plusieurs centaines de mébioctets"]
fn measure_a_voluminous_profile() {
    let count = std::env::var("MEMORA_IMAGES");
    let count = count.map_or(200, |count| count.parse().unwrap());
    round_trip(count, false, std::env::var("MEMORA_ENCRYPTED").is_ok());
}

/// Phrase fictive, aussi celle de `data/age-tool.memora`.
const PHRASE: &str = "été, douze cerises bleues";

fn chosen() -> NewPassphrase {
    NewPassphrase::new(PHRASE.into()).unwrap()
}

fn locked(file: &Path) -> Locked {
    let file = backup::open::<()>(file).unwrap();
    match backup::recognize::<()>(file).unwrap() {
        Recognized::Locked(locked) => locked,
        Recognized::Plain(_) => panic!("archive en clair"),
    }
}

fn unlocked(file: &Path) -> Unlocked {
    let phrase = Passphrase::new(PHRASE.into());
    let opened = locked(file).unlock::<()>(&phrase);
    opened.map_err(|(_, error)| error).unwrap()
}

fn sealed(store: &Store, owner: &ProfileId, folder: &TempDb) -> PathBuf {
    let file = fresh(folder);
    backup::export_encrypted(store, owner, J0, Pictures::Included, &file, &chosen()).unwrap();
    file
}

/// Un écran la passe d'un fil à l'autre entre l'examen et la restauration.
#[test]
fn an_opened_backup_can_change_thread() {
    fn movable<T: Send>() {}
    movable::<Locked>();
    movable::<Unlocked>();
    movable::<Passphrase>();
    movable::<NewPassphrase>();
}

#[test]
fn an_encrypted_backup_restores_the_same_as_a_plain_one() {
    let (first, second) = (TempDb::new("sealed"), TempDb::new("sealed-target"));
    let source = Store::open(first.path()).unwrap();
    let owner = pupil(&source, "Élève");
    let plain = exported(&source, &owner);
    let file = sealed(&source, &owner, &first);

    let bytes = std::fs::read(&file).unwrap();
    for clear in ["MEMORA", "Élève", "Enseignant", "profiles", PHRASE] {
        let found = bytes.windows(clear.len()).any(|w| w == clear.as_bytes());
        assert!(!found, "{clear}");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    // L'enveloppe ne change rien à l'archive : dates, scores, images et liens.
    let mut opened = unlocked(&file);
    let mut content_inside = Vec::new();
    opened.read_to_end(&mut content_inside).unwrap();
    assert!(content_inside == plain.bytes);

    let target = Store::open(second.path()).unwrap();
    let preview = backup::inspect(&target, &mut opened).unwrap();
    assert_eq!(preview.summary, plain.summary);
    // La phrase n'est pas redemandée entre l'examen et la restauration.
    let restored = backup::restore(&target, &mut opened, OnDuplicate::Refuse).unwrap();
    assert_eq!(content(&second, &restored.id), content(&first, &owner));
}

#[test]
fn a_wrong_passphrase_a_damaged_file_and_an_unknown_one_are_told_apart() {
    let (first, second) = (TempDb::new("sealed-bad"), TempDb::new("sealed-kept"));
    let source = Store::open(first.path()).unwrap();
    let owner = pupil(&source, "Élève");
    let file = sealed(&source, &owner, &first);
    let target = Store::open(second.path()).unwrap();
    pupil(&target, "Autre");
    let before = dump(&second);

    // Oublier de l'ouvrir ne la fait pas passer pour un fichier étranger.
    let bytes = std::fs::read(&file).unwrap();
    assert_eq!(refusal(&target, &bytes), Refusal::Locked);

    // Après une phrase fausse, le même fichier s'ouvre avec la bonne.
    let wrong = Passphrase::new("été, treize cerises bleues".into());
    let Err((again, error)) = locked(&file).unlock::<StoreError>(&wrong) else {
        panic!("ouverte avec une autre phrase");
    };
    assert!(matches!(error, Error::Refused(Refusal::WrongPassphrase)));
    let said = format!("{error} {error:?}");
    assert!(!said.contains("cerises"), "{said}");
    let mut opened = again
        .unlock::<()>(&Passphrase::new(PHRASE.into()))
        .map_err(|(_, error)| error)
        .unwrap();
    backup::inspect(&target, &mut opened).unwrap();

    let mut flipped = bytes.clone();
    flipped[bytes.len() / 2] ^= 1;
    let damaged = [
        flipped,
        bytes[..bytes.len() - 1].to_vec(),
        bytes[..bytes.len() / 2].to_vec(),
        [bytes.as_slice(), b"\n"].concat(),
    ];
    for bytes in damaged {
        let file = fresh(&first);
        std::fs::write(&file, bytes).unwrap();
        let mut opened = unlocked(&file);
        assert!(matches!(
            backup::inspect(&target, &mut opened),
            Err(Error::Refused(Refusal::Corrupted))
        ));
        assert!(matches!(
            backup::restore(&target, &mut opened, OnDuplicate::KeepBoth),
            Err(Error::Refused(Refusal::Corrupted))
        ));
    }
    for (bytes, expected) in [
        (&b"PK\x03\x04"[..], Refusal::NotAnArchive),
        (&[], Refusal::NotAnArchive),
        (&bytes[..100], Refusal::Corrupted),
    ] {
        let file = fresh(&first);
        std::fs::write(&file, bytes).unwrap();
        let file = backup::open::<()>(&file).unwrap();
        let Err(Error::Refused(cause)) = backup::recognize::<()>(file) else {
            panic!("reconnu");
        };
        assert_eq!(cause, expected);
    }
    assert_eq!(dump(&second), before);
}

#[test]
fn plain_backups_old_and_new_are_still_recognized() {
    let db = TempDb::new("recognized");
    let store = Store::open(db.path()).unwrap();
    let owner = profiles::create(&store, details("Nouveau")).unwrap().id;
    let recent = exported(&store, &owner).bytes;
    for bytes in [&include_bytes!("data/schema-15.memora")[..], &recent] {
        let file = fresh(&db);
        std::fs::write(&file, bytes).unwrap();
        let file = backup::open::<()>(&file).unwrap();
        let Recognized::Plain(mut file) = backup::recognize::<()>(file).unwrap() else {
            panic!("dite chiffrée");
        };
        backup::restore(&store, &mut file, OnDuplicate::KeepBoth).unwrap();
    }
}

/// `data/schema-18.memora`, chiffrée par l'outil `age` officiel (`age -p`), et non par
/// la bibliothèque de Memora.
#[test]
fn a_file_encrypted_by_the_age_tool_is_restored() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    let mut opened = unlocked(&folder.join("age-tool.memora"));
    let mut bytes = Vec::new();
    opened.read_to_end(&mut bytes).unwrap();
    assert!(bytes == include_bytes!("data/schema-18.memora"));
    let db = TempDb::new("age-tool");
    let store = Store::open(db.path()).unwrap();
    backup::restore(&store, &mut opened, OnDuplicate::Refuse).unwrap();
}

/// Pour l'autre sens, à la main : `MEMORA_OUT=<dossier vide>`, puis dans ce dossier
/// `age --decrypt chiffree.memora | cmp - claire.memora`, avec la phrase de l'essai.
#[test]
#[ignore = "écrit deux fichiers à comparer avec l'outil age"]
fn write_a_backup_for_the_age_tool() {
    let folder = PathBuf::from(std::env::var("MEMORA_OUT").unwrap());
    let db = TempDb::new("for-age-tool");
    let store = Store::open(db.path()).unwrap();
    let owner = pupil(&store, "Élève");
    let clear = folder.join("claire.memora");
    backup::export(&store, &owner, J0, Pictures::Included, &clear).unwrap();
    std::fs::rename(sealed(&store, &owner, &db), folder.join("chiffree.memora")).unwrap();
}

#[test]
fn a_refused_encrypted_export_leaves_no_file() {
    let db = TempDb::new("sealed-refused");
    let store = Store::open(db.path()).unwrap();
    let owner = profiles::create(&store, details("Élève")).unwrap().id;
    Connection::open(db.path())
        .unwrap()
        .execute("UPDATE profiles SET time_zone = 'Ailleurs'", [])
        .unwrap();
    let file = fresh(&db);
    let written =
        backup::export_encrypted(&store, &owner, J0, Pictures::Included, &file, &chosen());
    assert!(matches!(
        written,
        Err(Error::Refused(Refusal::Inconsistent))
    ));
    assert!(!file.exists());
}

/// Arrête net le programme une fois `left` octets lus.
struct Crash<R> {
    inner: R,
    left: usize,
    witness: PathBuf,
}

impl<R: Read> Read for Crash<R> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let count = self.inner.read(buffer)?;
        self.left = self.left.checked_sub(count).unwrap_or_else(|| {
            // Prouve que l'arrêt est bien celui-ci, et non une autre panne.
            std::fs::write(&self.witness, "").unwrap();
            std::process::abort();
        });
        Ok(count)
    }
}

impl<R: Seek> Seek for Crash<R> {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        self.inner.seek(to)
    }
}

/// La base provisoire est en clair : un arrêt brutal au milieu d'une restauration ne
/// doit en laisser aucun fichier. Le programme arrêté est ce même essai, relancé.
#[test]
fn a_crash_while_restoring_leaves_no_clear_file() {
    if let Ok(file) = std::env::var("MEMORA_CRASH") {
        let file = PathBuf::from(file);
        let store = Store::open(file.with_file_name("crash.sqlite")).unwrap();
        let mut opened = unlocked(&file);
        let size = opened.seek(SeekFrom::End(0)).unwrap() as usize;
        // Toute la vérification, puis presque tout le chargement.
        let mut crash = Crash {
            inner: opened,
            left: 2 * size - 200_000,
            witness: file.with_file_name("crashed"),
        };
        let _ = backup::restore(&store, &mut crash, OnDuplicate::Refuse);
        // Atteint seulement si l'arrêt n'a pas eu lieu.
        std::process::exit(0);
    }
    let db = TempDb::new("crash");
    let store = Store::open(db.path()).unwrap();
    // Bien plus que ce que SQLite garde en mémoire avant d'écrire.
    let owner = voluminous(&store, 24);
    let file = sealed(&store, &owner, &db);
    let temporary = db.path().with_file_name("tmp");
    std::fs::create_dir(&temporary).unwrap();
    let mut child = std::process::Command::new(std::env::current_exe().unwrap());
    child
        .args(["--exact", "a_crash_while_restoring_leaves_no_clear_file"])
        .env("MEMORA_CRASH", &file)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    for variable in ["SQLITE_TMPDIR", "TMPDIR", "TMP", "TEMP"] {
        child.env(variable, &temporary);
    }
    assert!(!child.status().unwrap().success());
    assert!(db.path().with_file_name("crashed").exists());
    let left: Vec<_> = std::fs::read_dir(&temporary).unwrap().collect();
    assert!(left.is_empty(), "{left:?}");
    let restored = Store::open(db.path().with_file_name("crash.sqlite")).unwrap();
    assert_eq!(profiles::Profiles::list(&restored).unwrap(), []);
}

/// Document de deux pages, l'une masquée, avec un texte de l'élève.
fn with_document(store: &Store, owner: &ProfileId) -> DocumentId {
    let pages = [1, 2].map(|shade| NewPage::new(&pictures::page(shade)).unwrap());
    let document = documents::create(store, owner, Some("ZZCOPIE"), &pages).unwrap();
    let zone = |x, y, w, h| Zone { x, y, w, h };
    let edit = PageEdit {
        crop: Some(zone(0, 0, 70, 50)),
        masks: vec![zone(1, 2, 30, 4)],
    };
    let page = document.pages[0].id.clone();
    let change = PageChange::Edit(page.clone(), edit);
    documents::change(store, owner, &document.id, document.version, change, J0).unwrap();
    let text = [(page, "ZZTEXTE".to_owned())];
    documents::write(store, owner, &document.id, 0, &text).unwrap();
    document.id
}

/// S2 : les documents ne partent que sur demande, avec leurs zones et leur texte.
#[test]
fn documents_leave_only_when_asked() {
    let (first, second) = (TempDb::new("documents-a"), TempDb::new("documents-b"));
    let store = Store::open(first.path()).unwrap();
    let owner = pupil(&store, "Élève");
    let nothing = backup::documents(&store, &owner).unwrap();
    assert_eq!(nothing, PictureWeight::default());
    let id = with_document(&store, &owner);
    let weight = backup::documents(&store, &owner).unwrap();
    assert!(weight.count == 1 && weight.bytes > 0);
    for pictures in [Pictures::Included, Pictures::Omitted] {
        let export = export_with(&store, &owner, pictures);
        assert_eq!(export.summary.documents, PictureWeight::default());
        let written = String::from_utf8(export.bytes).unwrap();
        for absent in ["ZZCOPIE", "ZZTEXTE", id.as_str()] {
            assert!(!written.contains(absent), "{absent}");
        }
    }
    // L'accord, les tâches et les brouillons restent sur l'appareil.
    Connection::open(first.path())
        .unwrap()
        .execute_batch(&format!(
            "INSERT INTO extraction_access(profile_id, since_utc, notice) VALUES ('{0}', 0, 1);
             INSERT INTO extractions(profile_id, request_key, document_id, purpose, analyst,
                 notice, digest, consented_utc, next_utc)
             VALUES ('{0}', 'ZZCLE', '{1}', 'transcribe', 'ZZSERVICE', 1, 'x', 0, 0);
             INSERT INTO course_drafts(profile_id, document_id, request_key, updated_utc,
                 document_version, content)
             VALUES ('{0}', '{1}', 'ZZBROUILLON', 0, 1, '{{}}');
             INSERT INTO subjects(id, profile_id, name, color, icon, coefficient)
             VALUES ('{2}', '{0}', 'Maths', '#000000', 'generic', 100);
             INSERT INTO chapters(id, profile_id, subject_id, title)
             VALUES ('{2}', '{0}', '{2}', 'Angles');
             INSERT INTO exams(id, profile_id, source, subject_id, kind, day, state)
             VALUES ('{2}', '{0}', 'manual', '{2}', 'test', '2026-12-21', 'planned');
             INSERT INTO exam_chapters VALUES ('{0}', '{2}', '{2}');
             INSERT INTO copies VALUES ('{0}', '{1}', '{2}', 'ZZRATTACHEMENT');
             INSERT INTO copy_questions(profile_id, document_id, origin, version,
                 document_version, content)
             VALUES ('{0}', '{1}', 'student', 1, 1, '[\"ZZQUESTION\"]');
             INSERT INTO format_examples VALUES ('{0}', '{1}', '{2}', 'ZZENSEIGNANT', 2026);
             INSERT INTO format_hints VALUES ('{0}', '{2}', 'ZZENSEIGNANT', 2026, '\"ZZINDICE\"');
             INSERT INTO mock_papers VALUES ('{0}', '{1}');
             INSERT INTO mock_exams(id, profile_id, subject_id, created_utc, plan, questions)
             VALUES ('{2}', '{0}', '{2}', 0, '\"ZZCOMMANDE\"', '\"ZZSUJET\"');
             INSERT INTO mock_copies VALUES ('{0}', '{1}', '{2}', 'ZZBLANC');
             INSERT INTO mock_gradings(profile_id, document_id, origin, version,
                 document_version, content)
             VALUES ('{0}', '{1}', 'student', 1, 1, '\"ZZPOINTS\"');
             INSERT INTO courses(id, profile_id, chapter_id, day)
             VALUES ('{2}', '{0}', '{2}', '2026-12-21');
             INSERT INTO support_drafts(id, profile_id, course_id, created_utc, updated_utc,
                 formats, notions)
             VALUES ('ZZSUPPORTS', '{0}', '{2}', 0, 0, '[]', '[]');
             INSERT INTO support_draft_excerpts
             VALUES ('{0}', 'ZZSUPPORTS', 0, '{1}', 'ZZPASSAGE');
             INSERT INTO support_draft_items(profile_id, draft_id, position, excerpt, quote,
                 content)
             VALUES ('{0}', 'ZZSUPPORTS', 0, 0, 'ZZEXTRAIT', 'ZZSUGGESTION')",
            owner.as_str(),
            id.as_str(),
            "f".repeat(32)
        ))
        .unwrap();
    let export = export_with(&store, &owner, Pictures::WithDocuments);
    assert_eq!(export.summary.documents, weight);
    let written = String::from_utf8(export.bytes.clone()).unwrap();
    assert!(!written.contains("ZZCLE") && !written.contains("ZZSERVICE"));
    for absent in [
        "ZZBROUILLON",
        "ZZRATTACHEMENT",
        "ZZQUESTION",
        "ZZINDICE",
        "ZZENSEIGNANT",
        "ZZCOMMANDE",
        "ZZSUJET",
        "ZZBLANC",
        "ZZPOINTS",
        "mock_",
        "format_",
        "ZZSUPPORTS",
        "ZZPASSAGE",
        "ZZEXTRAIT",
        "ZZSUGGESTION",
    ] {
        assert!(!written.contains(absent), "{absent}");
    }

    let elsewhere = Store::open(second.path()).unwrap();
    let restored = restore(&elsewhere, &export.bytes, OnDuplicate::Refuse).unwrap();
    let same = |store: &Store, owner: &ProfileId, id: &DocumentId| {
        let document = documents::open(store, owner, id).unwrap();
        let sent: Vec<_> = (document.pages.iter())
            .map(|page| documents::redacted(store, owner, id, &page.id).unwrap())
            .collect();
        (document, sent, documents::texts(store, owner, id).unwrap())
    };
    let here = same(&store, &owner, &id);
    assert_eq!(same(&elsewhere, &restored.id, &id), here);
    let on = memora::usecases::extractions::is_enabled(&elsewhere, &restored.id);
    assert_eq!(on, Ok(false));

    // À côté de l'original, la copie a ses propres identifiants.
    let copy = restore(&store, &export.bytes, OnDuplicate::KeepBoth).unwrap();
    let copied = documents::list(&store, &copy.id).unwrap().remove(0);
    assert_ne!(copied.id, id);
    let (_, sent, _) = same(&store, &copy.id, &copied.id);
    assert_eq!(sent, here.1);
}

#[test]
fn an_archive_with_a_damaged_document_is_refused() {
    let db = TempDb::new("documents-damaged");
    let store = Store::open(db.path()).unwrap();
    let owner = pupil(&store, "Élève");
    with_document(&store, &owner);
    let export = export_with(&store, &owner, Pictures::WithDocuments);
    let before = dump(&db);
    // En-tête correct, aucun pixel lisible.
    let undecodable = STANDARD.encode(png(9));
    let changes = [
        ("document_pages", "data", text(&undecodable)),
        ("document_pages", "data", text("pas une image")),
        ("document_pages", "width", Cell::Integer(81)),
        ("document_pages", "edit", text("{}")),
        (
            "document_pages",
            "edit",
            text(r#"{"crop":null,"masks":[[0,0,999,1]]}"#),
        ),
        ("document_passages", "certainty", text("exacte")),
        ("document_passages", "text", text(&"a".repeat(300_000))),
        ("document_texts", "document_version", Cell::Integer(99)),
        ("documents", "content_version", Cell::Integer(99)),
        ("documents", "title", text(&"a".repeat(201))),
    ];
    for (table, column, value) in changes {
        let bytes = forged(&export, |archive| {
            set(archive, table, 0, column, value.clone());
        });
        assert_eq!(refusal(&store, &bytes), Refusal::Inconsistent, "{column}");
    }
    let orphan = forged(&export, |archive| {
        for table in ["document_pages", "document_texts", "document_passages"] {
            let table = archive.tables.iter_mut().find(|t| t.name == table);
            table.unwrap().rows.clear();
        }
    });
    assert_eq!(refusal(&store, &orphan), Refusal::Inconsistent);
    assert_eq!(dump(&db), before);
}
