use super::{
    Result, Store, StoreError,
    courses::{day, require},
};
use crate::{
    domain::{
        archive::{ArchivedCycle, Filter},
        course::{ChapterId, CourseId},
        cycle::CycleId,
        engine::RuleVersion,
        profile::ProfileId,
        review::ReviewId,
        subject::SubjectId,
    },
    usecases::archives::Archives,
};
use rusqlite::{Connection, params};

/// Dernier palier d'un entretien.
const LAST_DAY: u16 = 100;

/// J finis du profil, rattachés à leur chapitre quelle que soit leur cible.
/// Le dernier résultat date la fin du cycle.
const QUERY: &str = "
    WITH finished AS (
        SELECT y.id, y.rowid AS created, h.subject_id, h.id AS chapter_id,
            c.id AS course_id,
            (SELECT r.day FROM cycle_results r
             WHERE r.profile_id = y.profile_id AND r.cycle_id = y.id
             ORDER BY r.cycle_version DESC LIMIT 1) AS day
        FROM cycles y
        LEFT JOIN notions n ON n.profile_id = y.profile_id AND n.id = y.notion_id
        LEFT JOIN courses c ON c.profile_id = y.profile_id
            AND c.id = coalesce(y.course_id, n.course_id)
        JOIN chapters h ON h.profile_id = y.profile_id
            AND h.id = coalesce(y.chapter_id, c.chapter_id)
        WHERE y.profile_id = ?1 AND y.state = 'archived'
            -- Un entretien quitté pour une reprise n'est pas un J fini.
            AND (y.rule_version <> ?6 OR EXISTS(SELECT 1 FROM cycle_results r
                WHERE r.profile_id = y.profile_id AND r.cycle_id = y.id
                    AND r.step = ?7 AND r.score >= r.threshold))
    )
    SELECT id, subject_id, chapter_id, course_id, day FROM finished
    WHERE (?2 IS NULL OR id = ?2)
        AND (?3 IS NULL OR CAST(substr(day, 1, 4) AS INTEGER) = ?3)
        AND (?4 IS NULL OR subject_id = ?4)
        AND (?5 IS NULL OR chapter_id = ?5)
    ORDER BY day DESC, created DESC";

pub(super) fn select(
    db: &Connection,
    owner: &ProfileId,
    id: Option<&CycleId>,
    filter: &Filter,
) -> Result<Vec<ArchivedCycle>> {
    let mut statement = db.prepare(QUERY)?;
    let mut rows = statement.query(params![
        owner.as_str(),
        id.map(CycleId::as_str),
        filter.year,
        filter.subject.as_ref().map(SubjectId::as_str),
        filter.chapter.as_ref().map(ChapterId::as_str),
        RuleVersion::MAINTENANCE.number(),
        LAST_DAY,
    ])?;
    let mut entries = Vec::new();
    while let Some(row) = rows.next()? {
        entries.push(ArchivedCycle {
            cycle: require(db, owner, &row.get::<_, String>(0)?)?,
            subject_id: SubjectId::new(row.get::<_, String>(1)?),
            chapter_id: ChapterId::new(row.get::<_, String>(2)?),
            course_id: row.get::<_, Option<String>>(3)?.map(CourseId::new),
            finished_on: row.get::<_, Option<String>>(4)?.map(day).transpose()?,
        });
    }
    Ok(entries)
}

impl Archives for Store {
    type Error = StoreError;

    fn list_archived(&self, owner: &ProfileId, filter: &Filter) -> Result<Vec<ArchivedCycle>> {
        let tx = self.reading()?;
        select(&tx, owner, None, filter)
    }

    fn load_archived(&self, owner: &ProfileId, id: &CycleId) -> Result<Option<ArchivedCycle>> {
        let tx = self.reading()?;
        Ok(select(&tx, owner, Some(id), &Filter::default())?.pop())
    }

    fn list_finished_reviews(&self, owner: &ProfileId, id: &CycleId) -> Result<Vec<ReviewId>> {
        let mut statement = self.0.prepare(
            "SELECT id FROM reviews
             WHERE profile_id = ? AND cycle_id = ? AND request_key IS NOT NULL
             ORDER BY cycle_version",
        )?;
        let ids = statement.query_map([owner.as_str(), id.as_str()], |r| {
            r.get::<_, String>(0).map(ReviewId::new)
        })?;
        Ok(ids.collect::<std::result::Result<_, _>>()?)
    }
}
