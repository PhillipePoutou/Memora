use super::{
    Result, Store, StoreError,
    courses::{day, read, require, step},
    engine::record,
    subjects,
};
use crate::{
    domain::{
        course::{Chapter, Course, Notion, NotionId},
        cycle::{Cycle, CycleId, CycleState, Target},
        engine::{Attempt, LearnerProfile, NextReview, Reason, Score, next_step},
        new_course::RequestKey,
        profile::{Invalid, ProfileId},
        review::{Finished, Item, Review, ReviewId, Sheet, Status},
    },
    usecases::{courses::Write, review::Reviews},
};
use chrono::{Datelike, NaiveDate};
use rusqlite::{Connection, OptionalExtension, params};

impl Reviews for Store {
    type Error = StoreError;

    fn open_review(
        &self,
        owner: &ProfileId,
        cycle: &CycleId,
        today: NaiveDate,
    ) -> Result<Write<(Sheet, Review)>> {
        self.committed(|db| {
            let Some(cycle) = read::<Cycle>(db, owner, cycle.as_str())? else {
                return Ok(Write::Missing);
            };
            let (CycleState::Active, Some(due)) = (cycle.state, cycle.due) else {
                return Ok(Write::Refused(Invalid::FinishedCycle));
            };
            let current: Option<String> = db
                .query_row(
                    "SELECT id FROM reviews
                     WHERE profile_id = ? AND cycle_id = ? AND cycle_version = ?",
                    params![owner.as_str(), cycle.id.as_str(), cycle.version],
                    |r| r.get(0),
                )
                .optional()?;
            let id = match current {
                Some(id) => id,
                None if today < due => return Ok(Write::Refused(Invalid::EarlyReview)),
                None => {
                    // Le cycle a avancé sans la séance restée ouverte : son score
                    // et ses cases ne serviront plus.
                    db.execute(
                        "DELETE FROM reviews
                         WHERE profile_id = ? AND cycle_id = ? AND request_key IS NULL",
                        [owner.as_str(), cycle.id.as_str()],
                    )?;
                    db.query_row(
                        "INSERT INTO reviews(profile_id, cycle_id, cycle_version)
                         VALUES (?, ?, ?) RETURNING id",
                        params![owner.as_str(), cycle.id.as_str(), cycle.version],
                        |r| r.get(0),
                    )?
                }
            };
            let sheet = sheet(db, owner, &cycle, due, today)?;
            let review = load(db, owner, &id)?.ok_or(StoreError::Unreadable("séance"))?;
            Ok(Write::Done((sheet, review.review)))
        })
    }

    fn load_review(&self, owner: &ProfileId, id: &ReviewId) -> Result<Option<Review>> {
        let tx = self.reading()?;
        Ok(load(&tx, owner, id.as_str())?.map(|stored| stored.review))
    }

    fn confirm_score(
        &self,
        owner: &ProfileId,
        id: &ReviewId,
        score: Score,
    ) -> Result<Write<Review>> {
        self.committed(|db| {
            let (review, cycle) = done!(editable(db, owner, id));
            match review.score {
                Some(confirmed) if confirmed == score => return Ok(Write::Done(review)),
                Some(_) => return Ok(Write::Refused(Invalid::ConfirmedScore)),
                None => {}
            }
            db.execute(
                "UPDATE reviews SET score = ?, version = version + 1
                 WHERE profile_id = ? AND id = ?",
                params![score.percent(), owner.as_str(), id.as_str()],
            )?;
            snapshot(db, owner, id, &cycle.target)?;
            reread(db, owner, id)
        })
    }

