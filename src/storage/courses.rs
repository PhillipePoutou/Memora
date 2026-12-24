use super::{Result, Store, StoreError, redistribution::pending_moves};
use crate::{
    domain::{
        course::{
            Chapter, ChapterDetails, ChapterId, Course, CourseDetails, CourseId, Notion,
            NotionDetails, NotionId,
        },
        cycle::{Cycle, CycleId, CycleState, Target},
        engine::{RuleVersion, Step},
        profile::{Invalid, ProfileId},
        redistribution::Origin,
        subject::{SubjectId, name_key},
    },
    usecases::courses::{Courses, Write},
};
use chrono::NaiveDate;
use rusqlite::{Connection, OptionalExtension, Row, params};
use std::collections::HashSet;

/// Table et colonnes d'un objet, dans l'ordre attendu par `decode`.
pub(super) trait Record: Sized {
    const TABLE: &'static str;
    const COLUMNS: &'static str;
    fn decode(row: &Row<'_>) -> Result<Self>;
}

impl Record for Chapter {
    const TABLE: &'static str = "chapters";
    const COLUMNS: &'static str = "id, subject_id, version, created_utc, title, description";
    fn decode(row: &Row<'_>) -> Result<Self> {
        Ok(Self {
            id: ChapterId::new(row.get::<_, String>(0)?),
            subject_id: SubjectId::new(row.get::<_, String>(1)?),
            version: row.get(2)?,
            created_utc: row.get(3)?,
            details: ChapterDetails {
                title: row.get(4)?,
                description: row.get(5)?,
            },
        })
    }
}

impl Record for Course {
    const TABLE: &'static str = "courses";
    const COLUMNS: &'static str =
        "id, chapter_id, version, created_utc, title, description, day, deadline";
    fn decode(row: &Row<'_>) -> Result<Self> {
        Ok(Self {
            id: CourseId::new(row.get::<_, String>(0)?),
            chapter_id: ChapterId::new(row.get::<_, String>(1)?),
            version: row.get(2)?,
            created_utc: row.get(3)?,
            details: CourseDetails {
                title: row.get(4)?,
                description: row.get(5)?,
                date: day(row.get(6)?)?,
                deadline: row.get::<_, Option<String>>(7)?.map(day).transpose()?,
            },
        })
    }
}

impl Record for Notion {
    const TABLE: &'static str = "notions";
    const COLUMNS: &'static str = "id, course_id, version, created_utc, title, difficult";
    fn decode(row: &Row<'_>) -> Result<Self> {
        Ok(Self {
            id: NotionId::new(row.get::<_, String>(0)?),
            course_id: CourseId::new(row.get::<_, String>(1)?),
            version: row.get(2)?,
            created_utc: row.get(3)?,
            details: NotionDetails {
                title: row.get(4)?,
                difficult: row.get(5)?,
            },
        })
    }
}

impl Record for Cycle {
    const TABLE: &'static str = "cycles";
    const COLUMNS: &'static str =
        "id, chapter_id, course_id, notion_id, start_day, state, version, created_utc,
         rule_version, step, lost_step, due_day";
    fn decode(row: &Row<'_>) -> Result<Self> {
        let ids: [Option<String>; 3] = [row.get(1)?, row.get(2)?, row.get(3)?];
        let target = match ids {
            [Some(id), None, None] => Target::Chapter(ChapterId::new(id)),
            [None, Some(id), None] => Target::Course(CourseId::new(id)),
            [None, None, Some(id)] => Target::Notion(NotionId::new(id)),
            _ => return Err(StoreError::Unreadable("cible du cycle")),
        };
        let state = match row.get::<_, String>(5)?.as_str() {
            "active" => CycleState::Active,
            "archived" => CycleState::Archived,
            _ => return Err(StoreError::Unreadable("état du cycle")),
        };
        let rules = row.get(8)?;
        let due = row.get::<_, Option<String>>(11)?.map(day).transpose()?;
        if due.is_some() != (state == CycleState::Active) {
            return Err(StoreError::Unreadable("échéance du cycle"));
        }
        Ok(Self {
            id: CycleId::new(row.get::<_, String>(0)?),
            target,
            start: day(row.get(4)?)?,
            state,
            step: step(rules, row.get(9)?)?,
            lost: row
                .get::<_, Option<i64>>(10)?
                .map(|lost| step(rules, lost))
                .transpose()?,
            due,
            version: row.get(6)?,
            created_utc: row.get(7)?,
        })
    }
}

pub(super) fn day(text: String) -> Result<NaiveDate> {
    text.parse().map_err(|_| StoreError::Unreadable("date"))
}

pub(super) fn step(rules: i64, day: i64) -> Result<Step> {
    RuleVersion::from_number(rules)
        .ok_or(StoreError::Unreadable("version des règles"))?
        .step(day)
        .ok_or(StoreError::Unreadable("palier"))
}

/// Chapitre d'une cible, et son cours si elle en désigne un ou l'une de ses
/// notions.
pub(super) fn lineage(
    db: &Connection,
    owner: &ProfileId,
    target: &Target,
) -> Result<(Chapter, Option<Course>)> {
    let course: Course = match target {
        Target::Chapter(id) => return Ok((require(db, owner, id.as_str())?, None)),
        Target::Course(id) => require(db, owner, id.as_str())?,
        Target::Notion(id) => {
            let notion: Notion = require(db, owner, id.as_str())?;
            require(db, owner, notion.course_id.as_str())?
        }
    };
    let chapter = require(db, owner, course.chapter_id.as_str())?;
    Ok((chapter, Some(course)))
}

/// Colonne de `cycles`, table de la cible et identifiant.
pub(super) fn target_parts(target: &Target) -> (&'static str, &'static str, &str) {
    match target {
        Target::Chapter(id) => ("chapter_id", Chapter::TABLE, id.as_str()),
        Target::Course(id) => ("course_id", Course::TABLE, id.as_str()),
        Target::Notion(id) => ("notion_id", Notion::TABLE, id.as_str()),
    }
}

pub(super) fn exists(db: &Connection, table: &str, owner: &ProfileId, id: &str) -> Result<bool> {
    Ok(db.query_row(
        &format!("SELECT EXISTS(SELECT 1 FROM {table} WHERE profile_id = ? AND id = ?)"),
        [owner.as_str(), id],
        |r| r.get(0),
    )?)
}

pub(super) fn read<T: Record>(db: &Connection, owner: &ProfileId, id: &str) -> Result<Option<T>> {
    db.query_row(
        &format!(
            "SELECT {} FROM {} WHERE profile_id = ? AND id = ?",
            T::COLUMNS,
            T::TABLE
        ),
        [owner.as_str(), id],
        |r| Ok(T::decode(r)),
    )
    .optional()?
    .transpose()
}

pub(super) fn require<T: Record>(db: &Connection, owner: &ProfileId, id: &str) -> Result<T> {
    read(db, owner, id)?.ok_or(StoreError::Unreadable("élément écrit"))
}

/// Objets du profil dont `column` vaut `parent`.
fn children<T: Record>(
    db: &Connection,
    owner: &ProfileId,
    column: &str,
    parent: &str,
    order: &str,
) -> Result<Vec<T>> {
    let mut statement = db.prepare(&format!(
        "SELECT {} FROM {} WHERE profile_id = ? AND {column} = ? ORDER BY {order}",
        T::COLUMNS,
        T::TABLE
    ))?;
    let mut rows = statement.query([owner.as_str(), parent])?;
    let mut records = Vec::new();
    while let Some(row) = rows.next()? {
        records.push(T::decode(row)?);
    }
    Ok(records)
}

pub(super) fn chapters_of(
    db: &Connection,
    owner: &ProfileId,
    subject: &str,
) -> Result<Vec<Chapter>> {
    children(db, owner, "subject_id", subject, "created_utc, rowid")
}

pub(super) fn courses_of(db: &Connection, owner: &ProfileId, chapter: &str) -> Result<Vec<Course>> {
    children(db, owner, "chapter_id", chapter, "day, created_utc, rowid")
}

pub(super) fn notions_of(db: &Connection, owner: &ProfileId, course: &str) -> Result<Vec<Notion>> {
    children(db, owner, "course_id", course, "position, rowid")
}

// Les titres sont comparés ici : SQLite ne met pas les lettres accentuées en
// minuscules.

fn chapter_taken(
    db: &Connection,
    owner: &ProfileId,
    subject: &SubjectId,
    title: &str,
    except: Option<&ChapterId>,
) -> Result<bool> {
    let key = name_key(title);
    Ok(chapters_of(db, owner, subject.as_str())?
        .iter()
        .any(|c| Some(&c.id) != except && name_key(&c.details.title) == key))
}

/// Deux cours d'un chapitre ne partagent pas à la fois le titre affiché et la date.
fn course_taken(
    db: &Connection,
    owner: &ProfileId,
    chapter: &Chapter,
    details: &CourseDetails,
    except: Option<&CourseId>,
) -> Result<bool> {
    let key = name_key(details.title_in(&chapter.details));
    Ok(courses_of(db, owner, chapter.id.as_str())?.iter().any(|c| {
        Some(&c.id) != except
            && c.details.date == details.date
            && name_key(c.details.title_in(&chapter.details)) == key
    }))
}

/// Un nouveau titre de chapitre change celui des cours qui le reprennent.
fn courses_collide(
    db: &Connection,
    owner: &ProfileId,
    id: &ChapterId,
    renamed: &ChapterDetails,
) -> Result<bool> {
    let mut seen = HashSet::new();
    Ok(courses_of(db, owner, id.as_str())?
        .iter()
        .any(|c| !seen.insert((c.details.date, name_key(c.details.title_in(renamed))))))
}

fn notion_taken(
    db: &Connection,
    owner: &ProfileId,
    course: &CourseId,
    title: &str,
    except: Option<&NotionId>,
) -> Result<bool> {
    let key = name_key(title);
    Ok(notions_of(db, owner, course.as_str())?
        .iter()
        .any(|n| Some(&n.id) != except && name_key(&n.details.title) == key))
}

// Insertions sans validation de transaction, pour les composer.

pub(super) fn add_chapter(
    db: &Connection,
    owner: &ProfileId,
    subject: &SubjectId,
    details: &ChapterDetails,
) -> Result<Write<Chapter>> {
    if !exists(db, "subjects", owner, subject.as_str())? {
        return Ok(Write::Missing);
    }
    if chapter_taken(db, owner, subject, &details.title, None)? {
        return Ok(Write::Refused(Invalid::DuplicateChapter));
    }
    let id: String = db.query_row(
        "INSERT INTO chapters(profile_id, subject_id, title, description)
         VALUES (?, ?, ?, ?) RETURNING id",
        params![
            owner.as_str(),
            subject.as_str(),
            details.title,
            details.description
        ],
        |r| r.get(0),
    )?;
    let chapter = require(db, owner, &id)?;
    Ok(Write::Done(chapter))
}

pub(super) fn add_course(
    db: &Connection,
    owner: &ProfileId,
    chapter: &ChapterId,
    details: &CourseDetails,
) -> Result<Write<Course>> {
    let Some(chapter) = read::<Chapter>(db, owner, chapter.as_str())? else {
        return Ok(Write::Missing);
    };
    if course_taken(db, owner, &chapter, details, None)? {
        return Ok(Write::Refused(Invalid::DuplicateCourse));
    }
    let id: String = db.query_row(
        "INSERT INTO courses(profile_id, chapter_id, title, description, day, deadline)
         VALUES (?, ?, ?, ?, ?, ?) RETURNING id",
        params![
            owner.as_str(),
            chapter.id.as_str(),
            details.title,
            details.description,
            details.date.to_string(),
            details.deadline.map(|d| d.to_string())
        ],
        |r| r.get(0),
    )?;
    let course = require(db, owner, &id)?;
    Ok(Write::Done(course))
}

/// La date d'un cours est corrigée : le J0 de ses cycles et de ceux de ses notions la
/// suit, tant que la cible n'a aucune séance validée et que ce J0 était l'ancienne date.
/// Une date choisie par l'élève (#18) est gardée si elle ne précède pas le nouveau J0 ;
/// les autres déplacements partaient de la date erronée et sont retirés.
fn restart_cycles(
    db: &Connection,
    owner: &ProfileId,
    course: &CourseId,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<()> {
    let mut statement = db.prepare(
        "SELECT id, version FROM cycles c
         WHERE profile_id = ?1 AND state = 'active' AND start_day = ?3
             AND (course_id = ?2 OR notion_id IN
                 (SELECT id FROM notions WHERE profile_id = ?1 AND course_id = ?2))
             AND NOT EXISTS(SELECT 1 FROM cycles o
                 JOIN cycle_results r ON r.profile_id = o.profile_id AND r.cycle_id = o.id
                 WHERE o.profile_id = ?1 AND o.course_id IS c.course_id
                     AND o.notion_id IS c.notion_id)",
    )?;
    let found = statement
        .query_map(
            params![owner.as_str(), course.as_str(), from.to_string()],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)),
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (id, version) in found {
        let cycle = CycleId::new(id);
        let kept = pending_moves(db, owner, &cycle)?
            .pop()
            .filter(|last| last.origin == Origin::Manual && last.to >= to);
        let key = [owner.as_str(), cycle.as_str()];
        db.execute(
            "DELETE FROM review_moves WHERE profile_id = ? AND cycle_id = ?",
            key,
        )?;
        let due = kept.map_or(to, |last| last.to);
        if let Some(last) = kept.filter(|last| last.to != to) {
            db.execute(
                "INSERT INTO review_moves(profile_id, cycle_id, cycle_version, origin,
                     from_day, to_day)
                 VALUES (?, ?, ?, 'manual', ?, ?)",
                params![
                    owner.as_str(),
                    cycle.as_str(),
                    last.cycle_version,
                    to.to_string(),
                    last.to.to_string()
                ],
            )?;
        }
        db.execute(
            "UPDATE cycles SET start_day = ?, due_day = ?, version = version + 1
             WHERE profile_id = ? AND id = ?",
            params![
                to.to_string(),
                due.to_string(),
                owner.as_str(),
                cycle.as_str()
            ],
        )?;
        // La séance commencée suit, avec son score et ses cases.
        db.execute(
            "UPDATE reviews SET cycle_version = cycle_version + 1
             WHERE profile_id = ? AND cycle_id = ? AND cycle_version = ?
                 AND request_key IS NULL",
            params![owner.as_str(), cycle.as_str(), version],
        )?;
    }
    Ok(())
}

