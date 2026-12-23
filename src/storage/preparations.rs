use super::{
    Result, Store, StoreError, capacity,
    courses::{day, require},
    exams::read_exam,
    history, planning,
    priority::difficult,
    redistribution, subjects,
};
use crate::{
    domain::{
        course::{Chapter, ChapterId},
        cycle::{CycleId, Target},
        exam::{ExamId, ExamState},
        preparation::{
            Need, PREPARATION_DAYS, Preparation, PreparationId, Proposal, Scheduled, Situation,
            Topic, propose,
        },
        profile::{Invalid, ProfileId},
    },
    usecases::{
        courses::Write,
        preparations::{Outcome, Preparations},
    },
};
use chrono::NaiveDate;
use rusqlite::{Connection, Params, params};

impl Preparations for Store {
    type Error = StoreError;

    fn propose_preparations(
        &self,
        owner: &ProfileId,
        exam: &ExamId,
        today: NaiveDate,
    ) -> Result<Option<Proposal>> {
        Ok(situation(&*self.reading()?, owner, exam, today)?.map(propose))
    }

    fn apply_preparations(
        &self,
        owner: &ProfileId,
        proposal: &Proposal,
        today: NaiveDate,
    ) -> Result<Write<Outcome>> {
        self.committed(|db| {
            let Some(situation) = situation(db, owner, &proposal.exam, today)? else {
                return Ok(Write::Missing);
            };
            let current = propose(situation);
            if current != *proposal {
                return Ok(Write::Done(Outcome::Outdated(current)));
            }
            let mut delete =
                db.prepare("DELETE FROM preparations WHERE profile_id = ? AND id = ?")?;
            let mut insert = db.prepare(
                "INSERT INTO preparations(profile_id, exam_id, chapter_id, day)
                 VALUES (?, ?, ?, ?)",
            )?;
            for plan in &current.chapters {
                for removed in &plan.removed {
                    delete.execute([owner.as_str(), removed.id.as_str()])?;
                }
                for slot in plan.slots.iter().filter(|slot| slot.kept.is_none()) {
                    insert.execute([
                        owner.as_str(),
                        current.exam.as_str(),
                        plan.chapter.as_str(),
                        &slot.date.to_string(),
                    ])?;
                }
            }
            let saved = of_exam(db, owner, &current.exam)?;
            Ok(Write::Done(Outcome::Applied(saved)))
        })
    }

    fn list_preparations(
        &self,
        owner: &ProfileId,
        exam: &ExamId,
    ) -> Result<Option<Vec<Preparation>>> {
        let tx = self.reading()?;
        if read_exam(&tx, owner, exam.as_str())?.is_none() {
            return Ok(None);
        }
        of_exam(&tx, owner, exam).map(Some)
    }

    fn complete_preparation(
        &self,
        owner: &ProfileId,
        id: &PreparationId,
        today: NaiveDate,
    ) -> Result<Write<Preparation>> {
        self.committed(|db| {
            let found = select(
                db,
                "p.profile_id = ? AND p.id = ?",
                [owner.as_str(), id.as_str()],
            )?;
            let Some(mut preparation) = found.into_iter().next() else {
                return Ok(Write::Missing);
            };
            if preparation.done.is_none() {
                if preparation.day(today).is_none() {
                    return Ok(Write::Refused(Invalid::PastExam));
                }
                db.execute(
                    "UPDATE preparations SET done_day = ? WHERE profile_id = ? AND id = ?",
                    [&today.to_string(), owner.as_str(), id.as_str()],
                )?;
                preparation.done = Some(today);
            }
            Ok(Write::Done(preparation))
        })
    }
}

/// Retire les préparations qu'un contrôle corrigé rend impossibles : toutes s'il est
/// annulé, sinon celles à faire qui ne sont plus dans les jours qui le précèdent, dont le chapitre est sorti
/// du programme, ou dont le résultat est déjà reçu.
pub(super) fn settle(db: &Connection, owner: &ProfileId, exam: &ExamId) -> Result<()> {
    db.execute(
        "DELETE FROM preparations AS p WHERE p.profile_id = ?1 AND p.exam_id = ?2 AND EXISTS(
             SELECT 1 FROM exams e WHERE e.profile_id = p.profile_id AND e.id = p.exam_id
                 AND (e.state = 'cancelled' OR (p.done_day IS NULL AND (
                     e.outcome IS NOT NULL OR p.day >= e.day OR p.day < date(e.day, ?3) OR NOT EXISTS(
                         SELECT 1 FROM exam_chapters l WHERE l.profile_id = p.profile_id
                             AND l.exam_id = p.exam_id AND l.chapter_id = p.chapter_id)))))",
        [
            owner.as_str(),
            exam.as_str(),
            &format!("-{PREPARATION_DAYS} days"),
        ],
    )?;
    Ok(())
}

