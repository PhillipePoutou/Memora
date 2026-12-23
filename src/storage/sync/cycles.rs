//! Cycles synchronisés : lecture et remplacement d'une suite entière, puis choix de
//! l'élève entre deux suites.
use super::{
    super::{
        Result, Store, StoreError,
        courses::{Record, day, exists, lineage, require, step},
        engine::{context, record},
        marked_copies, review, subjects,
    },
    content::{claim, unreadable},
};
use crate::{
    domain::{
        cycle::{Cycle, CycleId, CycleState},
        cycle_line::{Adjusted, Line, Outcome, Shared, Shift, Sitting, Ticked},
        engine::{Attempt, LearnerProfile, Score, next_step},
        profile::ProfileId,
        sync::{Choice, Dispute, FORMAT},
    },
    usecases::{courses::Write, disputes::Disputes},
};
use rusqlite::{Connection, OptionalExtension, Params, Row, params};
use std::collections::BTreeSet;
use std::collections::HashMap;

fn list<T>(
    db: &Connection,
    sql: &str,
    values: impl Params,
    each: impl FnMut(&Row<'_>) -> rusqlite::Result<T>,
) -> Result<Vec<T>> {
    let mut statement = db.prepare_cached(sql)?;
    let rows = statement.query_map(values, each)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Suite en vigueur d'un cycle.
fn line(db: &Connection, owner: &ProfileId, id: &str) -> Result<Option<Line>> {
    let key = [owner.as_str(), id];
    let found = db
        .query_row(
            "SELECT start_day, state, version, rule_version, step, lost_step, due_day
             FROM cycles WHERE profile_id = ? AND id = ?",
            key,
            |r| {
                Ok(Line {
                    start_day: r.get(0)?,
                    state: r.get(1)?,
                    version: r.get(2)?,
                    rule_version: r.get(3)?,
                    step: r.get(4)?,
                    lost_step: r.get(5)?,
                    due_day: r.get(6)?,
                    outcomes: Vec::new(),
                    shifts: Vec::new(),
                    sittings: Vec::new(),
                })
            },
        )
        .optional()?;
    let Some(mut line) = found else {
        return Ok(None);
    };
    line.outcomes = list(
        db,
        "SELECT r.id, r.cycle_version, r.created_utc, r.day, r.rule_version, r.step,
             r.threshold, r.score, r.due_day, a.observed, a.percent, a.window_days, a.days
         FROM cycle_results r
         LEFT JOIN interval_adjustments a ON a.profile_id = r.profile_id
             AND a.cycle_id = r.cycle_id AND a.cycle_version = r.cycle_version
         WHERE r.profile_id = ? AND r.cycle_id = ? ORDER BY r.cycle_version",
        key,
        |r| {
            let observed: Option<i64> = r.get(9)?;
            Ok(Outcome {
                id: r.get(0)?,
                cycle_version: r.get(1)?,
                created_utc: r.get(2)?,
                day: r.get(3)?,
                rule_version: r.get(4)?,
                step: r.get(5)?,
                threshold: r.get(6)?,
                score: r.get(7)?,
                due_day: r.get(8)?,
                adjustment: match observed {
                    None => None,
                    Some(observed) => Some(Adjusted {
                        observed,
                        percent: r.get(10)?,
                        window_days: r.get(11)?,
                        days: r.get(12)?,
                    }),
                },
            })
        },
    )?;
    line.shifts = list(
        db,
        "SELECT cycle_version, created_utc, origin, from_day, to_day FROM review_moves
         WHERE profile_id = ? AND cycle_id = ? ORDER BY cycle_version",
        key,
        |r| {
            Ok(Shift {
                cycle_version: r.get(0)?,
                created_utc: r.get(1)?,
                origin: r.get(2)?,
                from_day: r.get(3)?,
                to_day: r.get(4)?,
            })
        },
    )?;
    line.sittings = list(
        db,
        "SELECT id, cycle_version, version, created_utc, score, reason, next_step,
             next_lost, next_due
         FROM reviews WHERE profile_id = ? AND cycle_id = ? ORDER BY cycle_version",
        key,
        |r| {
            Ok(Sitting {
                id: r.get(0)?,
                cycle_version: r.get(1)?,
                version: r.get(2)?,
                created_utc: r.get(3)?,
                score: r.get(4)?,
                reason: r.get(5)?,
                next_step: r.get(6)?,
                next_lost: r.get(7)?,
                next_due: r.get(8)?,
                items: Vec::new(),
            })
        },
    )?;
    for sitting in &mut line.sittings {
        sitting.items = list(
            db,
            "SELECT notion_id, position, title, checked FROM review_items
             WHERE profile_id = ? AND review_id = ? ORDER BY position, notion_id",
            [owner.as_str(), &sitting.id],
            |r| {
                Ok(Ticked {
                    notion_id: r.get(0)?,
                    position: r.get(1)?,
                    title: r.get(2)?,
                    checked: r.get(3)?,
                })
            },
        )?;
    }
    Ok(Some(line))
}

fn parsed(content: &str) -> Result<Line> {
    serde_json::from_str(content).map_err(|_| StoreError::Unreadable("suite d'un cycle"))
}

/// Au-delà, un compteur ne vient pas de l'application.
const MAX_VERSION: i64 = 1_000_000_000;

/// Refuse une suite que l'application ne saurait pas relire : les contraintes de la base
/// ne jugent ni les dates, ni les paliers, ni les suites en attente.
fn sound(line: &Line) -> Result<()> {
    let ordered = |mut versions: Box<dyn Iterator<Item = i64> + '_>| {
        let mut last = 0;
        versions.all(|version| std::mem::replace(&mut last, version) < version)
    };
    let known = ordered(Box::new(line.outcomes.iter().map(|o| o.cycle_version)))
        && ordered(Box::new(line.shifts.iter().map(|s| s.cycle_version)))
        && ordered(Box::new(line.sittings.iter().map(|s| s.cycle_version)))
        && line.version <= MAX_VERSION
        && matches!(line.state.as_str(), "active" | "archived")
        && (line.state == "active") == line.due_day.is_some()
        && line.outcomes.iter().all(|o| o.cycle_version < line.version)
        && line.shifts.iter().all(|s| s.cycle_version < line.version)
        && line.sittings.iter().all(|s| {
            let validated = line
                .outcomes
                .iter()
                .any(|o| o.cycle_version == s.cycle_version);
            s.cycle_version <= line.version
                && s.version <= MAX_VERSION
                && (s.reason.is_none() || validated)
                && (s.score.is_some() || s.items.is_empty())
        });
    if !known {
        return Err(unreadable());
    }
    step(line.rule_version, line.step)?;
    if let Some(lost) = line.lost_step {
        step(line.rule_version, lost)?;
    }
    for outcome in &line.outcomes {
        attempt(outcome)?;
    }
    let decided = line.sittings.iter();
    for next in decided.flat_map(|s| [s.next_step, s.next_lost]).flatten() {
        step(line.rule_version, next)?;
    }
    let due = line.outcomes.iter().filter_map(|o| o.due_day.as_ref());
    let shifts = line.shifts.iter().flat_map(|s| [&s.from_day, &s.to_day]);
    let sittings = line.sittings.iter().filter_map(|s| s.next_due.as_ref());
    let own = std::iter::once(&line.start_day).chain(&line.due_day);
    for text in due.chain(shifts).chain(sittings).chain(own) {
        day(text.clone())?;
    }
    Ok(())
}

/// Cycle entier, avec ses suites en attente d'un choix.
pub(super) fn collect(db: &Connection, owner: &ProfileId, id: &str) -> Result<Option<Shared>> {
    let Some(line) = line(db, owner, id)? else {
        return Ok(None);
    };
    let key = [owner.as_str(), id];
    let others = list(
        db,
        "SELECT content FROM cycle_disputes WHERE profile_id = ? AND cycle_id = ? ORDER BY id",
        key,
        |r| r.get::<_, String>(0),
    )?;
    let settled = list(
        db,
        "SELECT line FROM settled_lines WHERE profile_id = ? AND cycle_id = ?",
        key,
        |r| r.get(0),
    )?;
    let links = |joined: bool| -> Result<BTreeSet<String>> {
        let found = list(
            db,
            "SELECT previous_id FROM cycle_links
             WHERE profile_id = ? AND cycle_id = ? AND joined = ?",
            params![owner.as_str(), id, joined],
            |r| r.get(0),
        )?;
        Ok(found.into_iter().collect())
    };
    let (chapter_id, course_id, notion_id, created_utc) = db.query_row(
        "SELECT chapter_id, course_id, notion_id, created_utc FROM cycles
         WHERE profile_id = ? AND id = ?",
        key,
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    Ok(Some(Shared {
        v: FORMAT,
        chapter_id,
        course_id,
        notion_id,
        created_utc,
        line,
        others: others
            .iter()
            .map(|content| parsed(content))
            .collect::<Result<_>>()?,
        settled: settled.into_iter().collect(),
        resumes: links(false)?,
        joined: links(true)?,
    }))
}

/// Relit les séances d'un cycle, comme le ferait l'application.
pub(super) fn check_sittings(db: &Connection, owner: &ProfileId, id: &str) -> Result<()> {
    let ids: Vec<String> = list(
        db,
        "SELECT id FROM reviews WHERE profile_id = ? AND cycle_id = ?",
        [owner.as_str(), id],
        |r| r.get(0),
    )?;
    for id in ids {
        review::load(db, owner, &id)?;
    }
    Ok(())
}

/// La cible et les notions cochées sont déjà là.
pub(super) fn ready(db: &Connection, owner: &ProfileId, shared: &Shared) -> Result<bool> {
    let tables = ["chapters", "courses", "notions"];
    for (table, id) in tables.iter().zip(shared.target()) {
        if let Some(id) = id
            && !exists(db, table, owner, id)?
        {
            return Ok(false);
        }
    }
    let lines = std::iter::once(&shared.line).chain(&shared.others);
    for item in lines.flat_map(|l| &l.sittings).flat_map(|s| &s.items) {
        if !exists(db, "notions", owner, &item.notion_id)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Autre cycle actif de la même cible : il ne peut y en avoir qu'un.
pub(super) fn rival(
    db: &Connection,
    owner: &ProfileId,
    shared: &Shared,
    id: &str,
) -> Result<Option<String>> {
    let [chapter, course, notion] = shared.target();
    Ok(db
        .query_row(
            "SELECT id FROM cycles WHERE profile_id = ? AND id <> ? AND state = 'active'
                 AND chapter_id IS ? AND course_id IS ? AND notion_id IS ?",
            params![owner.as_str(), id, chapter, course, notion],
            |r| r.get(0),
        )
        .optional()?)
}

/// Un autre cycle reprend celui-ci, ou l'un de ceux qui lui ont été réunis.
pub(super) fn resumed(
    db: &Connection,
    owner: &ProfileId,
    id: &str,
    joined: &BTreeSet<String>,
) -> Result<bool> {
    let mut statement = db.prepare_cached(
        "SELECT EXISTS(SELECT 1 FROM cycle_links
         WHERE profile_id = ? AND previous_id = ? AND joined = 0)",
    )?;
    for id in std::iter::once(id).chain(joined.iter().map(String::as_str)) {
        if statement.query_row([owner.as_str(), id], |r| r.get(0))? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Cycles présents ici sous cet identifiant, ou auxquels il a été réuni.
pub(super) fn bearers(db: &Connection, owner: &ProfileId, id: &str) -> Result<Vec<String>> {
    list(
        db,
        "SELECT id FROM cycles WHERE profile_id = ?1 AND id = ?2
         UNION SELECT cycle_id FROM cycle_links
         WHERE profile_id = ?1 AND previous_id = ?2 AND joined = 1",
        [owner.as_str(), id],
        |r| r.get(0),
    )
}

/// L'élève a repris ce J dans un autre cycle, qui a déjà sa date : celui-ci garde ses
/// résultats, et ses suites à départager, mais reste fini.
pub(super) fn close(shared: &mut Shared) {
    if shared.line.state == "active" {
        shared.line.version = shared.next_version();
        shared.line.state = "archived".into();
        shared.line.due_day = None;
        shared.line.sittings.retain(|s| s.reason.is_some());
    }
}

/// Range un cycle entier à la place de ce que l'appareil en avait.
pub(super) fn write(db: &Connection, owner: &ProfileId, id: &str, shared: &Shared) -> Result<()> {
    sound(&shared.line)?;
    let mut lines = vec![&shared.line];
    for other in &shared.others {
        sound(other)?;
        // Deux suites en attente s'opposent toujours par un résultat.
        if lines.iter().any(|l| l.within(other) || other.within(l)) {
            return Err(unreadable());
        }
        lines.push(other);
    }
    if !exists(db, "cycles", owner, id)? {
        claim(db, owner, "cycles", id)?;
        db.execute(
            "INSERT INTO cycles(id, profile_id, chapter_id, course_id, notion_id, start_day,
                 state, created_utc)
             VALUES (?, ?, ?, ?, ?, ?, 'archived', ?)",
            params![
                id,
                owner.as_str(),
                shared.chapter_id,
                shared.course_id,
                shared.notion_id,
                shared.line.start_day,
                shared.created_utc
            ],
        )?;
    }
    install(db, owner, id, &shared.line)?;
    let key = [owner.as_str(), id];
    db.execute(
        "DELETE FROM cycle_disputes WHERE profile_id = ? AND cycle_id = ?",
        key,
    )?;
    for other in &shared.others {
        let tail = other.tail().ok_or_else(unreadable)?;
        let content = serde_json::to_string(other).map_err(|_| unreadable())?;
        db.execute(
            "INSERT INTO cycle_disputes(id, profile_id, cycle_id, content) VALUES (?, ?, ?, ?)",
            params![tail, owner.as_str(), id, content],
        )?;
    }
    db.execute(
        "DELETE FROM settled_lines WHERE profile_id = ? AND cycle_id = ?",
        key,
    )?;
    for result in &shared.settled {
        db.execute(
            "INSERT INTO settled_lines(profile_id, cycle_id, line) VALUES (?, ?, ?)",
            [owner.as_str(), id, result],
        )?;
    }
    db.execute(
        "DELETE FROM cycle_links WHERE profile_id = ? AND cycle_id = ?",
        key,
    )?;
    for (joined, links) in [(false, &shared.resumes), (true, &shared.joined)] {
        for previous in links {
            db.execute(
                "INSERT INTO cycle_links(profile_id, cycle_id, previous_id, joined)
                 VALUES (?, ?, ?, ?)",
                params![owner.as_str(), id, previous, joined],
            )?;
        }
    }
    Ok(())
}

/// Un identifiant déjà pris ailleurs, par une copie restaurée, est remplacé.
fn free(db: &Connection, table: &str, id: &str) -> Result<String> {
    Ok(db
        .prepare_cached(&format!(
            "SELECT CASE WHEN EXISTS(SELECT 1 FROM {table} WHERE id = ?1)
                 THEN lower(hex(randomblob(16))) ELSE ?1 END"
        ))?
        .query_row([id], |r| r.get(0))?)
}

/// Remplace l'histoire et la position d'un cycle. Les clés de validation des séances
/// déjà là sont gardées : rejouer l'une d'elles rend toujours la même séance.
fn install(db: &Connection, owner: &ProfileId, id: &str, line: &Line) -> Result<()> {
    let key = [owner.as_str(), id];
    let keys: Vec<(String, String)> = list(
        db,
        "SELECT id, request_key FROM reviews
         WHERE profile_id = ? AND cycle_id = ? AND request_key IS NOT NULL",
        key,
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    for table in [
        "interval_adjustments",
        "cycle_results",
        "review_moves",
        "reviews",
    ] {
        db.execute(
            &format!("DELETE FROM {table} WHERE profile_id = ? AND cycle_id = ?"),
            key,
        )?;
    }
    db.execute(
        "UPDATE cycles SET start_day = ?, state = ?, version = ?, rule_version = ?, step = ?,
             lost_step = ?, due_day = ?
         WHERE profile_id = ? AND id = ?",
        params![
            line.start_day,
            line.state,
            line.version,
            line.rule_version,
            line.step,
            line.lost_step,
            line.due_day,
            owner.as_str(),
            id
        ],
    )?;
    for outcome in &line.outcomes {
        db.execute(
            "INSERT INTO cycle_results(id, profile_id, cycle_id, cycle_version, created_utc,
                 day, rule_version, step, threshold, score, due_day)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            params![
                free(db, "cycle_results", &outcome.id)?,
                owner.as_str(),
                id,
                outcome.cycle_version,
                outcome.created_utc,
                outcome.day,
                outcome.rule_version,
                outcome.step,
                outcome.threshold,
                outcome.score,
                outcome.due_day
            ],
        )?;
        if let Some(a) = &outcome.adjustment {
            db.execute(
                "INSERT INTO interval_adjustments(profile_id, cycle_id, cycle_version,
                     observed, percent, window_days, days)
                 VALUES (?, ?, ?, ?, ?, ?, ?)",
                params![
                    owner.as_str(),
                    id,
                    outcome.cycle_version,
                    a.observed,
                    a.percent,
                    a.window_days,
                    a.days
                ],
            )?;
        }
    }
    for shift in &line.shifts {
        db.execute(
            "INSERT INTO review_moves(profile_id, cycle_id, cycle_version, created_utc,
                 origin, from_day, to_day)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
            params![
                owner.as_str(),
                id,
                shift.cycle_version,
                shift.created_utc,
                shift.origin,
                shift.from_day,
                shift.to_day
            ],
        )?;
    }
    for sitting in &line.sittings {
        let known = keys.iter().find(|(known, _)| *known == sitting.id);
        let review = free(db, "reviews", &sitting.id)?;
        // La clé ne voyage pas : une séance venue d'ailleurs en reçoit une neuve.
        db.execute(
            "INSERT INTO reviews(id, profile_id, cycle_id, cycle_version, version, created_utc,
                 score, reason, next_step, next_lost, next_due, request_key)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11,
                 CASE WHEN ?8 IS NULL THEN NULL
                     ELSE coalesce(?12, lower(hex(randomblob(16)))) END)",
            params![
                review,
                owner.as_str(),
                id,
                sitting.cycle_version,
                sitting.version,
                sitting.created_utc,
                sitting.score,
                sitting.reason,
                sitting.next_step,
                sitting.next_lost,
                sitting.next_due,
                known.map(|(_, key)| key)
            ],
        )?;
        for item in &sitting.items {
            db.execute(
                "INSERT INTO review_items(profile_id, review_id, notion_id, position, title,
                     checked)
                 VALUES (?, ?, ?, ?, ?, ?)",
                params![
                    owner.as_str(),
                    review,
                    item.notion_id,
                    item.position,
                    item.title,
                    item.checked
                ],
            )?;
        }
    }
    Ok(())
}