    fn check_item(
        &self,
        owner: &ProfileId,
        id: &ReviewId,
        notion: &NotionId,
        checked: bool,
    ) -> Result<Write<Review>> {
        self.committed(|db| {
            let (review, _) = done!(editable(db, owner, id));
            let Some(item) = review.items.iter().find(|i| i.notion_id == *notion) else {
                return Ok(Write::Missing);
            };
            if item.checked == checked {
                return Ok(Write::Done(review));
            }
            db.execute(
                "UPDATE review_items SET checked = ?
                 WHERE profile_id = ? AND review_id = ? AND notion_id = ?",
                params![checked, owner.as_str(), id.as_str(), notion.as_str()],
            )?;
            db.execute(
                "UPDATE reviews SET version = version + 1 WHERE profile_id = ? AND id = ?",
                [owner.as_str(), id.as_str()],
            )?;
            reread(db, owner, id)
        })
    }

    fn flag_item(
        &self,
        owner: &ProfileId,
        id: &ReviewId,
        notion: &NotionId,
        difficult: bool,
    ) -> Result<Write<Review>> {
        self.committed(|db| {
            let (review, _) = done!(editable(db, owner, id));
            if !review.items.iter().any(|i| i.notion_id == *notion) {
                return Ok(Write::Missing);
            }
            db.execute(
                "UPDATE notions SET difficult = ?1, version = version + 1
                 WHERE profile_id = ?2 AND id = ?3 AND difficult <> ?1",
                params![difficult, owner.as_str(), notion.as_str()],
            )?;
            reread(db, owner, id)
        })
    }

    fn finish_review(
        &self,
        owner: &ProfileId,
        id: &ReviewId,
        version: i64,
        key: &RequestKey,
        today: NaiveDate,
    ) -> Result<Write<Finished>> {
        // Le verrou pris avant de chercher la clé départage deux validations
        // simultanées.
        self.committed(|db| {
            let submitted: Option<String> = db
                .query_row(
                    "SELECT id FROM reviews WHERE profile_id = ? AND request_key = ?",
                    [owner.as_str(), key.as_str()],
                    |r| r.get(0),
                )
                .optional()?;
            if let Some(submitted) = submitted {
                // Une clé ne valide pas une seconde séance.
                return if submitted == id.as_str() {
                    finished(db, owner, id).map(Write::Done)
                } else {
                    Ok(Write::Stale)
                };
            }
            let (review, cycle) = done!(editable(db, owner, id));
            if review.version != version {
                return Ok(Write::Stale);
            }
            let Some(score) = review.score else {
                return Ok(Write::Refused(Invalid::MissingRecallScore));
            };
            let neutral = LearnerProfile::Neutral;
            let transition = match next_step(&cycle, today, score, neutral, &[]) {
                Ok(transition) => transition,
                Err(cause) => return Ok(Write::Refused(cause)),
            };
            let next = transition.next;
            if next.is_some_and(|n| !(1..=9999).contains(&n.due.year())) {
                return Ok(Write::Refused(Invalid::Date));
            }
            record(db, owner, &cycle, &transition)?;
            db.execute(
                "UPDATE reviews SET request_key = ?, reason = ?, next_step = ?,
                     next_lost = ?, next_due = ?, version = version + 1
                 WHERE profile_id = ? AND id = ?",
                params![
                    key.as_str(),
                    reason_name(transition.reason),
                    next.map(|n| n.step.day()),
                    next.and_then(|n| n.lost).map(|s| s.day()),
                    next.map(|n| n.due.to_string()),
                    owner.as_str(),
                    id.as_str()
                ],
            )?;
            finished(db, owner, id).map(Write::Done)
        })
    }
}

/// Séance enregistrée et la version du cycle qu'elle révise.
struct Stored {
    review: Review,
    cycle_version: i64,
}