/// Préparations à faire de tous les contrôles, avec leur jour, retards compris.
pub(super) fn pending(
    db: &Connection,
    owner: &ProfileId,
    today: NaiveDate,
) -> Result<Vec<(NaiveDate, Preparation)>> {
    let found = select(
        db,
        "p.profile_id = ? AND p.done_day IS NULL",
        [owner.as_str()],
    )?;
    let dated = found.into_iter().filter_map(|p| Some((p.day(today)?, p)));
    Ok(dated.collect())
}

/// Préparations faites de `first` à `last` compris, et toutes celles à faire.
pub(super) fn scheduled(
    db: &Connection,
    owner: &ProfileId,
    first: NaiveDate,
    last: NaiveDate,
) -> Result<Vec<Scheduled>> {
    let found = select(
        db,
        "p.profile_id = ? AND (p.done_day IS NULL OR p.done_day BETWEEN ? AND ?)",
        [owner.as_str(), &first.to_string(), &last.to_string()],
    )?;
    let scheduled = found.into_iter().map(|preparation| {
        let chapter: Chapter = require(db, owner, preparation.chapter.as_str())?;
        let subject = subjects::require(db, owner, &chapter.subject_id)?.details;
        Ok(Scheduled {
            subject_name: subject.name,
            subject_icon: subject.icon,
            subject_color: subject.color,
            chapter_title: chapter.details.title,
            cycles: cycles_of(db, owner, &preparation.chapter)?,
            preparation,
        })
    });
    scheduled.collect()
}

pub(super) fn of_exam(
    db: &Connection,
    owner: &ProfileId,
    exam: &ExamId,
) -> Result<Vec<Preparation>> {
    select(
        db,
        "p.profile_id = ? AND p.exam_id = ?",
        [owner.as_str(), exam.as_str()],
    )
}

fn select(db: &Connection, filter: &str, values: impl Params) -> Result<Vec<Preparation>> {
    let mut statement = db.prepare(&format!(
        "SELECT p.id, p.exam_id, e.day, p.chapter_id, p.day, p.done_day
         FROM preparations p JOIN exams e ON e.profile_id = p.profile_id AND e.id = p.exam_id
         WHERE {filter} ORDER BY p.day, p.created_utc, p.rowid"
    ))?;
    let mut rows = statement.query(values)?;
    let mut found = Vec::new();
    while let Some(row) = rows.next()? {
        found.push(Preparation {
            id: PreparationId::new(row.get::<_, String>(0)?),
            exam: ExamId::new(row.get::<_, String>(1)?),
            exam_date: day(row.get(2)?)?,
            chapter: ChapterId::new(row.get::<_, String>(3)?),
            date: day(row.get(4)?)?,
            done: row.get::<_, Option<String>>(5)?.map(day).transpose()?,
        });
    }
    Ok(found)
}

/// Cycles actifs ou finis d'un chapitre, de ses cours et de leurs notions.
fn cycles_of(db: &Connection, owner: &ProfileId, chapter: &ChapterId) -> Result<Vec<CycleId>> {
    let mut statement = db.prepare(
        "SELECT k.id FROM cycles k
         LEFT JOIN notions n ON n.profile_id = k.profile_id AND n.id = k.notion_id
         LEFT JOIN courses c ON c.profile_id = k.profile_id
             AND c.id = coalesce(k.course_id, n.course_id)
         WHERE k.profile_id = ? AND coalesce(k.chapter_id, c.chapter_id) = ?
         ORDER BY k.created_utc, k.rowid",
    )?;
    let mut rows = statement.query(params![owner.as_str(), chapter.as_str()])?;
    let mut cycles = Vec::new();
    while let Some(row) = rows.next()? {
        cycles.push(CycleId::new(row.get::<_, String>(0)?));
    }
    Ok(cycles)
}

