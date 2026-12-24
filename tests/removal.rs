//! Suppression d'un profil de l'appareil (#130). Bases temporaires et données fictives
//! seulement.
mod common;

use common::TempDb;
use memora::{
    analysis::{Analyst, FakeAnalyst},
    domain::{
        account::{AccountId, Link, RemoteProfileId},
        extraction::{ERASURE_SECONDS, State},
        profile::ProfileId,
        removal::{Content, Saved, Trace},
        sync::{Notice, Operation, Page, Position, Receipt, RemoteState, Settings, Usage},
    },
    storage::Store,
    usecases::{
        Error, accounts, extractions, profiles,
        profiles::Profiles,
        removal::{self, StillThere, Traces},
        sync::{self, Remote, RemoteCopy, RemoteError, Synced},
    },
};
use rusqlite::{Connection, types::Value};
use std::{cell::RefCell, collections::BTreeMap, path::Path};

const NOW: i64 = 1_797_854_400;
const ACCOUNT: &str = "0f0f0f0f-0000-4000-8000-00000000000a";
const REMOTE_A: &str = "0f0f0f0f-0000-4000-8000-0000000000aa";
const REMOTE_B: &str = "0f0f0f0f-0000-4000-8000-0000000000bb";

/// Une ligne au moins dans chaque table, pour le profil `@`. Chaque texte libre porte la
/// marque `ZZ@`, à ne retrouver dans aucun fichier. `$` : un long texte marqué, qui occupe
/// plusieurs pages. `#` : le profil en ligne. Une table ajoutée par une migration est à
/// remplir ici : sinon `every_table_is_emptied_and_the_files_too` échoue.
const FILLED: &str = "
INSERT INTO profiles(id, name, establishment) VALUES ('@', 'ZZ@ élève', 'ZZ@ lycée');
INSERT INTO profile_programs(profile_id, revision, kind, course) VALUES ('@', 1, 'other', 'ZZ@');
INSERT INTO profile_program_items VALUES ('@', 1, 0, 'ZZ@');
INSERT INTO profile_preferences VALUES ('@', 'theme', 'ZZ@');
INSERT INTO active_profile VALUES (1, '@') ON CONFLICT DO UPDATE SET profile_id = '@';
INSERT INTO subjects(id, profile_id, name, color, icon, teacher, coefficient)
    VALUES ('@s', '@', 'ZZ@', '#000000', 'generic', 'ZZ@', 100);
INSERT INTO capacity_versions VALUES ('@', 1);
INSERT INTO weekly_limits VALUES ('@', 1, 3);
INSERT INTO leave_days VALUES ('@', '2026-12-24');
INSERT INTO chapters(id, profile_id, subject_id, title) VALUES ('@h', '@', '@s', 'ZZ@');
INSERT INTO courses(id, profile_id, chapter_id, title, description, day)
    VALUES ('@c', '@', '@h', 'ZZ@', '$', '2026-12-01');
INSERT INTO notions(id, profile_id, course_id, position, title, difficult)
    VALUES ('@n', '@', '@c', 0, 'ZZ@', 0);
INSERT INTO cycles(id, profile_id, course_id, start_day) VALUES ('@y', '@', '@c', '2026-12-01');
INSERT INTO course_requests VALUES ('@', 'ZZ@', '@c', '@y');
INSERT INTO exams(id, profile_id, subject_id, source, kind, day, state, teacher)
    VALUES ('@e', '@', '@s', 'school', 'test', '2026-12-20', 'planned', 'ZZ@');
INSERT INTO exam_chapters VALUES ('@', '@e', '@h');
INSERT INTO preparations(profile_id, exam_id, chapter_id, day)
    VALUES ('@', '@e', '@h', '2026-12-18');
INSERT INTO cycle_results(profile_id, cycle_id, cycle_version, day, rule_version, step,
    threshold, score) VALUES ('@', '@y', 1, '2026-12-01', 2, 0, 0, 80);