fn load(db: &Connection, owner: &ProfileId, id: &str) -> Result<Option<Stored>> {
    let row = db
        .query_row(
            "SELECT cycle_id, cycle_version, version, score, request_key IS NOT NULL
             FROM reviews WHERE profile_id = ? AND id = ?",
            [owner.as_str(), id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, Option<i64>>(3)?,
                    r.get::<_, bool>(4)?,
                ))
            },
        )
        .optional()?;
    let Some((cycle, cycle_version, version, score, finished)) = row else {
        return Ok(None);
    };
    let mut statement = db.prepare(
        "SELECT i.notion_id, i.title, i.checked, n.difficult
         FROM review_items i
         JOIN notions n ON n.profile_id = i.profile_id AND n.id = i.notion_id
         WHERE i.profile_id = ? AND i.review_id = ? ORDER BY i.position",
    )?;
    let mut rows = statement.query([owner.as_str(), id])?;
    let mut items = Vec::new();
    while let Some(row) = rows.next()? {
        items.push(Item {
            notion_id: NotionId::new(row.get::<_, String>(0)?),
            title: row.get(1)?,
            checked: row.get(2)?,
            difficult: row.get(3)?,
        });
    }
    Ok(Some(Stored {
        review: Review {
            id: ReviewId::new(id),
            cycle_id: CycleId::new(cycle),
            version,
            score: score.map(stored_score).transpose()?,
            items,
            finished,
        },
        cycle_version,
    }))
}

/// La séance et son cycle, si elle peut encore changer.
fn editable(db: &Connection, owner: &ProfileId, id: &ReviewId) -> Result<Write<(Review, Cycle)>> {
    let Some(stored) = load(db, owner, id.as_str())? else {
        return Ok(Write::Missing);
    };
    let cycle: Cycle = require(db, owner, stored.review.cycle_id.as_str())?;
    if stored.review.finished || cycle.version != stored.cycle_version {
        return Ok(Write::Stale);
    }
    Ok(Write::Done((stored.review, cycle)))
}

fn reread(db: &Connection, owner: &ProfileId, id: &ReviewId) -> Result<Write<Review>> {
    let stored = load(db, owner, id.as_str())?.ok_or(StoreError::Unreadable("séance"))?;
    Ok(Write::Done(stored.review))
}

/// Notions de la cible, cases vierges : celles d'un cours dans leur ordre, celles
/// d'un chapitre cours après cours, ou la seule notion suivie.
fn snapshot(db: &Connection, owner: &ProfileId, id: &ReviewId, target: &Target) -> Result<()> {
    let (filter, target) = match target {
        Target::Chapter(chapter) => ("c.chapter_id", chapter.as_str()),
        Target::Course(course) => ("c.id", course.as_str()),
        Target::Notion(notion) => ("n.id", notion.as_str()),
    };
    db.execute(
        &format!(
            "INSERT INTO review_items(profile_id, review_id, notion_id, position, title)
             SELECT n.profile_id, ?1, n.id,
                 row_number() OVER (
                     ORDER BY c.day, c.created_utc, c.rowid, n.position, n.rowid
                 ) - 1,
                 n.title
             FROM notions n
             JOIN courses c ON c.profile_id = n.profile_id AND c.id = n.course_id
             WHERE n.profile_id = ?2 AND {filter} = ?3"
        ),
        [id.as_str(), owner.as_str(), target],
    )?;
    Ok(())
}

fn sheet(
    db: &Connection,
    owner: &ProfileId,
    cycle: &Cycle,
    due: NaiveDate,
    today: NaiveDate,
) -> Result<Sheet> {
    let (chapter, course): (Chapter, Option<Course>) = match &cycle.target {
        Target::Chapter(id) => (require(db, owner, id.as_str())?, None),
        Target::Course(id) => {
            let course: Course = require(db, owner, id.as_str())?;
            (
                require(db, owner, course.chapter_id.as_str())?,
                Some(course),
            )
        }
        Target::Notion(id) => {
            let notion: Notion = require(db, owner, id.as_str())?;
            let course: Course = require(db, owner, notion.course_id.as_str())?;
            (
                require(db, owner, course.chapter_id.as_str())?,
                Some(course),
            )
        }
    };
    let subject = subjects::require(db, owner, &chapter.subject_id)?.details;
    let late = (today - due).num_days();
    Ok(Sheet {
        subject_name: subject.name,
        subject_icon: subject.icon,
        subject_color: subject.color,
        step: cycle.step,
        status: if late > 0 {
            Status::Late { days: late }
        } else {
            Status::Due
        },
        recovering: cycle.lost.is_some(),
        chapter_title: chapter.details.title,
        description: course
            .and_then(|c| c.details.description)
            .or(chapter.details.description),
    })
}

