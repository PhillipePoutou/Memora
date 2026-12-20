use crate::{Profile, Profiles};
use rusqlite::{Connection, OptionalExtension, Result, Row, TransactionBehavior};
use std::path::Path;

pub struct Store(Connection);

impl Store {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let mut db = Connection::open(path)?;
        db.pragma_update(None, "foreign_keys", true)?;
        migrate(&mut db)?;
        Ok(Self(db))
    }
}

fn migrate(db: &mut Connection) -> Result<()> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let version: i64 = tx.pragma_query_value(None, "user_version", |r| r.get(0))?;
    match version {
        0 => tx.execute_batch(
            "
            CREATE TABLE profiles (
                id TEXT PRIMARY KEY NOT NULL DEFAULT (lower(hex(randomblob(16)))),
                name TEXT NOT NULL CHECK(length(trim(name)) > 0),
                version INTEGER NOT NULL DEFAULT 1 CHECK(version > 0),
                created_utc INTEGER NOT NULL DEFAULT (unixepoch())
            );
            CREATE INDEX profiles_created ON profiles(created_utc);
            PRAGMA user_version=1;",
        )?,
        1 => (),
        _ => return Err(rusqlite::Error::InvalidQuery),
    }
    tx.commit()
}

fn profile(row: &Row<'_>) -> Result<Profile> {
    Ok(Profile {
        id: row.get(0)?,
        name: row.get(1)?,
        version: row.get(2)?,
        created_utc: row.get(3)?,
    })
}

impl Profiles for Store {
    type Error = rusqlite::Error;
    fn insert(&self, name: &str) -> Result<Profile> {
        self.0.query_row(
            "INSERT INTO profiles(name) VALUES (?) RETURNING id,name,version,created_utc",
            [name],
            profile,
        )
    }
    fn load(&self, id: &str) -> Result<Option<Profile>> {
        self.0
            .query_row(
                "SELECT id,name,version,created_utc FROM profiles WHERE id=?",
                [id],
                profile,
            )
            .optional()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn migration_rolls_back_after_ddl_failure() -> Result<()> {
        let mut db = Connection::open_in_memory()?;
        db.execute_batch("CREATE TABLE old(x); CREATE INDEX profiles_created ON old(x);")?;
        assert!(migrate(&mut db).is_err());
        assert_eq!(
            db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))?,
            0
        );
        assert!(!db.table_exists(None, "profiles")?);
        db.execute_batch("DROP INDEX profiles_created;")?;
        migrate(&mut db)?;
        assert!(db.table_exists(None, "profiles")?);
        Ok(())
    }
    #[test]
    fn refuses_future_schema() -> Result<()> {
        let mut db = Connection::open_in_memory()?;
        db.pragma_update(None, "user_version", 2)?;
        assert!(migrate(&mut db).is_err());
        assert_eq!(
            db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))?,
            2
        );
        Ok(())
    }
}