pub(super) fn add_notion(
    db: &Connection,
    owner: &ProfileId,
    course: &CourseId,
    details: &NotionDetails,
) -> Result<Write<Notion>> {
    if !exists(db, Course::TABLE, owner, course.as_str())? {
        return Ok(Write::Missing);
    }
    if notion_taken(db, owner, course, &details.title, None)? {
        return Ok(Write::Refused(Invalid::DuplicateNotion));
    }
    let id: String = db.query_row(
        "INSERT INTO notions(profile_id, course_id, position, title, difficult)
         VALUES (?1, ?2,
             (SELECT coalesce(max(position) + 1, 0) FROM notions
              WHERE profile_id = ?1 AND course_id = ?2),
             ?3, ?4)
         RETURNING id",
        params![
            owner.as_str(),
            course.as_str(),
            details.title,
            details.difficult
        ],
        |r| r.get(0),
    )?;
    let notion = require(db, owner, &id)?;
    Ok(Write::Done(notion))
}

pub(super) fn add_cycle(
    db: &Connection,
    owner: &ProfileId,
    target: &Target,
    start: NaiveDate,
    rules: RuleVersion,
) -> Result<Write<Cycle>> {
    let (column, table, target_id) = target_parts(target);
    if !exists(db, table, owner, target_id)? {
        return Ok(Write::Missing);
    }
    let active: bool = db.query_row(
        &format!(
            "SELECT EXISTS(SELECT 1 FROM cycles
             WHERE profile_id = ? AND {column} = ? AND state = 'active')"
        ),
        [owner.as_str(), target_id],
        |r| r.get(0),
    )?;
    if active {
        return Ok(Write::Refused(Invalid::ActiveCycle));
    }
    let first = rules.first();
    let id: String = db.query_row(
        &format!(
            "INSERT INTO cycles(profile_id, {column}, start_day, due_day, rule_version, step)
             VALUES (?1, ?2, ?3, ?3, ?4, ?5) RETURNING id"
        ),
        params![
            owner.as_str(),
            target_id,
            start.to_string(),
            first.rules().number(),
            first.day()
        ],
        |r| r.get(0),
    )?;
    // Il reprend les cycles déjà finis de cette cible (#44).
    db.execute(
        &format!(
            "INSERT INTO cycle_links(profile_id, cycle_id, previous_id)
             SELECT profile_id, ?2, id FROM cycles
             WHERE profile_id = ?1 AND {column} = ?3 AND id <> ?2"
        ),
        [owner.as_str(), &id, target_id],
    )?;
    let cycle = require(db, owner, &id)?;
    Ok(Write::Done(cycle))
}

