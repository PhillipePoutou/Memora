use super::{Result, Store, StoreError};
use crate::{
    domain::{
        profile::ProfileId,
        subject::{Coefficient, Difficulty, IconId, Subject, SubjectDetails, SubjectId, name_key},
    },
    usecases::subjects::{Subjects, Write},
};
use rusqlite::{Connection, OptionalExtension, Row, params};

const COLUMNS: &str =
    "id, version, created_utc, name, color, icon, teacher, coefficient, difficulty";

impl Subjects for Store {
    type Error = StoreError;

    fn insert_subject(&self, owner: &ProfileId, details: &SubjectDetails) -> Result<Write> {
        let tx = self.writing()?;
        let written = add(&tx, owner, details)?;
        if matches!(written, Write::Done(_)) {
            tx.commit()?;
        }
        Ok(written)
    }

    fn load_subject(&self, owner: &ProfileId, id: &SubjectId) -> Result<Option<Subject>> {
        read(&self.0, owner, id)
    }

    fn list_subjects(&self, owner: &ProfileId) -> Result<Option<Vec<Subject>>> {
        let tx = self.reading()?;
        if !owner_exists(&tx, owner)? {
            return Ok(None);
        }
        Ok(Some(all(&tx, owner)?))
    }

    fn update_subject(
        &self,
        owner: &ProfileId,
        id: &SubjectId,
        version: i64,
        details: &SubjectDetails,
    ) -> Result<Write> {
        let tx = self.writing()?;
        let Some(current) = read(&tx, owner, id)? else {
            return Ok(Write::Missing);
        };
        if current.version != version {
            return Ok(Write::Stale);
        }
        if current.details == *details {
            return Ok(Write::Done(current));
        }
        if name_taken(&tx, owner, &details.name, Some(id))? {
            return Ok(Write::Duplicate);
        }
        tx.execute(
            "UPDATE subjects SET name = ?, color = ?, icon = ?, teacher = ?, coefficient = ?,
                 difficulty = ?, version = version + 1
             WHERE profile_id = ? AND id = ?",
            params![
                details.name,
                details.color.to_string(),
                details.icon.as_str(),
                details.teacher,
                details.coefficient.hundredths(),
                details.difficulty.map(Difficulty::level),
                owner.as_str(),
                id.as_str(),
            ],
        )?;
        let subject = require(&tx, owner, id)?;
        tx.commit()?;
        Ok(Write::Done(subject))
    }
}

pub(super) fn add(db: &Connection, owner: &ProfileId, details: &SubjectDetails) -> Result<Write> {
    if !owner_exists(db, owner)? {
        return Ok(Write::Missing);
    }
    if name_taken(db, owner, &details.name, None)? {
        return Ok(Write::Duplicate);
    }
    let id = db.query_row(
        "INSERT INTO subjects(profile_id, name, color, icon, teacher, coefficient, difficulty)
         VALUES (?, ?, ?, ?, ?, ?, ?) RETURNING id",
        params![
            owner.as_str(),
            details.name,
            details.color.to_string(),
            details.icon.as_str(),
            details.teacher,
            details.coefficient.hundredths(),
            details.difficulty.map(Difficulty::level),
        ],
        |r| r.get(0).map(|id: String| SubjectId::new(id)),
    )?;
    let subject = require(db, owner, &id)?;
    Ok(Write::Done(subject))
}

pub(super) fn all(db: &Connection, owner: &ProfileId) -> Result<Vec<Subject>> {
    let mut statement = db.prepare(&format!(
        "SELECT {COLUMNS} FROM subjects WHERE profile_id = ? ORDER BY created_utc, rowid"
    ))?;
    let mut rows = statement.query([owner.as_str()])?;
    let mut subjects = Vec::new();
    while let Some(row) = rows.next()? {
        subjects.push(decode(row)?);
    }
    Ok(subjects)
}

fn owner_exists(db: &Connection, owner: &ProfileId) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM profiles WHERE id = ?)",
        [owner.as_str()],
        |r| r.get(0),
    )?)
}