INSERT INTO interval_adjustments VALUES ('@', '@y', 1, 3, 100, 0, 1);
INSERT INTO reviews(id, profile_id, cycle_id, cycle_version, score) VALUES ('@r', '@', '@y', 2, 70);
INSERT INTO review_items VALUES ('@', '@r', '@n', 0, 'ZZ@', 1);
INSERT INTO review_moves(profile_id, cycle_id, cycle_version, origin, from_day, to_day)
    VALUES ('@', '@y', 2, 'manual', '2026-12-04', '2026-12-05');
INSERT INTO cycle_disputes VALUES ('@d', '@', '@y', 'ZZ@');
INSERT INTO settled_lines VALUES ('@', '@y', 'ZZ@');
INSERT INTO cycle_links VALUES ('@', '@y', 'ZZ@', 0);
INSERT INTO week_references VALUES ('@', '2026-12-21', 'a');
INSERT INTO timetable_slots(id, profile_id, subject_id, source, weekday, start_minute,
    end_minute, first_day, place) VALUES ('@t', '@', '@s', 'school', 1, 480, 540, '2026-09-01', 'ZZ@');
INSERT INTO timetable_exceptions(profile_id, slot_id, day, kind)
    VALUES ('@', '@t', '2026-12-21', 'cancelled');
INSERT INTO decks(id, profile_id, subject_id, name) VALUES ('@k', '@', '@s', 'ZZ@');
INSERT INTO supports(id, profile_id, subject_id, deck_id, kind) VALUES ('@u', '@', '@s', '@k', 'card');
INSERT INTO support_versions(profile_id, support_id, version, front, back)
    VALUES ('@', '@u', 1, 'ZZ@', '$');
INSERT INTO support_parts VALUES ('@', '@u', 1, '$');
INSERT INTO support_links(profile_id, support_id, notion_id) VALUES ('@', '@u', '@n');
INSERT INTO reminder_settings VALUES ('@', 'exams', 1, 600);
INSERT INTO documents(id, profile_id, title) VALUES ('@o', '@', 'ZZ@'), ('@q', '@', 'ZZ@');
INSERT INTO document_pages(id, profile_id, document_id, position, width, height, edit, data)
    VALUES ('@p', '@', '@o', 0, 2, 3, 'ZZ@', '$');
INSERT INTO document_texts(profile_id, document_id, origin, version, document_version)
    VALUES ('@', '@o', 'student', 1, 1);
INSERT INTO document_passages VALUES ('@', '@o', 'student', 0, '@p', 'sure', '$');
INSERT INTO course_drafts(profile_id, document_id, request_key, updated_utc, document_version,
    content) VALUES ('@', '@o', 'ZZ@', 0, 1, '$');
INSERT INTO copies VALUES ('@', '@o', '@e', 'ZZ@');
INSERT INTO copy_questions(profile_id, document_id, origin, version, document_version, content)
    VALUES ('@', '@o', 'student', 1, 1, 'ZZ@');
INSERT INTO copy_decisions(profile_id, document_id, cycle_id, exam_id) VALUES ('@', '@o', '@y', '@e');
INSERT INTO format_examples VALUES ('@', '@o', '@s', 'ZZ@', 2026);
INSERT INTO format_hints VALUES ('@', '@s', 'ZZ@', 2026, 'ZZ@');
INSERT INTO mock_exams(id, profile_id, subject_id, created_utc, plan, questions)
    VALUES ('@m', '@', '@s', 0, 'ZZ@', '$');
INSERT INTO mock_sources VALUES ('@', '@m', '@o');
INSERT INTO mock_copies VALUES ('@', '@q', '@m', 'ZZ@');
INSERT INTO mock_papers VALUES ('@', '@q');
INSERT INTO mock_gradings(profile_id, document_id, origin, version, document_version, content)
    VALUES ('@', '@q', 'student', 1, 1, 'ZZ@');
INSERT INTO support_drafts(id, profile_id, course_id, created_utc, updated_utc, formats, notions)
    VALUES ('@f', '@', '@c', 0, 0, 'ZZ@', 'ZZ@');