fn situation(
    db: &Connection,
    owner: &ProfileId,
    exam: &ExamId,
    today: NaiveDate,
) -> Result<Option<Situation>> {
    let Some(exam) = read_exam(db, owner, exam.as_str())? else {
        return Ok(None);
    };
    let accepted = of_exam(db, owner, &exam.id)?;
    let mut topics = Vec::new();
    for id in exam.details.chapters {
        let chapter: Chapter = require(db, owner, id.as_str())?;
        let entries = history::entries(db, owner, &exam.details.subject, Some(&id))?;
        let target = Target::Chapter(id.clone());
        topics.push(Topic {
            title: chapter.details.title,
            need: Need::new(difficult(db, owner, &target)?, &entries),
            cycles: cycles_of(db, owner, &id)?,
            preparations: accepted
                .iter()
                .filter(|p| p.chapter == id)
                .cloned()
                .collect(),
            chapter: id,
        });
    }
    let settings = capacity::read(db, owner)?.ok_or(StoreError::Unreadable("plafonds"))?;
    let elsewhere = select(
        db,
        "p.profile_id = ? AND p.exam_id <> ?",
        [owner.as_str(), exam.id.as_str()],
    )?;
    let (done, pending): (Vec<_>, Vec<_>) = elsewhere.into_iter().partition(|p| p.done.is_some());
    let dated = |found: Vec<Preparation>| {
        let dated = found.into_iter();
        dated
            .filter_map(|p| Some((p.day(today)?, p.chapter)))
            .collect()
    };
    Ok(Some(Situation {
        today,
        exam_version: exam.version,
        exam_date: exam.details.date,
        awaited: exam.details.state == ExamState::Planned && exam.details.outcome.is_none(),
        topics,
        capacity: settings.capacity,
        open: planning::open(db, owner)?,
        others: dated(pending),
        done_elsewhere: dated(done),
        reserved: redistribution::destinations(db, owner, today, &exam.id)?,
        exam: exam.id,
    }))
}

#[cfg(test)]
mod tests {
    use super::{super::migrations, *};
    use crate::usecases::{Error, preparations::for_exam};

    /// Les données d'un schéma antérieur restent, les contraintes tiennent sans passer
    /// par les cas d'usage.
    #[test]
    fn an_upgraded_database_refuses_impossible_preparations() {
        let mut db = Connection::open_in_memory().unwrap();
        migrations::run_first(&mut db, 15).unwrap();
        db.execute_batch(
            "INSERT INTO profiles(id, name) VALUES ('a', 'A'), ('b', 'B');
             INSERT INTO subjects(id, profile_id, name, color, icon, coefficient)
             VALUES ('m', 'a', 'Maths', '#000000', 'generic', 100);
             INSERT INTO chapters(id, profile_id, subject_id, title)
             VALUES ('c', 'a', 'm', 'Fractions');
             INSERT INTO exams(id, profile_id, source, subject_id, kind, day, state)
             VALUES ('e', 'a', 'manual', 'm', 'test', '2026-12-31', 'planned');
             INSERT INTO exam_chapters VALUES ('a', 'e', 'c')",
        )
        .unwrap();
        let store = Store::prepare(db).unwrap();
        for (values, constraint) in [
            ("'a', 'e', 'c', '2026-02-30', NULL", "CHECK"),
            ("'a', 'e', 'c', '2026-12-30', 'hier'", "CHECK"),
            ("'a', 'e', 'c', NULL, NULL", "NOT NULL"),
            ("'b', 'e', 'c', '2026-12-30', NULL", "FOREIGN KEY"),
            ("'a', 'x', 'c', '2026-12-30', NULL", "FOREIGN KEY"),
            ("'a', 'e', 'x', '2026-12-30', NULL", "FOREIGN KEY"),
        ] {
            let sql = format!(
                "INSERT INTO preparations(profile_id, exam_id, chapter_id, day, done_day)
                 VALUES ({values})"
            );
            let error = store.0.execute(&sql, []).expect_err(values).to_string();
            assert!(error.contains(constraint), "{values} : {error}");
        }
        let (a, exam) = (ProfileId::new("a"), ExamId::new("e"));
        assert_eq!(for_exam(&store, &a, &exam), Ok(vec![]));
        let sql = "PRAGMA ignore_check_constraints = ON;
             INSERT INTO preparations(profile_id, exam_id, chapter_id, day)
             VALUES ('a', 'e', 'c', 'demain')";
        store.0.execute_batch(sql).unwrap();
        assert_eq!(
            for_exam(&store, &a, &exam),
            Err(Error::Storage(StoreError::Unreadable("date")))
        );
    }
}