impl Store {
    /// Valide la transaction seulement si l'écriture aboutit.
    pub(super) fn committed<T>(
        &self,
        write: impl FnOnce(&Connection) -> Result<Write<T>>,
    ) -> Result<Write<T>> {
        let tx = self.writing()?;
        let written = write(&tx)?;
        if matches!(written, Write::Done(_)) {
            tx.commit()?;
        }
        Ok(written)
    }
}

impl Courses for Store {
    type Error = StoreError;

    fn insert_chapter(
        &self,
        owner: &ProfileId,
        subject: &SubjectId,
        details: &ChapterDetails,
    ) -> Result<Write<Chapter>> {
        self.committed(|tx| add_chapter(tx, owner, subject, details))
    }

    fn load_chapter(&self, owner: &ProfileId, id: &ChapterId) -> Result<Option<Chapter>> {
        read(&self.0, owner, id.as_str())
    }

    fn list_chapters(
        &self,
        owner: &ProfileId,
        subject: &SubjectId,
    ) -> Result<Option<Vec<Chapter>>> {
        let tx = self.reading()?;
        if !exists(&tx, "subjects", owner, subject.as_str())? {
            return Ok(None);
        }
        chapters_of(&tx, owner, subject.as_str()).map(Some)
    }

    fn update_chapter(
        &self,
        owner: &ProfileId,
        id: &ChapterId,
        version: i64,
        details: &ChapterDetails,
    ) -> Result<Write<Chapter>> {
        let tx = self.writing()?;
        let Some(current) = read::<Chapter>(&tx, owner, id.as_str())? else {
            return Ok(Write::Missing);
        };
        if current.version != version {
            return Ok(Write::Stale);
        }
        if current.details == *details {
            return Ok(Write::Done(current));
        }
        if chapter_taken(&tx, owner, &current.subject_id, &details.title, Some(id))? {
            return Ok(Write::Refused(Invalid::DuplicateChapter));
        }
        if courses_collide(&tx, owner, id, details)? {
            return Ok(Write::Refused(Invalid::DuplicateCourse));
        }
        tx.execute(
            "UPDATE chapters SET title = ?, description = ?, version = version + 1
             WHERE profile_id = ? AND id = ?",
            params![
                details.title,
                details.description,
                owner.as_str(),
                id.as_str()
            ],
        )?;
        let chapter = require(&tx, owner, id.as_str())?;
        tx.commit()?;
        Ok(Write::Done(chapter))
    }