INSERT INTO support_draft_excerpts VALUES ('@', '@f', 0, '@o', '$');
INSERT INTO support_draft_items(profile_id, draft_id, position, excerpt, quote, content)
    VALUES ('@', '@f', 0, 0, 'ZZ@', 'ZZ@');
INSERT INTO extraction_access VALUES ('@', 'ZZ@', 0, 4);
INSERT INTO extractions(profile_id, request_key, document_id, purpose, analyst, notice, digest,
    consented_utc, state, reference, next_utc) VALUES
    ('@', 'ZZ@fini', '@o', 'assess', 'ZZ@', 4, 'ZZ@', 0, 'done', 'ZZ@', 0),
    ('@', 'attente-@', '@o', 'transcribe', 'Analyse fictive', 4, 'ZZ@', 0, 'waiting', 'ref-@', 0),
    ('@', 'envoi-@', '@q', 'grade', 'Analyse fictive', 4, 'ZZ@', 0, 'sending', NULL, 1797854500);
INSERT INTO extraction_copies VALUES ('@', 'ZZ@fini', 'ZZ@', 1, 1, 'ZZ@');
INSERT INTO extraction_erasures VALUES
    ('@', 'ancien-@', 'Autre service', NULL, 1797854000, 1797854000);
INSERT INTO schools(id, profile_id, source, consent_utc, connected) VALUES ('@l', '@', 'pronote', 0, 1);
INSERT INTO school_subjects VALUES ('@', '@l', 'ZZ@', '@s');
INSERT INTO school_lessons(profile_id, school_id, remote, subject_id, slot_id, day, start_minute,
    end_minute, place, cancelled) VALUES ('@', '@l', 'ZZ@', '@s', '@t', '2026-12-21', 480, 540, 'ZZ@', 0);
INSERT INTO school_slots VALUES ('@', '@l', '@t', 1);
INSERT INTO school_grades(profile_id, school_id, remote, subject_id, exam_id, day, outcome)
    VALUES ('@', '@l', 'ZZ@', '@s', '@e', '2026-12-20', 'absent');
INSERT INTO account_links(profile_id, account_id, remote_id)
    VALUES ('@', '0f0f0f0f-0000-4000-8000-00000000000a', '#');
INSERT INTO sync_profiles(profile_id, reviews, reviews_text, reviews_told, epoch, relisting)
    VALUES ('@', 1, 'v1', 1, 'ZZ@', 0);
INSERT INTO sync_objects(profile_id, kind, object_id, revision, base)
    VALUES ('@', 'subject', '@s', 1, 'ZZ@');
INSERT INTO sync_changes(profile_id, kind, object_id) VALUES ('@', 'subject', '@s');
INSERT INTO sync_operations(profile_id, op_key, kind, object_id, base_revision, content)
    VALUES ('@', 'ZZ@', 'subject', '@s', 1, 'ZZ@');
INSERT INTO sync_inbox VALUES ('@', 'subject', '@s', 2, 'ZZ@');
";

/// Base de deux profils remplis de la même façon, le second actif.
struct Desk {
    store: Store,
    a: ProfileId,
    b: ProfileId,
    db: TempDb,
}

fn sql(db: &TempDb) -> Connection {
    let sql = Connection::open(db.path()).unwrap();
    sql.pragma_update(None, "foreign_keys", true).unwrap();
    sql
}

impl Desk {
    fn new(test: &str) -> Self {
        let db = TempDb::new(test);
        drop(Store::open(db.path()).unwrap());
        Self::filled(db)
    }

    fn filled(db: TempDb) -> Self {
        let mut all = String::from("BEGIN;");
        for (owner, remote) in [("pa", REMOTE_A), ("pb", REMOTE_B)] {
            let long = format!("ZZ{owner} ").repeat(3000);
            all += &(FILLED.replace("#000000", "~").replace('#', remote))
                .replace('~', "#000000")
                .replace('$', &long)
                .replace('@', owner);
        }
        let raw = sql(&db);
        raw.execute_batch(&(all + "COMMIT;")).unwrap();
        // Le profil actif n'a qu'une ligne : il est resté au second.
        drop(raw);
        let store = Store::open(db.path()).unwrap();
        let (a, b) = (ProfileId::new("pa"), ProfileId::new("pb"));
        Self { store, a, b, db }
    }

