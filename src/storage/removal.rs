use super::{Result, Store, StoreError, accounts, extractions};
use crate::{
    domain::{
        account::Link,
        extraction::{ERASURE_SECONDS, LONGEST_WAIT},
        profile::{ProfileId, ProfileSummary},
        removal::{Confirmation, Content, Preview, Trace},
    },
    usecases::{accounts::Outcome, extractions::Erasure, removal::Removals},
};
use rusqlite::{Connection, ErrorCode, OptionalExtension, params};

fn count(db: &Connection, sql: &str, owner: &ProfileId) -> Result<u64> {
    Ok(db.query_row(sql, [owner.as_str()], |r| r.get(0))?)
}

fn counted(content: Content) -> &'static str {
    match content {
        Content::Subjects => "SELECT count(*) FROM subjects WHERE profile_id = ?1",
        Content::Courses => "SELECT count(*) FROM courses WHERE profile_id = ?1",
        Content::Cycles => "SELECT count(*) FROM cycles WHERE profile_id = ?1",
        Content::Results => "SELECT count(*) FROM cycle_results WHERE profile_id = ?1",
        Content::Exams => "SELECT count(*) FROM exams WHERE profile_id = ?1",
        Content::Slots => "SELECT count(*) FROM timetable_slots WHERE profile_id = ?1",
        Content::Supports => "SELECT count(*) FROM supports WHERE profile_id = ?1",
        Content::Documents => "SELECT count(*) FROM documents WHERE profile_id = ?1",
        Content::Copies => "SELECT count(*) FROM copies WHERE profile_id = ?1",
        Content::Formats => {
            "SELECT (SELECT count(*) FROM format_examples WHERE profile_id = ?1)
                 + (SELECT count(*) FROM format_hints WHERE profile_id = ?1)"
        }
        Content::MockExams => "SELECT count(*) FROM mock_exams WHERE profile_id = ?1",
        Content::Drafts => {
            "SELECT (SELECT count(*) FROM course_drafts WHERE profile_id = ?1)
                 + (SELECT count(*) FROM support_drafts WHERE profile_id = ?1)"
        }
    }
}

/// Ne relit que des comptes : un profil illisible se supprime aussi.
fn preview(db: &Connection, owner: &ProfileId) -> Result<Option<Preview>> {
    let head: Option<(String, i64)> = db
        .query_row(
            "SELECT name, version FROM profiles WHERE id = ?",
            [owner.as_str()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((name, version)) = head else {
        return Ok(None);
    };
    Ok(Some(Preview {
        profile: ProfileSummary {
            id: owner.clone(),
            name,
        },
        version,
        contents: (Content::ALL.into_iter())
            .map(|content| Ok((content, count(db, counted(content), owner)?)))
            .collect::<Result<_>>()?,
        link: match accounts::read(db, owner) {
            Ok(found) => Some(found.map_or(Link::LocalOnly, |(_, link)| link)),
            Err(StoreError::Unreadable(_)) => None,
            Err(cause) => return Err(cause),
        },
        unsent: count(
            db,
            "SELECT count(*) FROM (
                 SELECT kind, object_id FROM sync_changes WHERE profile_id = ?1
                 UNION SELECT kind, object_id FROM sync_operations WHERE profile_id = ?1)",
            owner,
        )?,
        withdrawal_unsent: count(
            db,
            "SELECT count(*) FROM sync_profiles
             WHERE profile_id = ?1 AND (reviews_stop IS NOT NULL OR documents_stop = 1)",
            owner,
        )? > 0,
        owed_erasures: count(
            db,
            "SELECT count(*) FROM (
                 SELECT request_key FROM extraction_erasures WHERE profile_id = ?1
                 UNION SELECT request_key FROM extractions
                     WHERE profile_id = ?1 AND state IN ('sending', 'waiting'))",
            owner,
        )?,
    }))
}

/// Tables rattachées à un profil, lues dans la base : aucune liste à tenir à jour. Les plus
/// récentes d'abord, car elles citent les anciennes.
fn owned(db: &Connection) -> Result<Vec<String>> {
    let mut statement = db.prepare(
        "SELECT m.name FROM sqlite_schema m
         WHERE m.type = 'table' AND m.name <> 'profile_removals'
             AND EXISTS(SELECT 1 FROM pragma_table_info(m.name) WHERE name = 'profile_id')
         ORDER BY m.rowid DESC",
    )?;
    let names = statement.query_map([], |r| r.get(0))?;
    Ok(names.collect::<rusqlite::Result<_>>()?)
}