    fn insert_course(
        &self,
        owner: &ProfileId,
        chapter: &ChapterId,
        details: &CourseDetails,
    ) -> Result<Write<Course>> {
        self.committed(|tx| add_course(tx, owner, chapter, details))
    }

    fn load_course(&self, owner: &ProfileId, id: &CourseId) -> Result<Option<Course>> {
        read(&self.0, owner, id.as_str())
    }

    fn list_courses(&self, owner: &ProfileId, chapter: &ChapterId) -> Result<Option<Vec<Course>>> {
        let tx = self.reading()?;
        if !exists(&tx, Chapter::TABLE, owner, chapter.as_str())? {
            return Ok(None);
        }
        courses_of(&tx, owner, chapter.as_str()).map(Some)
    }

    fn update_course(
        &self,
        owner: &ProfileId,
        id: &CourseId,
        version: i64,
        details: &CourseDetails,
    ) -> Result<Write<Course>> {
        let tx = self.writing()?;
        let Some(current) = read::<Course>(&tx, owner, id.as_str())? else {
            return Ok(Write::Missing);
        };
        if current.version != version {
            return Ok(Write::Stale);
        }
        if current.details == *details {
            return Ok(Write::Done(current));
        }
        let chapter = require(&tx, owner, current.chapter_id.as_str())?;
        if course_taken(&tx, owner, &chapter, details, Some(id))? {
            return Ok(Write::Refused(Invalid::DuplicateCourse));
        }
        tx.execute(
            "UPDATE courses SET title = ?, description = ?, day = ?, deadline = ?, version = version + 1
             WHERE profile_id = ? AND id = ?",
            params![
                details.title,
                details.description,
                details.date.to_string(),
                details.deadline.map(|d| d.to_string()),
                owner.as_str(),
                id.as_str()
            ],
        )?;
        if current.details.date != details.date {
            restart_cycles(&tx, owner, id, current.details.date, details.date)?;
        }
        let course = require(&tx, owner, id.as_str())?;
        tx.commit()?;
        Ok(Write::Done(course))
    }