    fn remove(&self, owner: &ProfileId) {
        let shown = removal::preview(&self.store, owner).unwrap();
        removal::remove(&self.store, &shown.confirm(), NOW).unwrap();
    }
}

type Rows = Vec<Vec<Value>>;

/// Lignes d'un profil, table par table, dans l'ordre de la base.
fn rows(db: &TempDb, owner: &ProfileId) -> BTreeMap<String, Rows> {
    let db = sql(db);
    let mut tables = db
        .prepare(
            "SELECT m.name, iif(m.name = 'profiles', 'id', 'profile_id') FROM sqlite_schema m
             WHERE m.type = 'table' AND m.name NOT LIKE 'sqlite_%'
                 AND m.name NOT IN ('profile_removals', 'orphan_erasures', 'panne')",
        )
        .unwrap();
    let tables = tables
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect::<Vec<(String, String)>>();
    (tables.into_iter())
        .map(|(table, owned)| {
            let query = format!("SELECT * FROM {table} WHERE {owned} = ?");
            let mut statement = db.prepare(&query).unwrap();
            let width = statement.column_count();
            let rows = statement
                .query_map([owner.as_str()], |r| (0..width).map(|i| r.get(i)).collect())
                .unwrap()
                .map(Result::unwrap)
                .collect();
            (table, rows)
        })
        .collect()
}

/// Cherche une suite d'octets dans tous les fichiers à côté de la base, journaux compris.
fn found_in_files(db: &TempDb, mark: &str) -> Vec<String> {
    let holds = |path: &Path| {
        let bytes = std::fs::read(path).unwrap();
        bytes
            .windows(mark.len())
            .any(|part| part == mark.as_bytes())
    };
    std::fs::read_dir(db.path().parent().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| holds(path))
        .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
        .collect()
}

/// Ce qu'un client garde hors de la base. `broken` : le système refuse d'effacer.
#[derive(Default)]
struct Client {
    files: RefCell<Vec<String>>,
    secrets: RefCell<Vec<String>>,
    broken: RefCell<bool>,
    asked: RefCell<usize>,
}

impl Client {
    fn new() -> Self {
        let kept = || RefCell::new(vec!["pa".to_owned(), "pb".to_owned()]);
        Self {
            files: kept(),
            secrets: kept(),
            ..Self::default()
        }
    }

    fn drop_from(
        &self,
        kept: &RefCell<Vec<String>>,
        removed: &ProfileId,
    ) -> Result<(), StillThere> {
        *self.asked.borrow_mut() += 1;
        if *self.broken.borrow() {
            return Err(StillThere);
        }
        kept.borrow_mut().retain(|id| id != removed.as_str());
        Ok(())
    }
}

impl Traces for Client {
    fn erase_files(&self, removed: &ProfileId) -> Result<(), StillThere> {
        self.drop_from(&self.files, removed)
    }
    fn erase_secrets(&self, removed: &ProfileId) -> Result<(), StillThere> {
        self.drop_from(&self.secrets, removed)
    }
}