/// Comparaison faite ici : SQLite ne met pas les lettres accentuées en minuscules.
fn name_taken(
    db: &Connection,
    owner: &ProfileId,
    name: &str,
    except: Option<&SubjectId>,
) -> Result<bool> {
    let key = name_key(name);
    let mut statement = db.prepare("SELECT id, name FROM subjects WHERE profile_id = ?")?;
    let mut rows = statement.query([owner.as_str()])?;
    while let Some(row) = rows.next()? {
        let id: String = row.get(0)?;
        if except.is_none_or(|e| e.as_str() != id) && name_key(&row.get::<_, String>(1)?) == key {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(super) fn require(db: &Connection, owner: &ProfileId, id: &SubjectId) -> Result<Subject> {
    read(db, owner, id)?.ok_or(StoreError::Unreadable("matière"))
}

fn read(db: &Connection, owner: &ProfileId, id: &SubjectId) -> Result<Option<Subject>> {
    db.query_row(
        &format!("SELECT {COLUMNS} FROM subjects WHERE profile_id = ? AND id = ?"),
        [owner.as_str(), id.as_str()],
        |r| Ok(decode(r)),
    )
    .optional()?
    .transpose()
}

/// Lit une ligne dans l'ordre de `COLUMNS`.
fn decode(row: &Row<'_>) -> Result<Subject> {
    let color: String = row.get(4)?;
    let difficulty: Option<u8> = row.get(8)?;
    Ok(Subject {
        id: SubjectId::new(row.get::<_, String>(0)?),
        version: row.get(1)?,
        created_utc: row.get(2)?,
        details: SubjectDetails {
            name: row.get(3)?,
            color: color
                .parse()
                .map_err(|_| StoreError::Unreadable("couleur"))?,
            icon: IconId::stored(row.get(5)?),
            teacher: row.get(6)?,
            coefficient: Coefficient::from_hundredths(row.get(7)?)
                .map_err(|_| StoreError::Unreadable("coefficient"))?,
            difficulty: difficulty
                .map(Difficulty::new)
                .transpose()
                .map_err(|_| StoreError::Unreadable("difficulté"))?,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::{super::migrations, *};
    use crate::{domain::subject::PALETTE, usecases::subjects as usecases};

    fn open(schema: usize) -> Connection {
        let mut db = Connection::open_in_memory().unwrap();
        migrations::run_first(&mut db, schema).unwrap();
        db.execute_batch("INSERT INTO profiles(id, name) VALUES ('a', 'A'), ('b', 'B')")
            .unwrap();
        db
    }

    #[test]
    fn profiles_from_the_previous_schema_can_add_subjects() {
        let store = Store::prepare(open(2)).unwrap();
        let owner = ProfileId::new("a");
        assert_eq!(usecases::list(&store, &owner), Ok(vec![]));
        let details = SubjectDetails::new("Histoire", PALETTE[0]);
        assert!(usecases::create(&store, &owner, details).is_ok());
    }

    #[test]
    fn an_unknown_stored_icon_is_kept_and_blocks_nothing() {
        let store = Store::prepare(open(3)).unwrap();
        let a = ProfileId::new("a");
        let subject =
            usecases::create(&store, &a, SubjectDetails::new("Maths", PALETTE[0])).unwrap();
        store
            .0
            .execute("UPDATE subjects SET icon = 'Math_01'", [])
            .unwrap();
        assert_eq!(usecases::list(&store, &a).unwrap().len(), 1);
        let saved = usecases::recolor(&store, &a, &subject.id, subject.version, "#000000").unwrap();
        assert_eq!(saved.details.icon.as_str(), "Math_01");
    }

    #[test]
    fn failed_write_keeps_the_last_saved_subject() {
        let store = Store::prepare(open(3)).unwrap();
        let a = ProfileId::new("a");
        let subject =
            usecases::create(&store, &a, SubjectDetails::new("Maths", PALETTE[0])).unwrap();
        store
            .0
            .execute_batch(
                "CREATE TRIGGER panne BEFORE UPDATE ON subjects
                 BEGIN SELECT RAISE(ABORT, 'panne'); END",
            )
            .unwrap();
        let result = usecases::recolor(&store, &a, &subject.id, subject.version, "#000000");
        assert!(matches!(result, Err(crate::usecases::Error::Storage(_))));
        assert_eq!(store.load_subject(&a, &subject.id).unwrap(), Some(subject));
    }
}