    fn insert_notion(
        &self,
        owner: &ProfileId,
        course: &CourseId,
        details: &NotionDetails,
    ) -> Result<Write<Notion>> {
        self.committed(|tx| add_notion(tx, owner, course, details))
    }

    fn list_notions(&self, owner: &ProfileId, course: &CourseId) -> Result<Option<Vec<Notion>>> {
        let tx = self.reading()?;
        if !exists(&tx, Course::TABLE, owner, course.as_str())? {
            return Ok(None);
        }
        notions_of(&tx, owner, course.as_str()).map(Some)
    }

    fn update_notion(
        &self,
        owner: &ProfileId,
        id: &NotionId,
        version: i64,
        details: &NotionDetails,
    ) -> Result<Write<Notion>> {
        let tx = self.writing()?;
        let Some(current) = read::<Notion>(&tx, owner, id.as_str())? else {
            return Ok(Write::Missing);
        };
        if current.version != version {
            return Ok(Write::Stale);
        }
        if current.details == *details {
            return Ok(Write::Done(current));
        }
        if notion_taken(&tx, owner, &current.course_id, &details.title, Some(id))? {
            return Ok(Write::Refused(Invalid::DuplicateNotion));
        }
        tx.execute(
            "UPDATE notions SET title = ?, difficult = ?, version = version + 1
             WHERE profile_id = ? AND id = ?",
            params![
                details.title,
                details.difficult,
                owner.as_str(),
                id.as_str()
            ],
        )?;
        let notion = require(&tx, owner, id.as_str())?;
        tx.commit()?;
        Ok(Write::Done(notion))
    }

