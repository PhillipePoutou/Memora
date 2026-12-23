use super::{Result, StoreError};
use rusqlite::{Connection, TransactionBehavior};

/// Migrations dans l'ordre : la première mène au schéma 1. Une migration livrée
/// n'est jamais modifiée, on en ajoute une à la suite.
const MIGRATIONS: &[&str] = &[
    include_str!("migrations/0001_profiles.sql"),
    include_str!("migrations/0002_profile_details.sql"),
    include_str!("migrations/0003_subjects.sql"),
    include_str!("migrations/0004_capacity.sql"),
    include_str!("migrations/0005_courses.sql"),
    include_str!("migrations/0006_new_course.sql"),
    include_str!("migrations/0007_exams.sql"),
    include_str!("migrations/0008_engine.sql"),
    include_str!("migrations/0009_reviews.sql"),
    include_str!("migrations/0010_timetable.sql"),
    include_str!("migrations/0011_history.sql"),
    include_str!("migrations/0012_supports.sql"),
    include_str!("migrations/0013_adaptation.sql"),
    include_str!("migrations/0014_cloze.sql"),
    include_str!("migrations/0015_redistribution.sql"),
    include_str!("migrations/0016_sheets.sql"),
    include_str!("migrations/0018_preparations.sql"),
    include_str!("migrations/0019_reminders.sql"),
    include_str!("migrations/0022_account_links.sql"),
    include_str!("migrations/0023_documents.sql"),
    // Livrée après la 0023, donc jouée après elle : l'ordre de cette liste compte, pas le numéro.
    include_str!("migrations/0021_school_import.sql"),
    include_str!("migrations/0026_course_drafts.sql"),
    include_str!("migrations/0024_sync.sql"),
    // Livrée après la 0024.
    include_str!("migrations/0027_marked_copies.sql"),
    include_str!("migrations/0029_support_drafts.sql"),
];

/// Schéma que cette version écrit.
pub(super) const LATEST: i64 = MIGRATIONS.len() as i64;

pub(super) fn run(db: &mut Connection) -> Result<()> {
    run_all(db, MIGRATIONS)
}

/// Base telle que la laissait la version qui s'arrêtait à ce schéma.
pub(super) fn run_first(db: &mut Connection, count: usize) -> Result<()> {
    run_all(db, &MIGRATIONS[..count])
}

