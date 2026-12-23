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
                chapter: chapter.id,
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

#[cfg(test)]
mod tests {
    use super::{super::migrations, *};
    use crate::usecases::{Error, priority};

    /// Une valeur illisible est une erreur, pas un J oublié.
    #[test]
    fn an_unreadable_exam_date_is_reported() {
        let mut db = Connection::open_in_memory().unwrap();
        migrations::run(&mut db).unwrap();
        db.execute_batch(
            "INSERT INTO profiles(id, name) VALUES ('a', 'A');
             INSERT INTO subjects(id, profile_id, name, color, icon, coefficient)
             VALUES ('m', 'a', 'Maths', '#000000', 'generic', 100);
             INSERT INTO chapters(id, profile_id, subject_id, title)
             VALUES ('c', 'a', 'm', 'Fractions');
             INSERT INTO cycles(id, profile_id, chapter_id, start_day, due_day)
             VALUES ('j', 'a', 'c', '2026-12-21', '2026-12-21');
             PRAGMA ignore_check_constraints = ON;
             INSERT INTO exams(id, profile_id, source, subject_id, kind, day, state)
             VALUES ('e', 'a', 'manual', 'm', 'test', 'plus tard', 'planned');
             INSERT INTO exam_chapters VALUES ('a', 'e', 'c')",
        )
        .unwrap();
        let store = Store::prepare(db).unwrap();
        assert_eq!(
            priority::due(&store, &ProfileId::new("a"), 1_797_854_400),
            Err(Error::Storage(StoreError::Unreadable("date")))
        );
    }
}