#[test]
fn every_table_is_emptied_and_the_files_too() {
    let Desk { store, a, b, db } = Desk::new("removal-all");
    let (mine, theirs) = (rows(&db, &a), rows(&db, &b));
    for (table, rows) in &theirs {
        assert!(!rows.is_empty(), "{table} : à remplir dans FILLED");
    }
    for (table, rows) in &mine {
        // Une seule ligne sur l'appareil, celle du second profil.
        assert!(!rows.is_empty() || table == "active_profile", "{table}");
    }
    assert!(!found_in_files(&db, "ZZpa").is_empty());

    let client = Client::new();
    let shown = removal::preview(&store, &a).unwrap();
    assert_eq!((rows(&db, &a), rows(&db, &b)), (mine, theirs.clone()));
    removal::remove(&store, &shown.confirm(), NOW).unwrap();
    // `secure_delete` a déjà écrasé les lignes, avant toute réécriture du fichier.
    assert_eq!(found_in_files(&db, "ZZpa"), [""; 0]);
    assert_eq!(removal::finish(&store, &client), Ok(vec![]));

    for (table, rows) in rows(&db, &a) {
        assert!(rows.is_empty(), "{table}");
    }
    assert_eq!(rows(&db, &b), theirs);
    assert_eq!(found_in_files(&db, "ZZpa"), [""; 0]);
    assert!(!found_in_files(&db, "ZZpb").is_empty());
    let check = |pragma: &str| -> Vec<String> {
        let db = sql(&db);
        let mut all = db.prepare(pragma).unwrap();
        let rows = all.query_map([], |r| r.get(0)).unwrap();
        rows.map(Result::unwrap).collect()
    };
    assert_eq!(check("PRAGMA foreign_key_check"), [""; 0]);
    assert_eq!(check("PRAGMA integrity_check"), ["ok"]);
    // Les fichiers et secrets de l'autre profil restent.
    assert_eq!(*client.files.borrow(), ["pb"]);
    assert_eq!(*client.secrets.borrow(), ["pb"]);
    // Plus rien en attente : le client n'est plus sollicité.
    let asked = *client.asked.borrow();
    assert_eq!(removal::finish(&store, &client), Ok(vec![]));
    assert_eq!(*client.asked.borrow(), asked);
    assert_eq!(removal::preview(&store, &a), Err(Error::NotFound));
}

/// Base passée en mode WAL par un autre outil : le journal est vidé aussi, ou la suppression
/// se dit inachevée tant qu'une autre lecture le retient.
#[test]
fn nothing_stays_in_a_write_ahead_log() {
    let db = TempDb::new("removal-wal");
    drop(Store::open(db.path()).unwrap());
    sql(&db)
        .pragma_update_and_check(None, "journal_mode", "wal", |_| Ok(()))
        .unwrap();
    // Gardée ouverte, une fois la base lue : sinon la dernière connexion fermée viderait le
    // journal.
    let other = sql(&db);
    other
        .query_row("SELECT count(*) FROM profiles", [], |r| r.get::<_, i64>(0))
        .unwrap();
    let desk = Desk::filled(db);
    assert!(found_in_files(&desk.db, "ZZpa").contains(&"test.sqlite-wal".to_owned()));
    other
        .execute_batch("BEGIN; SELECT count(*) FROM profiles;")
        .unwrap();
    desk.remove(&desk.a);
    let client = Client::new();
    assert_eq!(
        removal::finish(&desk.store, &client),
        Ok(vec![Trace::Content])
    );
    assert!(!found_in_files(&desk.db, "ZZpa").is_empty());
    other.execute_batch("COMMIT").unwrap();
    assert_eq!(removal::finish(&desk.store, &client), Ok(vec![]));
    assert_eq!(found_in_files(&desk.db, "ZZpa"), [""; 0]);
}