/// Chaque migration et son numéro de schéma sont validés ensemble.
fn run_all(db: &mut Connection, migrations: &[&str]) -> Result<()> {
    loop {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let version: i64 = tx.pragma_query_value(None, "user_version", |r| r.get(0))?;
        let done = usize::try_from(version)
            .ok()
            .filter(|done| *done <= migrations.len())
            .ok_or(StoreError::UnsupportedSchema(version))?;
        let Some(sql) = migrations.get(done) else {
            return Ok(());
        };
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", version + 1)?;
        tx.commit()?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Empreintes FNV-1a des migrations livrées. Ajouter une ligne par migration,
    /// ne jamais en changer une.
    const DELIVERED: &[u64] = &[
        2274391539875865387,
        6893719095578898052,
        14076036914453513312,
        6521072690474375468,
        11036563672433054118,
        11845510572504032520,
        5776500500913440132,
        10009005262534189419,
        6220781944861007241,
        4912609628523707062,
        14126017575975834460,
        112447093158568168,
        11372614123482556024,
        14317961589171008333,
        7908693046627975632,
        11882756526524608889,
        5356932520463390890,
        16238398091742457465,
        9881221123431554461,
        13193991241052934540,
        4986795363973951979,
        11018860878207327711,
        0x4790_c9d6_23f6_aa51,
        11719155587848236407,
        10179870442113008085,
    ];

    fn fingerprint(sql: &str) -> u64 {
        sql.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        })
    }

    fn version(db: &Connection) -> i64 {
        db.pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap()
    }

    #[test]
    fn delivered_migrations_are_frozen() {
        let current: Vec<u64> = MIGRATIONS.iter().map(|sql| fingerprint(sql)).collect();
        assert_eq!(current, DELIVERED);
    }

    #[test]
    fn first_migration_rolls_back_after_ddl_failure() -> Result<()> {
        let mut db = Connection::open_in_memory()?;
        db.execute_batch("CREATE TABLE old(x); CREATE INDEX profiles_created ON old(x);")?;
        assert!(run(&mut db).is_err());
        assert_eq!(version(&db), 0);
        assert!(!db.table_exists(None, "profiles")?);
        db.execute_batch("DROP INDEX profiles_created;")?;
        run(&mut db)?;
        assert!(db.table_exists(None, "profiles")?);
        Ok(())
    }

    #[test]
    fn failed_upgrade_keeps_the_previous_schema_and_data() -> Result<()> {
        let mut db = Connection::open_in_memory()?;
        run_first(&mut db, 1)?;
        db.execute_batch(
            "INSERT INTO profiles(name) VALUES ('Élève'); CREATE TABLE active_profile(x);",
        )?;
        assert!(run(&mut db).is_err());
        assert_eq!(version(&db), 1);
        assert!(!db.column_exists(None, "profiles", "time_zone")?);
        assert!(!db.table_exists(None, "profile_programs")?);
        db.execute_batch("DROP TABLE active_profile;")?;
        run(&mut db)?;
        let kept: i64 = db.query_row("SELECT count(*) FROM profiles", [], |r| r.get(0))?;
        assert_eq!(kept, 1);
        Ok(())
    }

    #[test]
    fn refuses_unknown_schema() -> Result<()> {
        for unknown in [MIGRATIONS.len() as i64 + 1, -1] {
            let mut db = Connection::open_in_memory()?;
            db.pragma_update(None, "user_version", unknown)?;
            assert_eq!(run(&mut db), Err(StoreError::UnsupportedSchema(unknown)));
            assert_eq!(version(&db), unknown);
        }
        Ok(())
    }

    /// La 0021 est livrée après la 0023 : une base qui a déjà celle-ci doit la recevoir.
    #[test]
    fn a_base_already_at_0023_receives_the_school_import() {
        let mut db = Connection::open_in_memory().unwrap();
        let documents = MIGRATIONS
            .iter()
            .position(|sql| sql.contains("CREATE TABLE documents"))
            .unwrap();
        run_first(&mut db, documents + 1).unwrap();
        let count = |db: &Connection, name: &str| -> i64 {
            db.query_row(
                "SELECT count(*) FROM sqlite_schema WHERE type = 'table' AND name = ?",
                [name],
                |r| r.get(0),
            )
            .unwrap()
        };
        assert_eq!((count(&db, "documents"), count(&db, "schools")), (1, 0));
        db.execute_batch(
            "INSERT INTO profiles(name) VALUES ('Élève');
             INSERT INTO documents(profile_id, title) SELECT id, 'Copie fictive' FROM profiles;
             INSERT INTO document_pages(profile_id, document_id, position, width, height, edit, data)
                 SELECT profile_id, id, 0, 2, 3, '{}', 'page fictive' FROM documents;
             INSERT INTO document_texts(profile_id, document_id, origin, version, document_version)
                 SELECT profile_id, id, 'student', 1, 1 FROM documents;",
        )
        .unwrap();
        let rows = |db: &Connection| -> Vec<Vec<rusqlite::types::Value>> {
            ["profiles", "documents", "document_pages", "document_texts"]
                .iter()
                .map(|table| {
                    let mut all = db.prepare(&format!("SELECT * FROM {table}")).unwrap();
                    let width = all.column_count();
                    // Une ligne et une seule par table.
                    all.query_one([], |r| (0..width).map(|i| r.get(i)).collect())
                        .unwrap()
                })
                .collect()
        };
        let before = rows(&db);
        run(&mut db).unwrap();
        assert_eq!(rows(&db), before);
        for table in [
            "documents",
            "schools",
            "school_subjects",
            "school_lessons",
            "school_slots",
            "school_grades",
        ] {
            assert_eq!(count(&db, table), 1, "{table}");
        }
        let added = db.execute(
            "INSERT INTO schools(profile_id, source) SELECT id, 'pronote' FROM profiles",
            [],
        );
        assert_eq!(added, Ok(1));
        let version: i64 = db
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(version, LATEST);
    }

    /// La 0024 est livrée après la 0026 : une base qui a déjà celle-ci, avec un profil
    /// rattaché et un brouillon, la reçoit sans rien perdre ni rien commencer à noter.
    #[test]
    fn a_base_already_at_0026_receives_the_synchronization() {
        let mut db = Connection::open_in_memory().unwrap();
        let drafts = MIGRATIONS
            .iter()
            .position(|sql| sql.contains("CREATE TABLE course_drafts"))
            .unwrap();
        run_first(&mut db, drafts + 1).unwrap();
        assert_eq!(version(&db), 22);
        assert!(!db.table_exists(None, "sync_profiles").unwrap());
        db.execute_batch(
            "INSERT INTO profiles(id, name) VALUES ('p', 'Élève');
             INSERT INTO account_links(profile_id, account_id, remote_id) VALUES ('p', 'a', 'r');
             INSERT INTO documents(id, profile_id) VALUES ('d', 'p');
             INSERT INTO course_drafts(profile_id, document_id, request_key, updated_utc,
                 document_version, content) VALUES ('p', 'd', 'k', 0, 1, '{}');",
        )
        .unwrap();
        run(&mut db).unwrap();
        assert_eq!(version(&db), LATEST);
        let count = |sql: &str| -> i64 { db.query_row(sql, [], |r| r.get(0)).unwrap() };
        assert_eq!(count("SELECT count(*) FROM course_drafts"), 1);
        assert_eq!(
            count("SELECT count(*) FROM account_links WHERE remote_id = 'r' AND received = 0"),
            1
        );
        db.execute_batch("UPDATE profiles SET name = 'Autre'")
            .unwrap();
        for table in ["sync_profiles", "sync_changes", "sync_operations"] {
            assert_eq!(
                count(&format!("SELECT count(*) FROM {table}")),
                0,
                "{table}"
            );
        }
    }

    /// La 0027 suit la 0024 : une base déjà synchronisée la reçoit sans rien perdre ni
    /// noter, et les écritures sur une copie n'entrent pas dans le journal.
    #[test]
    fn a_base_already_at_0024_receives_the_marked_copies() {
        let mut db = Connection::open_in_memory().unwrap();
        let sync = MIGRATIONS
            .iter()
            .position(|sql| sql.contains("CREATE TABLE sync_profiles"))
            .unwrap();
        run_first(&mut db, sync + 1).unwrap();
        assert_eq!(version(&db), 23);
        assert!(!db.table_exists(None, "copies").unwrap());
        db.execute_batch(
            "INSERT INTO profiles(id, name) VALUES ('p', 'Élève');
             INSERT INTO account_links(profile_id, account_id, remote_id) VALUES ('p', 'a', 'r');
             INSERT INTO sync_profiles(profile_id, reviews) VALUES ('p', 1);
             INSERT INTO subjects(id, profile_id, name, color, icon, coefficient)
             VALUES ('s', 'p', 'Maths', '#000000', 'generic', 100);
             INSERT INTO exams(id, profile_id, source, subject_id, kind, day, state)
             VALUES ('e', 'p', 'manual', 's', 'test', '2026-12-21', 'planned');
             INSERT INTO documents(id, profile_id) VALUES ('d', 'p');
             INSERT INTO course_drafts(profile_id, document_id, request_key, updated_utc,
                 document_version, content) VALUES ('p', 'd', 'k', 0, 1, '{}');",
        )
        .unwrap();
        let count = |db: &Connection, table: &str| -> i64 {
            let sql = format!("SELECT count(*) FROM {table}");
            db.query_row(&sql, [], |r| r.get(0)).unwrap()
        };
        let noted = count(&db, "sync_changes");
        assert!(noted > 0);
        run(&mut db).unwrap();
        assert_eq!(version(&db), LATEST);
        for table in ["sync_profiles", "exams", "documents", "course_drafts"] {
            assert_eq!(count(&db, table), 1, "{table}");
        }
        db.execute_batch(
            "INSERT INTO copies(profile_id, document_id, exam_id) VALUES ('p', 'd', 'e');
             INSERT INTO copy_questions(profile_id, document_id, origin, version,
                 document_version, content) VALUES ('p', 'd', 'student', 1, 1, '[]');
             DELETE FROM copies;",
        )
        .unwrap();
        assert_eq!(count(&db, "copy_questions"), 0);
        assert_eq!(count(&db, "sync_changes"), noted);
    }

    /// La 0029 refait la table des analyses : tâches, ordre et copies restent.
    #[test]
    fn a_base_already_at_0027_keeps_its_analyses() {
        let mut db = Connection::open_in_memory().unwrap();
        db.pragma_update(None, "foreign_keys", true).unwrap();
        let copies = (MIGRATIONS.iter())
            .position(|sql| sql.contains("CREATE TABLE copies"))
            .unwrap();
        run_first(&mut db, copies + 1).unwrap();
        db.execute_batch(
            "INSERT INTO profiles(id, name) VALUES ('p', 'Élève');
             INSERT INTO documents(id, profile_id) VALUES ('d', 'p');
             INSERT INTO extractions(rowid, profile_id, request_key, document_id, purpose,
                 analyst, notice, digest, consented_utc, state, cause, reference, attempts,
                 next_utc)
             VALUES (7, 'p', 'b', 'd', 'assess', 'x', 2, 'e', 3, 'waiting', NULL, 'r', 1, 4),
                 (9, 'p', 'a', 'd', 'transcribe', 'x', 2, 'e', 5, 'failed', 'refused', NULL, 2, 6);
             INSERT INTO extraction_copies VALUES ('p', 'b', 'k', 1, 2, '[]');",
        )
        .unwrap();
        // Une autre table rattachée aux analyses perdrait ses lignes : la 0029 devrait la
        // refaire aussi.
        let mut statement = db
            .prepare(
                "SELECT DISTINCT m.name FROM sqlite_schema m, pragma_foreign_key_list(m.name) f
                 WHERE m.type = 'table' AND f.\"table\" = 'extractions'",
            )
            .unwrap();
        let children: Vec<String> = (statement.query_map([], |r| r.get(0)).unwrap())
            .map(|name| name.unwrap())
            .collect();
        assert_eq!(children, ["extraction_copies"]);
        drop(statement);
        let rows = |db: &Connection| -> Vec<Vec<rusqlite::types::Value>> {
            let columns = "rowid, request_key, document_id, purpose, analyst, notice, digest,
                consented_utc, state, cause, reference, attempts, next_utc";
            [
                format!("SELECT {columns} FROM extractions ORDER BY rowid"),
                "SELECT * FROM extraction_copies".into(),
            ]
            .iter()
            .flat_map(|sql| {
                let mut all = db.prepare(sql).unwrap();
                let width = all.column_count();
                let rows = all.query_map([], |r| (0..width).map(|i| r.get(i)).collect());
                rows.unwrap().map(|row| row.unwrap()).collect::<Vec<_>>()
            })
            .collect()
        };
        let before = rows(&db);
        assert_eq!(before.len(), 3);
        run(&mut db).unwrap();
        assert_eq!(version(&db), LATEST);
        assert_eq!(rows(&db), before);
        let broken: i64 = db
            .query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(broken, 0);
        // Les liens suivent la nouvelle table, et un envoi perdu reste à effacer.
        db.execute_batch("DELETE FROM documents").unwrap();
        for (table, left) in [
            ("extractions", 0),
            ("extraction_copies", 0),
            ("extraction_erasures", 1),
        ] {
            let sql = format!("SELECT count(*) FROM {table}");
            let count: i64 = db.query_row(&sql, [], |r| r.get(0)).unwrap();
            assert_eq!(count, left, "{table}");
        }
    }
}