/// À appeler dans une transaction, que l'appelant valide.
fn erase(db: &Connection, owner: &ProfileId, now_utc: i64) -> Result<()> {
    // Vérifiées ensemble à la validation : l'ordre des tables ne compte pas.
    db.pragma_update(None, "defer_foreign_keys", true)?;
    let id = [owner.as_str()];
    // En premier : le journal de synchronisation part avec, et ne note pas la suite.
    db.execute("DELETE FROM account_links WHERE profile_id = ?", id)?;
    // Ce qu'un fournisseur a peut-être reçu reste à faire effacer.
    extractions::cancel(db, owner, None, now_utc)?;
    db.execute(
        "INSERT INTO orphan_erasures(analyst, request_key, reference, since_utc, next_utc)
         SELECT analyst, request_key, reference, since_utc, next_utc
         FROM extraction_erasures WHERE profile_id = ?
         ON CONFLICT DO NOTHING",
        id,
    )?;
    for table in owned(db)? {
        db.execute(&format!("DELETE FROM \"{table}\" WHERE profile_id = ?"), id)?;
    }
    db.execute("DELETE FROM profiles WHERE id = ?", id)?;
    db.execute("INSERT INTO profile_removals(profile_id) VALUES (?)", id)?;
    Ok(())
}

fn column(trace: Trace) -> &'static str {
    match trace {
        Trace::Files => "files",
        Trace::Secrets => "secrets",
        Trace::Content => "content",
    }
}

impl Removals for Store {
    type Error = StoreError;

    fn preview_removal(&self, owner: &ProfileId) -> Result<Option<Preview>> {
        preview(&*self.reading()?, owner)
    }

    fn remove_profile(&self, confirmation: &Confirmation, now_utc: i64) -> Result<Outcome<()>> {
        let shown = confirmation.preview();
        let owner = &shown.profile.id;
        let tx = self.writing()?;
        let Some(now) = preview(&tx, owner)? else {
            return Ok(Outcome::Missing);
        };
        if !shown.shows(&now) {
            return Ok(Outcome::Stale);
        }
        erase(&tx, owner, now_utc)?;
        tx.commit()?;
        Ok(Outcome::Done(()))
    }