/// Ce qui survit à un cycle retiré, à rattacher à celui qui prend sa suite.
pub(super) struct Held {
    /// Saisies rapides qui l'ont ouvert.
    requests: Vec<(String, String)>,
    /// Réponses de l'élève aux propositions tirées d'une copie (#30).
    answers: Vec<marked_copies::Answered>,
}

/// Retire un cycle.
pub(super) fn remove(db: &Connection, owner: &ProfileId, id: &str) -> Result<Held> {
    let key = [owner.as_str(), id];
    let answers = marked_copies::answers(db, owner.as_str(), id)?;
    let requests = list(
        db,
        "SELECT request_key, course_id FROM course_requests WHERE profile_id = ? AND cycle_id = ?",
        key,
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    for table in [
        "course_requests",
        "interval_adjustments",
        "cycle_results",
        "review_moves",
        "reviews",
    ] {
        db.execute(
            &format!("DELETE FROM {table} WHERE profile_id = ? AND cycle_id = ?"),
            key,
        )?;
    }
    db.execute("DELETE FROM cycles WHERE profile_id = ? AND id = ?", key)?;
    Ok(Held { requests, answers })
}

/// Rejouer une saisie rapide rendra ce cycle, et une réponse déjà donnée vaut pour lui.
pub(super) fn follow(db: &Connection, owner: &ProfileId, held: &Held, id: &str) -> Result<()> {
    marked_copies::follow(db, owner.as_str(), id, &held.answers)?;
    for (key, course) in &held.requests {
        db.execute(
            "INSERT INTO course_requests(profile_id, request_key, course_id, cycle_id)
             VALUES (?, ?, ?, ?)",
            [owner.as_str(), key, course, id],
        )?;
    }
    Ok(())
}

pub(super) fn fresh(db: &Connection) -> Result<String> {
    Ok(db.query_row("SELECT lower(hex(randomblob(16)))", [], |r| r.get(0))?)
}

/// Cycle de même cible qui prend la suite d'un cycle retiré : celui auquel il a été réuni,
/// sinon celui en cours, sinon un cycle fini de même histoire. Un cycle qui le reprend
/// n'est pas sa suite.
pub(super) fn heir(
    db: &Connection,
    owner: &ProfileId,
    gone: &str,
    lost: &Shared,
) -> Result<Option<(String, Shared)>> {
    for id in bearers(db, owner, gone)? {
        let kept = collect(db, owner, &id)?.ok_or_else(unreadable)?;
        if kept.target() == lost.target() {
            return Ok(Some((id, kept)));
        }
    }
    let [chapter, course, notion] = lost.target();
    let ids: Vec<String> = list(
        db,
        "SELECT id FROM cycles WHERE profile_id = ? AND chapter_id IS ? AND course_id IS ?
             AND notion_id IS ? ORDER BY state = 'active' DESC, id",
        params![owner.as_str(), chapter, course, notion],
        |r| r.get(0),
    )?;
    for id in ids {
        let kept = collect(db, owner, &id)?.ok_or_else(unreadable)?;
        if kept.resumes.contains(gone) || !kept.resumes.is_disjoint(&lost.joined) {
            continue;
        }
        if kept.line.state == "active" || kept.line.shared(&lost.line) > 0 {
            return Ok(Some((id, kept)));
        }
    }
    Ok(None)
}

fn attempt(outcome: &Outcome) -> Result<Attempt> {
    Ok(Attempt {
        date: day(outcome.day.clone())?,
        step: step(outcome.rule_version, outcome.step)?,
        score: Score::new(outcome.score).map_err(|_| StoreError::Unreadable("score"))?,
    })
}

/// Rend la suite avec la prochaine date que le moteur calcule aujourd'hui pour son
/// dernier résultat : les autres révisions du profil ont pu changer depuis. Une date
/// choisie ensuite par l'élève est gardée.
fn recomputed(db: &Connection, owner: &ProfileId, id: &str, chosen: &Line) -> Result<Line> {
    let Some((last, earlier)) = chosen.outcomes.split_last() else {
        return Ok(chosen.clone());
    };
    if chosen
        .shifts
        .iter()
        .any(|s| s.cycle_version > last.cycle_version)
    {
        return Ok(chosen.clone());
    }
    // Le palier perdu n'est pas dans les résultats : il se retrouve en les rejouant.
    let mut lost = None;
    for (outcome, next) in earlier.iter().zip(&chosen.outcomes[1..]) {
        let done = attempt(outcome)?;
        let cycle = Cycle {
            id: CycleId::new(id),
            target: require::<Cycle>(db, owner, id)?.target,
            start: day(chosen.start_day.clone())?,
            state: CycleState::Active,
            step: done.step,
            lost,
            due: Some(done.date),
            version: outcome.cycle_version,
            created_utc: 0,
        };
        let replayed = next_step(&cycle, done.date, done.score, &LearnerProfile::NEUTRAL, &[]);
        match replayed.ok().and_then(|t| t.next) {
            Some(follows) if i64::from(follows.step.day()) == next.step => lost = follows.lost,
            // Histoire que ces règles n'expliquent pas : la date enregistrée reste.
            _ => return Ok(chosen.clone()),
        }
    }
    let before = Line {
        state: "active".into(),
        version: last.cycle_version,
        step: last.step,
        rule_version: last.rule_version,
        lost_step: lost.map(|step| i64::from(step.day())),
        due_day: Some(last.due_day.clone().unwrap_or_else(|| last.day.clone())),
        outcomes: earlier.to_vec(),
        shifts: chosen.shifts.clone(),
        sittings: chosen
            .sittings
            .iter()
            .filter(|s| s.cycle_version < last.cycle_version)
            .cloned()
            .collect(),
        ..chosen.clone()
    };
    install(db, owner, id, &before)?;
    let cycle: Cycle = require(db, owner, id)?;
    let done = attempt(last)?;
    let context = context(db, owner, &cycle, done.date)?;
    let transition = next_step(
        &cycle,
        done.date,
        done.score,
        &context.profile,
        &context.load,
    );
    let Ok(transition) = transition else {
        return Ok(chosen.clone());
    };
    record(db, owner, &cycle, &transition)?;
    let after = line(db, owner, id)?.ok_or_else(unreadable)?;
    let written = after.outcomes.last().ok_or_else(unreadable)?;
    let mut line = chosen.clone();
    (line.state, line.step) = (after.state, after.step);
    (line.lost_step, line.due_day) = (after.lost_step, after.due_day);
    if let Some(outcome) = line.outcomes.last_mut() {
        outcome.adjustment = written.adjustment.clone();
    }
    let next = transition.next;
    let version = last.cycle_version;
    if let Some(sitting) = line
        .sittings
        .iter_mut()
        .find(|s| s.cycle_version == version && s.reason.is_some())
    {
        sitting.next_step = next.map(|n| n.step.day().into());
        sitting.next_lost = next.and_then(|n| n.lost).map(|s| s.day().into());
        sitting.next_due = next.map(|n| n.due.to_string());
    }
    Ok(line)
}

/// Installe la suite choisie, dans la transaction `db`.
fn choose(
    db: &Connection,
    owner: &ProfileId,
    id: &CycleId,
    version: i64,
    choice: &str,
) -> Result<Write<Cycle>> {
    let Some(shared) = collect(db, owner, id.as_str())? else {
        return Ok(Write::Missing);
    };
    if shared.line.version != version || shared.others.is_empty() {
        return Ok(Write::Stale);
    }
    let lines = || std::iter::once(&shared.line).chain(&shared.others);
    let Some(chosen) = lines().find(|l| l.tail() == Some(choice)) else {
        return Ok(Write::Missing);
    };
    let mut chosen = chosen.clone();
    let next = shared.next_version();
    if let Some(open) = chosen
        .sittings
        .iter_mut()
        .find(|s| s.cycle_version == chosen.version && s.reason.is_none())
    {
        open.cycle_version = next;
    }
    chosen.version = next;
    let taken = resumed(db, owner, id.as_str(), &shared.joined)?
        || rival(db, owner, &shared, id.as_str())?.is_some();
    let line = if !taken {
        recomputed(db, owner, id.as_str(), &chosen)?
    } else {
        // L'élève a repris ce J depuis, dans un autre cycle qui a déjà sa date : celui-ci
        // garde le résultat choisi et reste fini.
        chosen.sittings.retain(|s| s.reason.is_some());
        Line {
            state: "archived".into(),
            due_day: None,
            ..chosen
        }
    };
    let mut settled = shared.settled.clone();
    settled.extend(
        lines()
            .filter(|line| line.tail() != Some(choice))
            .map(Line::mark),
    );
    let resolved = Shared {
        line,
        others: Vec::new(),
        settled,
        ..shared
    };
    write(db, owner, id.as_str(), &resolved)?;
    require(db, owner, id.as_str()).map(Write::Done)
}

impl Disputes for Store {
    type Error = StoreError;

    fn list_disputes(&self, owner: &ProfileId) -> Result<Vec<Dispute>> {
        let tx = self.reading()?;
        let cycles = list(
            &tx,
            &format!(
                "SELECT {} FROM {} WHERE profile_id = ?1 AND id IN (
                     SELECT cycle_id FROM cycle_disputes WHERE profile_id = ?1)
                 ORDER BY created_utc, rowid",
                Cycle::COLUMNS,
                Cycle::TABLE
            ),
            [owner.as_str()],
            |r| Ok(Cycle::decode(r)),
        )?;
        let mut disputes = Vec::new();
        for cycle in cycles {
            let cycle = cycle?;
            let shared = collect(&tx, owner, cycle.id.as_str())?.ok_or_else(unreadable)?;
            let lines: Vec<&Line> = std::iter::once(&shared.line)
                .chain(&shared.others)
                .collect();
            let resumed = resumed(&tx, owner, cycle.id.as_str(), &shared.joined)?
                || rival(&tx, owner, &shared, cycle.id.as_str())?.is_some();
            let mut choices = Vec::new();
            for (at, line) in lines.iter().enumerate() {
                // Premier résultat qu'aucune autre suite ne partage.
                let others = lines.iter().enumerate().filter(|(other, _)| *other != at);
                let shared = others.map(|(_, other)| line.shared(other)).max();
                let first = shared.unwrap_or(0);
                let outcome = line.outcomes.get(first).ok_or_else(unreadable)?;
                choices.push(Choice {
                    id: line.tail().ok_or_else(unreadable)?.to_owned(),
                    current: at == 0,
                    attempt: attempt(outcome)?,
                    later: line.outcomes.len() - first - 1,
                    due: line
                        .due_day
                        .clone()
                        .filter(|_| !resumed)
                        .map(day)
                        .transpose()?,
                });
            }
            let (chapter, course) = lineage(&tx, owner, &cycle.target)?;
            let subject = subjects::require(&tx, owner, &chapter.subject_id)?;
            let course_title = course.map(|c| c.details.title_in(&chapter.details).to_owned());
            disputes.push(Dispute {
                cycle: cycle.id,
                version: cycle.version,
                subject_name: subject.details.name,
                chapter: chapter.id,
                chapter_title: chapter.details.title,
                course_title,
                choices,
            });
        }
        Ok(disputes)
    }

    fn choose_line(
        &self,
        owner: &ProfileId,
        cycle: &CycleId,
        version: i64,
        choice: &str,
    ) -> Result<Write<Cycle>> {
        self.committed(|db| choose(db, owner, cycle, version, choice))
    }
}

