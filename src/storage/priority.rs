use super::{
    Result, Store, StoreError,
    courses::{Record, day, lineage},
    planning::card,
};
use crate::{
    domain::{
        cycle::{Cycle, Target},
        history::Ratio,
        profile::ProfileId,
    },
    usecases::priority::{Due, Priorities},
};
use chrono::NaiveDate;
use rusqlite::{Connection, params};

impl Priorities for Store {
    type Error = StoreError;

    fn load_due(&self, owner: &ProfileId, today: NaiveDate) -> Result<Vec<Due>> {
        let tx = self.reading()?;
        let mut statement = tx.prepare(&format!(
            "SELECT {} FROM cycles WHERE profile_id = ? AND state = 'active' AND due_day <= ?",
            Cycle::COLUMNS
        ))?;
        let mut rows = statement.query(params![owner.as_str(), today.to_string()])?;
        let mut due = Vec::new();
        while let Some(row) = rows.next()? {
            let cycle = Cycle::decode(row)?;
            let card = card(&tx, owner, &cycle)?;
            let chapter = lineage(&tx, owner, &cycle.target)?.0;
            due.push(Due {
                subject: chapter.subject_id,
                difficult: difficult(&tx, owner, &cycle.target)?,
                exam: next_exam(&tx, owner, chapter.id.as_str(), today)?,
                card,
                cycle,
            });
        }
        Ok(due)
    }
}

/// Notions difficiles sur les notions de la cible.
fn difficult(db: &Connection, owner: &ProfileId, target: &Target) -> Result<Ratio> {
    let (from, id) = match target {
        Target::Notion(id) => (
            "notions n WHERE n.profile_id = ?1 AND n.id = ?2",
            id.as_str(),
        ),
        Target::Course(id) => (
            "notions n WHERE n.profile_id = ?1 AND n.course_id = ?2",
            id.as_str(),
        ),
        Target::Chapter(id) => (
            "courses c JOIN notions n ON n.profile_id = c.profile_id AND n.course_id = c.id
             WHERE c.profile_id = ?1 AND c.chapter_id = ?2",
            id.as_str(),
        ),
    };
    let sql = format!("SELECT coalesce(sum(n.difficult), 0), count(*) FROM {from}");
    Ok(db.query_row(&sql, [owner.as_str(), id], |r| {
        Ok(Ratio {
            count: r.get(0)?,
            total: r.get(1)?,
        })
    })?)
}

fn next_exam(
    db: &Connection,
    owner: &ProfileId,
    chapter: &str,
    today: NaiveDate,
) -> Result<Option<NaiveDate>> {
    let found: Option<String> = db.query_row(
        "SELECT min(e.day) FROM exam_chapters l
         JOIN exams e ON e.profile_id = l.profile_id AND e.id = l.exam_id
         WHERE l.profile_id = ? AND l.chapter_id = ? AND e.state = 'planned'
             AND e.outcome IS NULL AND e.day >= ?",
        params![owner.as_str(), chapter, today.to_string()],
        |r| r.get(0),
    )?;
    found.map(day).transpose()
}