    fn pending_traces(&self) -> Result<Vec<(ProfileId, Vec<Trace>)>> {
        let mut statement = self
            .0
            .prepare("SELECT profile_id, files, secrets, content FROM profile_removals")?;
        let rows = statement.query_map([], |r| {
            let mut left = Vec::new();
            for (at, trace) in Trace::ALL.into_iter().enumerate() {
                if r.get(at + 1)? {
                    left.push(trace);
                }
            }
            Ok((ProfileId::new(r.get::<_, String>(0)?), left))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn settle_trace(&self, removed: &ProfileId, trace: Trace) -> Result<()> {
        let tx = self.writing()?;
        tx.execute(
            &format!(
                "UPDATE profile_removals SET {} = 0 WHERE profile_id = ?",
                column(trace)
            ),
            [removed.as_str()],
        )?;
        tx.execute(
            "DELETE FROM profile_removals
             WHERE profile_id = ? AND files = 0 AND secrets = 0 AND content = 0",
            [removed.as_str()],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// `secure_delete` écrase déjà les lignes effacées, mais une page réorganisée plus tôt
    /// peut garder une ancienne copie d'une ligne : seule la réécriture la retire.
    fn compact(&self) -> Result<bool> {
        let done = self.0.execute_batch("VACUUM").and_then(|()| {
            // Sans effet hors du mode WAL, que Memora n'active pas.
            self.0
                .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| {
                    r.get::<_, i64>(0)
                })
        });
        match done {
            Ok(busy) => Ok(busy == 0),
            Err(cause) => match cause.sqlite_error_code() {
                Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked | ErrorCode::DiskFull) => {
                    Ok(false)
                }
                _ => Err(cause.into()),
            },
        }
    }

    fn due_orphans(&self, analyst: Option<&str>, now_utc: i64) -> Result<Vec<Erasure>> {
        self.0.execute(
            "DELETE FROM orphan_erasures WHERE since_utc <= ?",
            [now_utc - ERASURE_SECONDS],
        )?;
        let mut statement = self.0.prepare(&format!(
            "SELECT request_key, reference FROM orphan_erasures
             WHERE analyst = ?1 AND (next_utc <= ?2 OR next_utc > ?2 + {LONGEST_WAIT})
             ORDER BY since_utc, request_key"
        ))?;
        let due = statement.query_map(params![analyst, now_utc], |r| {
            Ok(Erasure {
                key: r.get(0)?,
                reference: r.get(1)?,
            })
        })?;
        Ok(due.collect::<rusqlite::Result<_>>()?)
    }

    fn settle_orphan(&self, analyst: &str, key: &str, retry_utc: Option<i64>) -> Result<()> {
        match retry_utc {
            None => self.0.execute(
                "DELETE FROM orphan_erasures WHERE analyst = ? AND request_key = ?",
                [analyst, key],
            ),
            Some(at) => self.0.execute(
                "UPDATE orphan_erasures SET next_utc = ? WHERE analyst = ? AND request_key = ?",
                params![at, analyst, key],
            ),
        }?;
        Ok(())
    }

    /// Mêmes règles que `due_orphans`. Sans son fournisseur, un effacement n'attend plus que
    /// son abandon.
    fn next_orphan(&self, analyst: Option<&str>, now_utc: i64) -> Result<Option<i64>> {
        Ok(self.0.query_row(
            &format!(
                "SELECT min(iif(analyst = ?1,
                     min(iif(next_utc > ?2 + {LONGEST_WAIT}, ?2, next_utc),
                         since_utc + {ERASURE_SECONDS}),
                     since_utc + {ERASURE_SECONDS})) FROM orphan_erasures"
            ),
            params![analyst, now_utc],
            |r| r.get(0),
        )?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::PathBuf};

    struct Folder(PathBuf);
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// Courant coupé au milieu de l'écriture : le fichier est déjà à moitié effacé, et le
    /// journal de SQLite rend le profil entier à l'ouverture suivante.
    #[test]
    fn a_cut_in_the_middle_of_the_writing_gives_the_whole_profile_back() {
        let name = format!("memora-removal-cut-{}", std::process::id());
        let folder = Folder(std::env::temp_dir().join(name));
        fs::create_dir_all(&folder.0).unwrap();
        let (live, cut) = (folder.0.join("a.sqlite"), folder.0.join("b.sqlite"));
        let store = Store::open(&live).unwrap();
        (store.0)
            .execute_batch(
                "INSERT INTO profiles(id, name) VALUES ('a', 'ZZA'), ('b', 'ZZB');
                 WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 400)
                 INSERT INTO documents(id, profile_id, title)
                 SELECT p.id || i, p.id, printf('%.*c', 900, 'Z') FROM n, profiles p;",
            )
            .unwrap();
        let before = fs::read(&live).unwrap();
        let owner = ProfileId::new("a");
        let tx = store.writing().unwrap();
        erase(&tx, &owner, 0).unwrap();
        // Ce qu'une coupure laisserait sur le disque à cet instant.
        tx.cache_flush().unwrap();
        let written = fs::read(&live).unwrap();
        assert!(written != before, "rien n'est encore écrit");
        fs::copy(&live, &cut).unwrap();
        fs::copy(
            folder.0.join("a.sqlite-journal"),
            folder.0.join("b.sqlite-journal"),
        )
        .unwrap();
        tx.commit().unwrap();

        let documents = |store: &Store| -> Vec<(String, i64)> {
            let sql = "SELECT p.id, count(d.id) FROM profiles p
                LEFT JOIN documents d ON d.profile_id = p.id GROUP BY p.id";
            let mut all = store.0.prepare(sql).unwrap();
            let rows = all.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
            rows.map(|row| row.unwrap()).collect()
        };
        let resumed = Store::open(&cut).unwrap();
        assert_eq!(documents(&resumed), [("a".into(), 400), ("b".into(), 400)]);
        assert_eq!(resumed.pending_traces(), Ok(vec![]));
        assert_eq!(documents(&store), [("b".into(), 400)]);
        assert_eq!(
            store.pending_traces(),
            Ok(vec![(owner, Trace::ALL.to_vec())])
        );
    }
}