/// Une panne à n'importe quelle table laisse tout en place.
#[test]
fn a_failure_at_any_table_leaves_the_profile_whole() {
    let Desk { store, a, b, db } = Desk::new("removal-failure");
    let before = (rows(&db, &a), rows(&db, &b));
    let shown = removal::preview(&store, &a).unwrap().confirm();
    // `panne` désigne la table qui refuse. Ces écritures-là ne sont pas forcées sur le disque.
    let raw = sql(&db);
    let filled = (before.0.iter()).filter(|(_, found)| !found.is_empty());
    let tables: Vec<&String> = filled.map(|(table, _)| table).collect();
    let mut all = String::from(
        "PRAGMA synchronous = OFF; BEGIN;
         CREATE TABLE panne(name TEXT); INSERT INTO panne VALUES ('');",
    );
    for table in &tables {
        let owned = match table.as_str() {
            "profiles" => "id",
            _ => "profile_id",
        };
        all += &format!(
            "CREATE TRIGGER panne_{table} BEFORE DELETE ON {table}
             WHEN OLD.{owned} = 'pa' AND '{table}' = (SELECT name FROM panne)
             BEGIN SELECT RAISE(ABORT, 'panne'); END;"
        );
    }
    raw.execute_batch(&(all + "COMMIT;")).unwrap();
    for table in tables {
        raw.execute("UPDATE panne SET name = ?", [table]).unwrap();
        let failed = removal::remove(&store, &shown, NOW);
        assert!(matches!(failed, Err(Error::Storage(_))), "{table}");
    }
    raw.execute_batch("UPDATE panne SET name = ''").unwrap();
    assert_eq!((rows(&db, &a), rows(&db, &b)), before);
    assert_eq!(removal::finish(&store, &Client::new()), Ok(vec![]));
    assert_eq!(removal::remove(&store, &shown, NOW), Ok(()));
}

/// Arrêt juste après la suppression, puis stockage du système verrouillé : la suite reprend
/// à chaque lancement, sans refaire ce qui est fait.
#[test]
fn files_and_secrets_are_resumed_after_a_cut() {
    let Desk { store, a, b, db } = Desk::new("removal-resumed");
    let client = Client::new();
    let shown = removal::preview(&store, &a).unwrap();
    removal::remove(&store, &shown.confirm(), NOW).unwrap();
    drop(store);

    let store = Store::open(db.path()).unwrap();
    assert_eq!(client.secrets.borrow().len(), 2);
    *client.broken.borrow_mut() = true;
    let left = vec![Trace::Files, Trace::Secrets];
    assert_eq!(removal::finish(&store, &client), Ok(left));
    drop(store);

    let store = Store::open(db.path()).unwrap();
    *client.broken.borrow_mut() = false;
    assert_eq!(removal::finish(&store, &client), Ok(vec![]));
    assert_eq!(*client.secrets.borrow(), ["pb"]);
    assert_eq!(*client.files.borrow(), ["pb"]);
    let left = |table: &str| -> i64 {
        let count = format!("SELECT count(*) FROM {table}");
        sql(&db).query_row(&count, [], |r| r.get(0)).unwrap()
    };
    assert_eq!(left("profile_removals"), 0);
    assert_eq!(store.active(), Ok(Some(b)));
}

#[test]
fn the_preview_tells_what_goes_and_an_old_one_is_refused() {
    let Desk { store, a, b, db } = Desk::new("removal-preview");
    let shown = removal::preview(&store, &a).unwrap();
    assert_eq!(shown.profile.name, "ZZpa élève");
    let kinds: Vec<Content> = shown.contents.iter().map(|(kind, _)| *kind).collect();
    assert_eq!(kinds, Content::ALL);
    for (kind, count) in &shown.contents {
        let expected = match kind {
            Content::Documents | Content::Formats | Content::Drafts => 2,
            _ => 1,
        };
        assert_eq!(*count, expected, "{kind:?}");
    }
    let lost = Content::ALL
        .into_iter()
        .filter(|c| c.saved() == Saved::Never);
    let never = [
        Content::Copies,
        Content::Formats,
        Content::MockExams,
        Content::Drafts,
    ];
    assert_eq!(lost.collect::<Vec<_>>(), never);
    assert_eq!(shown.owed_erasures, 3);
    assert_eq!((shown.unsent, shown.withdrawal_unsent), (1, false));
    assert!(
        matches!(&shown.link, Some(Link::Attached { remote, .. }) if remote.as_str() == REMOTE_A)
    );

    let confirmed = shown.clone().confirm();
    let raw = sql(&db);
    for (change, undo) in [
        (
            "INSERT INTO documents(id, profile_id) VALUES ('neuf', 'pa')",
            "DELETE FROM documents WHERE id = 'neuf'",
        ),
        (
            "UPDATE profiles SET name = 'Autre' WHERE id = 'pa'",
            "UPDATE profiles SET name = 'ZZpa élève' WHERE id = 'pa'",
        ),
    ] {
        raw.execute_batch(change).unwrap();
        let before = rows(&db, &a);
        assert_eq!(
            removal::remove(&store, &confirmed, NOW),
            Err(Error::Conflict)
        );
        assert_eq!(rows(&db, &a), before);
        raw.execute_batch(undo).unwrap();
    }
    // Un retrait que le service ne connaît pas encore est signalé, sans bloquer.
    sync::stop(&store, &a, Usage::Reviews, true).unwrap();
    assert!(removal::preview(&store, &a).unwrap().withdrawal_unsent);
    assert_eq!(removal::remove(&store, &confirmed, NOW), Ok(()));
    assert_eq!(
        removal::remove(&store, &confirmed, NOW),
        Err(Error::NotFound)
    );
    assert_eq!(store.active(), Ok(Some(b.clone())));

    // Le profil ouvert puis le dernier : l'appareil n'en a plus, sans erreur.
    let last = removal::preview(&store, &b).unwrap().confirm();
    removal::remove(&store, &last, NOW).unwrap();
    assert_eq!((store.active(), store.list()), (Ok(None), Ok(vec![])));
}