fn stored_score(percent: i64) -> Result<Score> {
    Score::new(percent).map_err(|_| StoreError::Unreadable("score"))
}

/// Relit une séance terminée, telle qu'elle a été validée.
fn finished(db: &Connection, owner: &ProfileId, id: &ReviewId) -> Result<Finished> {
    let review = load(db, owner, id.as_str())?
        .ok_or(StoreError::Unreadable("séance"))?
        .review;
    let (date, rules, day_of_step, score, reason, next_step, next_lost, next_due) = db.query_row(
        "SELECT a.day, a.rule_version, a.step, a.score,
             r.reason, r.next_step, r.next_lost, r.next_due
         FROM reviews r
         JOIN cycle_results a ON a.profile_id = r.profile_id
             AND a.cycle_id = r.cycle_id AND a.cycle_version = r.cycle_version
         WHERE r.profile_id = ? AND r.id = ?",
        [owner.as_str(), id.as_str()],
        |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, Option<i64>>(5)?,
                r.get::<_, Option<i64>>(6)?,
                r.get::<_, Option<String>>(7)?,
            ))
        },
    )?;
    let next = match (next_step, next_due) {
        (Some(next), Some(due)) => Some(NextReview {
            step: step(rules, next)?,
            due: day(due)?,
            lost: next_lost.map(|lost| step(rules, lost)).transpose()?,
        }),
        _ => None,
    };
    Ok(Finished {
        review,
        attempt: Attempt {
            date: day(date)?,
            step: step(rules, day_of_step)?,
            score: stored_score(score)?,
        },
        reason: REASONS
            .into_iter()
            .find(|r| reason_name(*r) == reason)
            .ok_or(StoreError::Unreadable("motif"))?,
        next,
    })
}

const REASONS: [Reason; 6] = [
    Reason::Learned,
    Reason::Forgotten,
    Reason::BelowThreshold,
    Reason::Recovering,
    Reason::Passed,
    Reason::Finished,
];

fn reason_name(reason: Reason) -> &'static str {
    match reason {
        Reason::Learned => "learned",
        Reason::Forgotten => "forgotten",
        Reason::BelowThreshold => "below_threshold",
        Reason::Recovering => "recovering",
        Reason::Passed => "passed",
        Reason::Finished => "finished",
    }
}

#[cfg(test)]
mod tests {
    use super::{super::migrations, *};
    use crate::usecases::{Error, review};

    /// Base du schéma précédent, avec un cycle en cours et un cours de deux notions.
    fn upgraded() -> (Store, ProfileId) {
        let mut db = Connection::open_in_memory().unwrap();
        migrations::run_first(&mut db, 8).unwrap();
        db.execute_batch(
            "INSERT INTO profiles(id, name, time_zone) VALUES ('a', 'A', 'Europe/Paris'),
                 ('b', 'B', 'Europe/Paris');
             INSERT INTO subjects(id, profile_id, name, color, icon, coefficient)
             VALUES ('m', 'a', 'Maths', '#000000', 'generic', 100);
             INSERT INTO chapters(id, profile_id, subject_id, title)
             VALUES ('c', 'a', 'm', 'Fractions');
             INSERT INTO courses(id, profile_id, chapter_id, day)
             VALUES ('s', 'a', 'c', '2026-12-21');
             INSERT INTO notions(id, profile_id, course_id, position, title, difficult)
             VALUES ('n', 'a', 's', 0, 'Somme', 0), ('p', 'a', 's', 1, 'Produit', 0);
             INSERT INTO cycles(id, profile_id, course_id, start_day, due_day)
             VALUES ('j', 'a', 's', '2026-12-21', '2026-12-21')",
        )
        .unwrap();
        (Store::prepare(db).unwrap(), ProfileId::new("a"))
    }