impl Store {
    /// Essaie chaque suite en attente, sans rien garder, pour la sauvegarde (#42) : une
    /// archive dont un choix échouerait est refusée.
    pub(in super::super) fn check_disputes(&self, owner: &ProfileId) -> Result<()> {
        for dispute in self.list_disputes(owner)? {
            for choice in &dispute.choices {
                let tx = self.writing()?;
                let shared = collect(&tx, owner, dispute.cycle.as_str())?;
                write(
                    &tx,
                    owner,
                    dispute.cycle.as_str(),
                    &shared.ok_or_else(unreadable)?,
                )?;
                match choose(&tx, owner, &dispute.cycle, dispute.version, &choice.id)? {
                    Write::Done(_) => {}
                    _ => return Err(unreadable()),
                }
            }
        }
        Ok(())
    }
}

/// Reporte de nouveaux identifiants dans une suite en attente.
pub(in super::super) fn relabel(
    content: &str,
    renamed: &HashMap<String, String>,
) -> Result<String> {
    let mut line = parsed(content)?;
    let ids = line.outcomes.iter_mut().map(|o| &mut o.id);
    let sittings = line.sittings.iter_mut().flat_map(|s| {
        std::iter::once(&mut s.id).chain(s.items.iter_mut().map(|item| &mut item.notion_id))
    });
    for id in ids.chain(sittings) {
        if let Some(new) = renamed.get(id) {
            id.clone_from(new);
        }
    }
    serde_json::to_string(&line).map_err(|_| unreadable())
}