/// Un profil que Memora ne sait plus lire se supprime quand même.
#[test]
fn a_damaged_profile_can_be_removed() {
    let desk = Desk::new("removal-damaged");
    sql(&desk.db)
        .execute_batch(
            "UPDATE profiles SET time_zone = 'Mars/Olympus' WHERE id = 'pa';
             UPDATE account_links SET remote_id = 'abîmé' WHERE profile_id = 'pa'",
        )
        .unwrap();
    assert!(desk.store.load(&desk.a).is_err());
    assert_eq!(removal::preview(&desk.store, &desk.a).unwrap().link, None);
    desk.remove(&desk.a);
    assert_eq!(desk.store.load(&desk.a), Ok(None));
}

/// Les effacements dus à un fournisseur survivent au profil : en attente, commencés, ou déjà
/// demandés. Chacun ne va qu'au sien.
#[test]
fn provider_erasures_outlive_the_profile() {
    let desk = Desk::new("removal-erasures");
    let store = &desk.store;
    let fake = FakeAnalyst::default();
    assert_eq!(fake.name(), "Analyse fictive");
    assert_eq!(removal::next_owed(store, Some(&fake), NOW), Ok(None));
    desk.remove(&desk.a);
    assert_eq!(removal::finish(store, &Client::new()), Ok(vec![]));
    let kept: Vec<(String, Option<String>)> = {
        let raw = sql(&desk.db);
        let mut all = raw
            .prepare("SELECT request_key, reference FROM orphan_erasures ORDER BY 1")
            .unwrap();
        let rows = all.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        rows.map(Result::unwrap).collect()
    };
    assert_eq!(
        kept,
        [
            ("ancien-pa".into(), None),
            ("attente-pa".into(), Some("ref-pa".into())),
            ("envoi-pa".into(), None)
        ]
    );

    // Panne : retenté une heure plus tard. L'envoi commencé attend la fin de son délai.
    assert_eq!(removal::next_owed(store, Some(&fake), NOW), Ok(Some(NOW)));
    fake.set_offline(true);
    removal::erase_owed(store, Some(&fake), &|| NOW).unwrap();
    fake.set_offline(false);
    assert_eq!(
        removal::next_owed(store, Some(&fake), NOW),
        Ok(Some(NOW + 100))
    );
    removal::erase_owed(store, Some(&fake), &|| NOW + 100).unwrap();
    assert_eq!(fake.erased(), ["envoi-pa"]);
    removal::erase_owed(store, Some(&fake), &|| NOW + 3600).unwrap();
    assert_eq!(fake.erased(), ["envoi-pa", "attente-pa"]);
    // Celui d'un autre service l'attend, puis est abandonné comme les autres.
    let end = 1_797_854_000 + ERASURE_SECONDS;
    assert_eq!(removal::next_owed(store, Some(&fake), NOW), Ok(Some(end)));
    removal::erase_owed(store, None, &|| end).unwrap();
    assert_eq!(removal::next_owed(store, None, end), Ok(None));
    // Les tâches de l'autre profil n'ont pas bougé.
    let task = extractions::status(
        store,
        &desk.b,
        &memora::domain::document::DocumentId::new("pbo"),
    );
    assert_eq!(task.unwrap().map(|t| t.state), Some(State::Waiting));
}

