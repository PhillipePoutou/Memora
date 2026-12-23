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
use rusqlite::{Connection, Row, params};

/// Part de la matière et descend par les index jusqu'aux résultats : `CROSS JOIN`
/// impose cet ordre à SQLite. Seule une séance terminée donne sa checklist : le
/// moteur peut faire avancer un cycle à côté d'une séance restée ouverte.
const QUERY: &str = "
    WITH chosen AS (
        SELECT profile_id, id FROM chapters
        WHERE profile_id = ?1 AND subject_id = ?2 AND (?3 IS NULL OR id = ?3)
    ),
    followed(profile_id, cycle_id, chapter_id, course_id) AS (
        SELECT c.profile_id, c.id, ch.id, NULL
        FROM chosen ch
        CROSS JOIN cycles c ON c.profile_id = ch.profile_id AND c.chapter_id = ch.id
        UNION ALL
        SELECT c.profile_id, c.id, ch.id, co.id
        FROM chosen ch
        CROSS JOIN courses co ON co.profile_id = ch.profile_id AND co.chapter_id = ch.id
        CROSS JOIN cycles c ON c.profile_id = co.profile_id AND c.course_id = co.id
        UNION ALL
        SELECT c.profile_id, c.id, ch.id, co.id
        FROM chosen ch
        CROSS JOIN courses co ON co.profile_id = ch.profile_id AND co.chapter_id = ch.id
        CROSS JOIN notions n ON n.profile_id = co.profile_id AND n.course_id = co.id
        CROSS JOIN cycles c ON c.profile_id = n.profile_id AND c.notion_id = n.id
    )
    SELECT f.chapter_id, f.course_id, c.chapter_id, c.course_id, c.notion_id,
        r.cycle_id, r.cycle_version, r.day, r.rule_version, r.step, r.score, r.due_day,
        count(i.notion_id), coalesce(sum(i.checked), 0)
    FROM followed f
    CROSS JOIN cycles c ON c.profile_id = f.profile_id AND c.id = f.cycle_id
    CROSS JOIN cycle_results r ON r.profile_id = f.profile_id AND r.cycle_id = f.cycle_id
    LEFT JOIN reviews v ON v.profile_id = r.profile_id AND v.cycle_id = r.cycle_id
        AND v.cycle_version = r.cycle_version AND v.request_key IS NOT NULL
    LEFT JOIN review_items i ON i.profile_id = v.profile_id AND i.review_id = v.id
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
        entries(&tx, owner, subject, chapter).map(Some)
    }
}

/// Séances validées, par date. Vide si la matière n'est pas dans ce profil.
pub(super) fn entries(
    db: &Connection,
    owner: &ProfileId,
    subject: &SubjectId,
    chapter: Option<&ChapterId>,
) -> Result<Vec<Entry>> {
    // En cache : la sauvegarde la rejoue pour chaque matière (#42).
    let mut statement = db.prepare_cached(QUERY)?;
    let mut rows = statement.query(params![
        owner.as_str(),
        subject.as_str(),
        chapter.map(ChapterId::as_str)
    ])?;
    let mut entries = Vec::new();
    while let Some(row) = rows.next()? {
        entries.push(entry(subject, row)?);
    }
    Ok(entries)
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

    /// Aucun résultat d'une autre matière n'est parcouru.
    #[test]
    fn results_are_reached_from_the_subject_through_indexes() {
        let mut db = rusqlite::Connection::open_in_memory().unwrap();
        migrations::run(&mut db).unwrap();
        let mut statement = db.prepare(&format!("EXPLAIN QUERY PLAN {QUERY}")).unwrap();
        let plan: Vec<String> = statement
            .query_map(params!["a", "m", None::<&str>], |r| r.get(3))
            .unwrap()
            .map(|line| line.unwrap())
            .collect();
        let results = plan.iter().find(|line| line.starts_with("SEARCH r "));
        assert!(
            results.is_some_and(|line| line.contains("(profile_id=? AND cycle_id=?)")),
            "{plan:#?}"
        );
        assert!(
            plan.iter().any(|line| line.contains("chapters_subject")),
            "{plan:#?}"
        );
    }

    /// Les dates prévues déjà connaissables sont reprises, les autres restent
    /// absentes.
    #[test]
    fn results_from_the_previous_schema_get_the_due_date_that_is_known() {
        let mut db = rusqlite::Connection::open_in_memory().unwrap();
        migrations::run_first(&mut db, 10).unwrap();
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