    fn reorder_notions(
        &self,
        owner: &ProfileId,
        course: &CourseId,
        version: i64,
        order: &[NotionId],
    ) -> Result<Write<Course>> {
        let tx = self.writing()?;
        let Some(current) = read::<Course>(&tx, owner, course.as_str())? else {
            return Ok(Write::Missing);
        };
        if current.version != version {
            return Ok(Write::Stale);
        }
        let saved: Vec<NotionId> = notions_of(&tx, owner, course.as_str())?
            .into_iter()
            .map(|n| n.id)
            .collect();
        let known: HashSet<&NotionId> = saved.iter().collect();
        let asked: HashSet<&NotionId> = order.iter().collect();
        // Une notion répétée, étrangère ou oubliée.
        if asked.len() != order.len() || asked != known {
            return Ok(Write::Refused(Invalid::NotionOrder));
        }
        if saved == order {
            return Ok(Write::Done(current));
        }
        for (position, id) in (0_i64..).zip(order) {
            tx.execute(
                "UPDATE notions SET position = ? WHERE profile_id = ? AND id = ?",
                params![position, owner.as_str(), id.as_str()],
            )?;
        }
        tx.execute(
            "UPDATE courses SET version = version + 1 WHERE profile_id = ? AND id = ?",
            [owner.as_str(), course.as_str()],
        )?;
        let course = require(&tx, owner, course.as_str())?;
        tx.commit()?;
        Ok(Write::Done(course))
    }