/// Service qui rend une page de ce profil. L'élève supprime le profil avant qu'elle arrive.
struct Service<'a> {
    account: AccountId,
    during: Box<dyn Fn() + 'a>,
    /// Le service demande de tout relire au lieu de rendre une page.
    expired: bool,
    writes: usize,
}

impl Remote for Service<'_> {
    fn account(&self) -> &AccountId {
        &self.account
    }
    fn state(&mut self, _: &RemoteProfileId) -> Result<RemoteState, RemoteError> {
        Ok(RemoteState {
            name: "ZZpa élève".into(),
            epoch: Some("ZZpa".into()),
            settings: Settings {
                reviews: true,
                documents: false,
            },
        })
    }
    fn notify(&mut self, _: &RemoteProfileId, _: &Notice) -> Result<(), RemoteError> {
        self.writes += 1;
        Ok(())
    }
    fn rename(&mut self, _: &RemoteProfileId, _: &str) -> Result<(), RemoteError> {
        self.writes += 1;
        Ok(())
    }
    fn pull(&mut self, _: &RemoteProfileId, _: &Position) -> Result<Page, RemoteError> {
        (self.during)();
        if self.expired {
            return Err(RemoteError::CursorExpired);
        }
        Ok(Page {
            objects: Vec::new(),
            next: 9,
            more: false,
        })
    }
    fn push(
        &mut self,
        _: &RemoteProfileId,
        _: &str,
        _: &[Operation],
    ) -> Result<Vec<Receipt>, RemoteError> {
        self.writes += 1;
        Err(RemoteError::Offline)
    }
}

/// Ni un échange en cours, ni le suivant ne font revenir le profil, et rien n'est demandé au
/// service. L'élève peut le rouvrir lui-même depuis son compte.
#[test]
fn synchronization_never_brings_the_profile_back_by_itself() {
    for expired in [false, true] {
        removed_during_an_exchange(expired);
    }
}

fn removed_during_an_exchange(expired: bool) {
    let desk = Desk::new("removal-sync");
    let store = &desk.store;
    sql(&desk.db)
        .execute_batch("DELETE FROM sync_operations WHERE profile_id = 'pa'")
        .unwrap();
    let account = AccountId::new(ACCOUNT).unwrap();
    let mut service = Service {
        account: account.clone(),
        during: Box::new(|| desk.remove(&desk.a)),
        expired,
        writes: 0,
    };
    let ended = sync::run(store, &mut service, &desk.a);
    assert!(
        matches!(ended, Ok(Synced::Off) | Err(sync::Failure::NotFound)),
        "{ended:?}"
    );
    service.during = Box::new(|| panic!("aucun autre échange"));
    let again = sync::run(store, &mut service, &desk.a);
    assert_eq!(again, Err(sync::Failure::NotFound));
    assert_eq!(service.writes, 0);
    assert!(rows(&desk.db, &desk.a).values().all(Vec::is_empty));
    let other = accounts::link(store, &desk.b).unwrap();
    assert!(matches!(other, Link::Attached { remote, .. } if remote.as_str() == REMOTE_B));

    let copy = RemoteCopy {
        remote: RemoteProfileId::new(REMOTE_A).unwrap(),
        request_key: "0f0f0f0f-0000-4000-8000-0000000000cc".into(),
        name: "Élève".into(),
    };
    let zone = "Europe/Paris".parse().unwrap();
    let back = sync::receive_profile(store, &account, &copy, zone).unwrap();
    assert_ne!(back.id, desk.a);
    assert_eq!(profiles::switch(store, &back.id), Ok(back));
}