    fn opened(store: &Store, owner: &ProfileId) -> ReviewId {
        let today = "2026-12-21".parse().unwrap();
        let written = store.open_review(owner, &CycleId::new("j"), today);
        let Ok(Write::Done((_, review))) = written else {
            panic!("séance non ouverte : {written:?}");
        };
        review.id
    }

    #[test]
    fn a_failure_while_finishing_writes_nothing() {
        let (store, a) = upgraded();
        let id = opened(&store, &a);
        let score = Score::new(80).unwrap();
        let ready = review::confirm_score(&store, &a, &id, score).unwrap();
        let cycle: Cycle = require(&store.0, &a, "j").unwrap();
        // La panne survient après le résultat et l'avance du cycle.
        store
            .0
            .execute_batch(
                "CREATE TRIGGER panne BEFORE UPDATE ON reviews
                 BEGIN SELECT RAISE(ABORT, 'panne'); END",
            )
            .unwrap();
        let key = RequestKey::new("cle");
        let today = "2026-12-21".parse().unwrap();
        assert!(
            store
                .finish_review(&a, &id, ready.version, &key, today)
                .is_err()
        );
        assert_eq!(require::<Cycle>(&store.0, &a, "j").unwrap(), cycle);
        let results: i64 = store
            .0
            .query_row("SELECT count(*) FROM cycle_results", [], |r| r.get(0))
            .unwrap();
        assert_eq!(results, 0);
        assert_eq!(review::review(&store, &a, &id), Ok(ready));
    }

    #[test]
    fn a_failed_snapshot_keeps_the_score_unconfirmed() {
        let (store, a) = upgraded();
        let id = opened(&store, &a);
        store
            .0
            .execute_batch(
                "CREATE TRIGGER panne BEFORE INSERT ON review_items
                 BEGIN SELECT RAISE(ABORT, 'panne'); END",
            )
            .unwrap();
        let score = Score::new(80).unwrap();
        let refused = review::confirm_score(&store, &a, &id, score);
        assert!(matches!(refused, Err(Error::Storage(_))));
        assert_eq!(review::review(&store, &a, &id).unwrap().score, None);
    }

    /// Les contraintes tiennent sans passer par les cas d'usage.
    #[test]
    fn the_database_refuses_impossible_sessions() {
        let (store, a) = upgraded();
        let id = opened(&store, &a);
        let run = |sql: &str| store.0.execute(sql, []).map_err(|e| e.to_string());
        for (sql, constraint) in [
            ("UPDATE reviews SET score = 101", "CHECK"),
            ("UPDATE reviews SET score = 59.5", "CHECK"),
            ("UPDATE reviews SET request_key = 'k'", "CHECK"),
            (
                "UPDATE reviews SET request_key = 'k', reason = 'passed'",
                "CHECK",
            ),
            (
                "INSERT INTO reviews(profile_id, cycle_id, cycle_version) VALUES ('a', 'j', 1)",
                "UNIQUE",
            ),
            (
                "INSERT INTO reviews(profile_id, cycle_id, cycle_version) VALUES ('b', 'j', 2)",
                "FOREIGN KEY",
            ),
        ] {
            let error = run(sql).expect_err(sql);
            assert!(error.contains(constraint), "{sql} : {error}");
        }
        let item = format!(
            "INSERT INTO review_items(profile_id, review_id, notion_id, position, title)
             VALUES ('b', '{}', 'n', 0, 'x')",
            id.as_str()
        );
        assert!(run(&item).unwrap_err().contains("FOREIGN KEY"));
    }
}
