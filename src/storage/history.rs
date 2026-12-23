use super::{
    Result, Store, StoreError,
    courses::{day, exists, read, step},
};
use crate::{
    domain::{
        course::{Chapter, ChapterId, CourseId, NotionId},
        cycle::{CycleId, Target},
        engine::{Attempt, Score},
        history::{Entry, Ratio},
        profile::ProfileId,
        subject::SubjectId,
    },
    usecases::history::Histories,
};
use rusqlite::{Row, params};

/// Seule une séance terminée donne sa checklist : le moteur peut faire avancer un
/// cycle à côté d'une séance restée ouverte.
const QUERY: &str = "
    SELECT ch.id, co.id, c.chapter_id, c.course_id, c.notion_id,
        r.cycle_id, r.cycle_version, r.day, r.rule_version, r.step, r.score, r.due_day,
        count(i.notion_id), coalesce(sum(i.checked), 0)
    FROM cycle_results r
    JOIN cycles c ON c.profile_id = r.profile_id AND c.id = r.cycle_id
    LEFT JOIN notions n ON n.profile_id = c.profile_id AND n.id = c.notion_id
    LEFT JOIN courses co ON co.profile_id = c.profile_id
        AND co.id = coalesce(c.course_id, n.course_id)
    JOIN chapters ch ON ch.profile_id = c.profile_id
        AND ch.id = coalesce(c.chapter_id, co.chapter_id)
    LEFT JOIN reviews v ON v.profile_id = r.profile_id AND v.cycle_id = r.cycle_id
        AND v.cycle_version = r.cycle_version AND v.request_key IS NOT NULL
    LEFT JOIN review_items i ON i.profile_id = v.profile_id AND i.review_id = v.id
    WHERE r.profile_id = ?1 AND ch.subject_id = ?2 AND (?3 IS NULL OR ch.id = ?3)
    GROUP BY r.id
    ORDER BY r.day, r.created_utc, r.cycle_id, r.cycle_version";

impl Histories for Store {
    type Error = StoreError;

    fn load_history(
        &self,
        owner: &ProfileId,
        subject: &SubjectId,
        chapter: Option<&ChapterId>,
    ) -> Result<Option<Vec<Entry>>> {
        let tx = self.reading()?;
        if !exists(&tx, "subjects", owner, subject.as_str())? {
            return Ok(None);
        }
        if let Some(chapter) = chapter {
            let found = read::<Chapter>(&tx, owner, chapter.as_str())?;
            if found.is_none_or(|c| c.subject_id != *subject) {
                return Ok(None);
            }
        }
        let mut statement = tx.prepare(QUERY)?;
        let mut rows = statement.query(params![
            owner.as_str(),
            subject.as_str(),
            chapter.map(ChapterId::as_str)
        ])?;
        let mut entries = Vec::new();
        while let Some(row) = rows.next()? {
            entries.push(entry(subject, row)?);
        }
        Ok(Some(entries))
    }
}

fn entry(subject: &SubjectId, row: &Row<'_>) -> Result<Entry> {
    let course: Option<String> = row.get(1)?;
    let ids: [Option<String>; 3] = [row.get(2)?, row.get(3)?, row.get(4)?];
    let target = match ids {
        [Some(id), None, None] => Target::Chapter(ChapterId::new(id)),
        [None, Some(id), None] => Target::Course(CourseId::new(id)),
        [None, None, Some(id)] => Target::Notion(NotionId::new(id)),
        _ => return Err(StoreError::Unreadable("cible du cycle")),
    };
    let total: u32 = row.get(12)?;
    Ok(Entry {
        subject: subject.clone(),
        chapter: ChapterId::new(row.get::<_, String>(0)?),
        course: course.map(CourseId::new),
        target,
        cycle: CycleId::new(row.get::<_, String>(5)?),
        cycle_version: row.get(6)?,
        attempt: Attempt {
            date: day(row.get(7)?)?,
            step: step(row.get(8)?, row.get(9)?)?,
            score: Score::new(row.get(10)?).map_err(|_| StoreError::Unreadable("score"))?,
        },
        due: row.get::<_, Option<String>>(11)?.map(day).transpose()?,
        checklist: match total {
            0 => None,
            total => Some(Ratio {
                count: row.get(13)?,
                total,
            }),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::{super::migrations, *};
    use crate::usecases::history;

    /// Les dates prévues déjà connaissables sont reprises, les autres restent
    /// absentes.
    #[test]
    fn results_from_the_previous_schema_get_the_due_date_that_is_known() {
        let mut db = rusqlite::Connection::open_in_memory().unwrap();
        migrations::run_first(&mut db, 9).unwrap();
        db.execute_batch(
            "INSERT INTO profiles(id, name) VALUES ('a', 'A');
             INSERT INTO subjects(id, profile_id, name, color, icon, coefficient)
             VALUES ('m', 'a', 'Maths', '#000000', 'generic', 100);
             INSERT INTO chapters(id, profile_id, subject_id, title)
             VALUES ('c', 'a', 'm', 'Fractions');
             INSERT INTO cycles(id, profile_id, chapter_id, start_day, step, version, due_day)
             VALUES ('j', 'a', 'c', '2026-12-21', 7, 4, '2026-12-30');
             INSERT INTO cycle_results(profile_id, cycle_id, cycle_version, day,
                 rule_version, step, threshold, score)
             VALUES ('a', 'j', 1, '2026-12-23', 1, 0, 0, 0),
                    ('a', 'j', 2, '2026-12-25', 1, 1, 50, 80),
                    ('a', 'j', 3, '2026-12-28', 1, 3, 60, 80);
             INSERT INTO reviews(profile_id, cycle_id, cycle_version, score, request_key,
                 reason, next_step, next_due)
             VALUES ('a', 'j', 1, 0, 'k', 'learned', 1, '2026-12-24')",
        )
        .unwrap();
        let store = Store::prepare(db).unwrap();
        let read = history::read(&store, &ProfileId::new("a"), &SubjectId::new("m"), None);
        let dues: Vec<_> = read
            .unwrap()
            .entries
            .iter()
            .map(|e| e.due.map(|due| due.to_string()))
            .collect();
        // J0 : la date initiale. J1 : la suite de la séance. J3 : inconnue.
        assert_eq!(
            dues,
            [Some("2026-12-21".into()), Some("2026-12-24".into()), None]
        );
    }
}