    fn insert_cycle(
        &self,
        owner: &ProfileId,
        target: &Target,
        start: NaiveDate,
    ) -> Result<Write<Cycle>> {
        self.committed(|tx| add_cycle(tx, owner, target, start, RuleVersion::CURRENT))
    }

    fn load_cycle(&self, owner: &ProfileId, id: &CycleId) -> Result<Option<Cycle>> {
        read(&self.0, owner, id.as_str())
    }

    fn list_cycles(&self, owner: &ProfileId, target: &Target) -> Result<Option<Vec<Cycle>>> {
        let (column, table, target_id) = target_parts(target);
        let tx = self.reading()?;
        if !exists(&tx, table, owner, target_id)? {
            return Ok(None);
        }
        children(&tx, owner, column, target_id, "created_utc, rowid").map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::{super::migrations, *};
    use crate::{
        domain::subject::{PALETTE, SubjectDetails},
        usecases::{Error, courses as usecases, subjects},
    };

    const DAY: &str = "2026-12-21";

    /// Base au schéma `schema`, avec deux profils.
    fn open(schema: usize) -> Connection {
        let mut db = Connection::open_in_memory().unwrap();
        migrations::run_first(&mut db, schema).unwrap();
        db.execute_batch("INSERT INTO profiles(id, name) VALUES ('a', 'A'), ('b', 'B')")
            .unwrap();
        db
    }

    fn filled(store: &Store) -> (ProfileId, SubjectId, ChapterId, CourseId, NotionId) {
        let a = ProfileId::new("a");
        let subject = subjects::create(store, &a, SubjectDetails::new("Maths", PALETTE[0]))
            .unwrap()
            .id;
        let chapter =
            usecases::create_chapter(store, &a, &subject, ChapterDetails::new("Fractions"))
                .unwrap()
                .id;
        let details = CourseDetails::new(DAY.parse().unwrap());
        let course = usecases::create_course(store, &a, &chapter, details)
            .unwrap()
            .id;
        let notion = usecases::add_notion(store, &a, &course, NotionDetails::new("Somme"))
            .unwrap()
            .id;
        (a, subject, chapter, course, notion)
    }

    #[test]
    fn subjects_from_the_previous_schema_can_receive_chapters() {
        let db = open(4);
        db.execute_batch(
            "INSERT INTO subjects(id, profile_id, name, color, icon, coefficient)
             VALUES ('m', 'a', 'Maths', '#000000', 'generic', 100)",
        )
        .unwrap();
        let store = Store::prepare(db).unwrap();
        let (a, subject) = (ProfileId::new("a"), SubjectId::new("m"));
        let details = ChapterDetails::new("Fractions");
        assert!(usecases::create_chapter(&store, &a, &subject, details).is_ok());
    }

    #[test]
    fn courses_from_the_previous_schema_stay_without_deadline() {
        let db = open(5);
        db.execute_batch(
            "INSERT INTO subjects(id, profile_id, name, color, icon, coefficient)
             VALUES ('m', 'a', 'Maths', '#000000', 'generic', 100);
             INSERT INTO chapters(id, profile_id, subject_id, title)
             VALUES ('c', 'a', 'm', 'Fractions');
             INSERT INTO courses(id, profile_id, chapter_id, day)
             VALUES ('s', 'a', 'c', '2026-12-21')",
        )
        .unwrap();
        let store = Store::prepare(db).unwrap();
        let course = usecases::course(&store, &ProfileId::new("a"), &CourseId::new("s")).unwrap();
        assert_eq!(course.details, CourseDetails::new(DAY.parse().unwrap()));
    }

    /// Les contraintes tiennent sans passer par les cas d'usage.
    #[test]
    fn the_database_refuses_cross_profile_links_and_invalid_cycles() {
        let store = Store::prepare(open(5)).unwrap();
        let (_, subject, chapter, course, notion) = filled(&store);
        let run = |sql: &str, values: &[&str]| {
            store
                .0
                .execute(sql, rusqlite::params_from_iter(values))
                .map_err(|e| e.to_string())
        };
        let refused = |sql: &str, values: &[&str], constraint: &str| {
            let error = run(sql, values).expect_err(sql);
            assert!(error.contains(constraint), "{sql} : {error}");
        };
        for (sql, parent) in [
            (
                "INSERT INTO chapters(profile_id, subject_id, title) VALUES ('b', ?, 'x')",
                subject.as_str(),
            ),
            (
                "INSERT INTO courses(profile_id, chapter_id, day) VALUES ('b', ?, '2026-12-21')",
                chapter.as_str(),
            ),
            (
                "INSERT INTO notions(profile_id, course_id, position, title, difficult)
                 VALUES ('b', ?, 0, 'x', 0)",
                course.as_str(),
            ),
            (
                "INSERT INTO cycles(profile_id, chapter_id, start_day)
                 VALUES ('b', ?, '2026-12-21')",
                chapter.as_str(),
            ),
            (
                "INSERT INTO cycles(profile_id, course_id, start_day)
                 VALUES ('b', ?, '2026-12-21')",
                course.as_str(),
            ),
            (
                "INSERT INTO cycles(profile_id, notion_id, start_day)
                 VALUES ('b', ?, '2026-12-21')",
                notion.as_str(),
            ),
        ] {
            refused(sql, &[parent], "FOREIGN KEY");
        }
        refused(
            "INSERT INTO cycles(profile_id, start_day) VALUES ('a', '2026-12-21')",
            &[],
            "CHECK",
        );
        refused(
            "INSERT INTO cycles(profile_id, chapter_id, course_id, start_day)
             VALUES ('a', ?, ?, '2026-12-21')",
            &[chapter.as_str(), course.as_str()],
            "CHECK",
        );
        refused(
            "UPDATE courses SET day = ?",
            &["2026-02-30"],
            "CHECK constraint",
        );

        for (column, id) in [
            ("chapter_id", chapter.as_str()),
            ("course_id", course.as_str()),
            ("notion_id", notion.as_str()),
        ] {
            let insert = format!(
                "INSERT INTO cycles(profile_id, {column}, start_day)
                 VALUES ('a', ?, '2026-12-21')"
            );
            run(&insert, &[id]).unwrap();
            refused(&insert, &[id], "UNIQUE");
            // Un cycle archivé reste, et ne compte plus comme actif.
            run(
                &format!("UPDATE cycles SET state = 'archived' WHERE {column} = ?"),
                &[id],
            )
            .unwrap();
            run(&insert, &[id]).unwrap();
        }
    }

    #[test]
    fn an_archived_cycle_stays_readable_beside_the_active_one() {
        let store = Store::prepare(open(5)).unwrap();
        let (a, _, _, course, _) = filled(&store);
        let target = Target::Course(course);
        let day = DAY.parse().unwrap();
        let first = usecases::open_cycle(&store, &a, &target, day).unwrap();
        store
            .0
            .execute("UPDATE cycles SET state = 'archived', due_day = NULL", [])
            .unwrap();
        let second = usecases::open_cycle(&store, &a, &target, day).unwrap();
        let states: Vec<_> = usecases::cycles(&store, &a, &target)
            .unwrap()
            .into_iter()
            .map(|c| (c.id, c.state))
            .collect();
        assert_eq!(
            states,
            [
                (first.id, CycleState::Archived),
                (second.id, CycleState::Active)
            ]
        );
    }

    #[test]
    fn a_failed_reorder_keeps_the_saved_order_and_version() {
        let store = Store::prepare(open(5)).unwrap();
        let (a, _, _, course, first) = filled(&store);
        let second = usecases::add_notion(&store, &a, &course, NotionDetails::new("Produit"))
            .unwrap()
            .id;
        let before = usecases::notions(&store, &a, &course).unwrap();
        let version = usecases::course(&store, &a, &course).unwrap().version;
        // La panne survient après le déplacement des notions.
        store
            .0
            .execute_batch(
                "CREATE TRIGGER panne BEFORE UPDATE ON courses
                 BEGIN SELECT RAISE(ABORT, 'panne'); END",
            )
            .unwrap();
        let result = usecases::reorder_notions(&store, &a, &course, version, &[second, first]);
        assert!(matches!(result, Err(Error::Storage(_))));
        assert_eq!(usecases::notions(&store, &a, &course).unwrap(), before);
    }
}
