//! Import scolaire. Tout l'import tient dans une transaction ; l'aperçu est la même
//! écriture, abandonnée. Une correction de l'élève se reconnaît à ce qu'elle diffère
//! de la dernière valeur reçue.
use super::{
    Result, Store, StoreError,
    courses::{day, exists},
    exams, subjects, timetable,
};
use crate::{
    domain::{
        exam::{ExamDetails, ExamId, ExamKind, ExamSource, ExamState, Scale},
        profile::ProfileId,
        school_import::{
            Batch, Choices, Grade, GradeChoice, Lesson, Matched, Question, Received, Report,
            School, SchoolId, SlotChoice, SubjectChoice, Trial, merge_grade, merged, same_result,
            same_subject,
        },
        subject::{Coefficient, PALETTE, Subject, SubjectDetails, SubjectId, name_key},
        timetable::{Change, Hours, Slot, SlotDetails, SlotId, SlotSource, WeekCalendar},
    },
    usecases::{
        courses::Write,
        school_import::{Attempt, Imported, Schools},
        subjects::Write as SubjectWrite,
    },
};
use chrono::{Datelike, Days, NaiveDate};
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Écart entre une note lue et une évaluation saisie qui peuvent être la même.
const NEAR: Days = Days::new(7);

impl Schools for Store {
    type Error = StoreError;

    fn save_consent(
        &self,
        owner: &ProfileId,
        known: Option<&SchoolId>,
        now_utc: i64,
    ) -> Result<Option<School>> {
        let tx = self.writing()?;
        let id = match known {
            Some(id) => {
                tx.execute(
                    "UPDATE schools SET consent_utc = ? WHERE profile_id = ? AND id = ?",
                    params![now_utc, owner.as_str(), id.as_str()],
                )?;
                id.clone()
            }
            None => {
                // Reste d'une connexion qui n'a pas abouti : ne pas en ajouter un autre.
                tx.execute(
                    "DELETE FROM schools AS s WHERE profile_id = ? AND connected = 0
                         AND last_success_utc IS NULL AND coalesce(retry_utc, 0) <= ? AND NOT EXISTS(
                             SELECT 1 FROM school_subjects l
                             WHERE l.profile_id = s.profile_id AND l.school_id = s.id)",
                    params![owner.as_str(), now_utc],
                )?;
                let id: Option<String> = tx
                    .query_row(
                        "INSERT INTO schools(profile_id, source, consent_utc)
                         SELECT id, 'pronote', ? FROM profiles WHERE id = ? RETURNING id",
                        params![now_utc, owner.as_str()],
                        |r| r.get(0),
                    )
                    .optional()?;
                let Some(id) = id else { return Ok(None) };
                SchoolId::new(id)
            }
        };
        let school = all(&tx, owner)?.into_iter().find(|s| s.id == id);
        tx.commit()?;
        Ok(school)
    }

    fn list_schools(&self, owner: &ProfileId) -> Result<Option<Vec<School>>> {
        let tx = self.reading()?;
        let known: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM profiles WHERE id = ?)",
            [owner.as_str()],
            |r| r.get(0),
        )?;
        known.then(|| all(&tx, owner)).transpose()
    }

    fn mark_connected(&self, owner: &ProfileId, id: &SchoolId) -> Result<bool> {
        let tx = self.writing()?;
        tx.execute(
            "UPDATE schools SET connected = 0 WHERE profile_id = ? AND id <> ?",
            [owner.as_str(), id.as_str()],
        )?;
        let changed = tx.execute(
            "UPDATE schools SET connected = 1
             WHERE profile_id = ? AND id = ? AND consent_utc IS NOT NULL",
            [owner.as_str(), id.as_str()],
        )?;
        if changed == 1 {
            tx.commit()?;
        }
        Ok(changed == 1)
    }

    fn mark_disconnected(&self, owner: &ProfileId, id: &SchoolId, data: Imported) -> Result<bool> {
        let tx = self.writing()?;
        let key = [owner.as_str(), id.as_str()];
        let changed = tx.execute(
            "UPDATE schools SET connected = 0, consent_utc = NULL
             WHERE profile_id = ? AND id = ?",
            key,
        )?;
        if changed == 0 {
            return Ok(false);
        }
        if data == Imported::Erase {
            lift_cancellations(&tx, owner, id)?;
            for sql in [
                "DELETE FROM exams WHERE profile_id = ?1 AND source = 'school' AND id IN (
                     SELECT exam_id FROM school_grades WHERE profile_id = ?1 AND school_id = ?2)",
                "DELETE FROM timetable_slots WHERE profile_id = ?1 AND source = 'school' AND id IN (
                     SELECT slot_id FROM school_lessons WHERE profile_id = ?1 AND school_id = ?2)",
                "DELETE FROM school_grades WHERE profile_id = ?1 AND school_id = ?2",
                "DELETE FROM school_lessons WHERE profile_id = ?1 AND school_id = ?2",
                "DELETE FROM school_slots WHERE profile_id = ?1 AND school_id = ?2",
                "UPDATE schools SET last_success_utc = NULL WHERE profile_id = ?1 AND id = ?2",
            ] {
                tx.execute(sql, key)?;
            }
        }
        tx.commit()?;
        Ok(true)
    }

    fn save_retry(&self, owner: &ProfileId, id: &SchoolId, until_utc: i64) -> Result<bool> {
        let changed = self.0.execute(
            "UPDATE schools SET retry_utc = max(coalesce(retry_utc, 0), ?)
             WHERE profile_id = ? AND id = ?",
            params![until_utc, owner.as_str(), id.as_str()],
        )?;
        Ok(changed == 1)
    }

    fn latest_retry(&self, limit_utc: i64) -> Result<Option<i64>> {
        self.0.execute(
            "UPDATE schools SET retry_utc = ?1 WHERE retry_utc > ?1",
            [limit_utc],
        )?;
        Ok(self
            .0
            .query_row("SELECT max(retry_utc) FROM schools", [], |r| r.get(0))?)
    }

    fn try_import(
        &self,
        owner: &ProfileId,
        id: &SchoolId,
        batch: &Batch,
        choices: &Choices,
        now_utc: i64,
        write: bool,
    ) -> Result<Attempt> {
        // Sous le même verrou que l'écriture : une déconnexion a le dernier mot.
        let tx = self.writing()?;
        let Some(school) = all(&tx, owner)?.into_iter().find(|s| s.id == *id) else {
            return Ok(Attempt::Missing);
        };
        if !school.connected {
            return Ok(Attempt::NotConnected);
        }
        let mut run = Run {
            db: &tx,
            owner,
            school: id.as_str(),
            choices,
            trial: Trial::default(),
            linked: HashMap::new(),
        };
        run.trial.report.skipped = batch.skipped;
        run.trial.report.no_lessons = batch.no_lessons;
        run.trial.report.no_grades = batch.no_grades;
        run.subjects(batch)?;
        run.lessons(batch)?;
        run.grades(batch)?;
        let trial = run.trial;
        if write && trial.questions.is_empty() {
            tx.execute(
                "UPDATE schools SET last_success_utc = ?
                 WHERE profile_id = ? AND id = ?",
                params![now_utc, owner.as_str(), id.as_str()],
            )?;
            tx.commit()?;
        }
        Ok(Attempt::Tried(trial))
    }
}

impl Store {
    /// Relit toutes les correspondances, pour juger une archive.
    pub(super) fn check_schools(&self, owner: &ProfileId) -> Result<()> {
        for school in all(&self.0, owner)? {
            let school = school.id.as_str();
            grade_rows(&self.0, "1", params![owner.as_str(), school])?;
            lesson_rows(&self.0, "1", params![owner.as_str(), school])?;
        }
        Ok(())
    }
}

fn all(db: &Connection, owner: &ProfileId) -> Result<Vec<School>> {
    let mut statement = db.prepare(
        "SELECT id, created_utc, consent_utc, connected, last_success_utc FROM schools
         WHERE profile_id = ? ORDER BY created_utc, rowid",
    )?;
    let rows = statement.query_map([owner.as_str()], |r| {
        Ok(School {
            id: SchoolId::new(r.get::<_, String>(0)?),
            created_utc: r.get(1)?,
            consent_utc: r.get(2)?,
            connected: r.get(3)?,
            last_success_utc: r.get(4)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Cours du dernier import.
struct LessonRow {
    remote: String,
    slot: Option<SlotId>,
    day: NaiveDate,
    hours: Hours,
    place: Option<String>,
    cancelled: bool,
}

/// Lignes d'un établissement. `filter` est écrit ici, jamais reçu.
fn lesson_rows(
    db: &Connection,
    filter: &str,
    values: &[&dyn rusqlite::ToSql],
) -> Result<Vec<LessonRow>> {
    let mut statement = db.prepare_cached(&format!(
        "SELECT remote, slot_id, day, start_minute, end_minute, place, cancelled
         FROM school_lessons WHERE profile_id = ?1 AND school_id = ?2 AND {filter}"
    ))?;
    let mut rows = statement.query(values)?;
    let mut found = Vec::new();
    while let Some(row) = rows.next()? {
        found.push(LessonRow {
            remote: row.get(0)?,
            slot: row.get::<_, Option<String>>(1)?.map(SlotId::new),
            day: day(row.get(2)?)?,
            hours: timetable::hours(row.get(3)?, row.get(4)?)?,
            place: row.get(5)?,
            cancelled: row.get(6)?,
        });
    }
    Ok(found)
}

/// Note du dernier import.
struct GradeRow {
    rowid: i64,
    remote: Option<String>,
    exam: Option<ExamId>,
    day: NaiveDate,
    received: Received,
}

fn grade_rows(
    db: &Connection,
    filter: &str,
    values: &[&dyn rusqlite::ToSql],
) -> Result<Vec<GradeRow>> {
    let mut statement = db.prepare_cached(&format!(
        "SELECT rowid, remote, exam_id, day, out_of, coefficient, outcome, score
         FROM school_grades WHERE profile_id = ?1 AND school_id = ?2 AND {filter} ORDER BY rowid"
    ))?;
    let mut rows = statement.query(values)?;
    let mut found = Vec::new();
    while let Some(row) = rows.next()? {
        found.push(GradeRow {
            rowid: row.get(0)?,
            remote: row.get(1)?,
            exam: row.get::<_, Option<String>>(2)?.map(ExamId::new),
            day: day(row.get(3)?)?,
            received: Received {
                scale: exams::read_scale(row.get(4)?)?,
                coefficient: exams::read_coefficient(row.get(5)?)?,
                outcome: exams::read_outcome(row.get(6)?, row.get(7)?)?
                    .ok_or(StoreError::Unreadable("note"))?,
            },
        });
    }
    Ok(found)
}

/// Une écriture préparée ici ne peut être refusée que par une base incohérente.
fn accepted<T>(write: Write<T>) -> Result<T> {
    match write {
        Write::Done(value) => Ok(value),
        _ => Err(StoreError::Unreadable("objet importé")),
    }
}

/// Créneaux saisis de la même matière, le même jour, à des heures qui se touchent.
fn overlapping<'a>(
    manual: &'a [Slot],
    lesson: &'a Lesson,
    subject: &'a SubjectId,
    weeks: &'a WeekCalendar,
) -> impl Iterator<Item = &'a Slot> {
    manual.iter().filter(move |slot| {
        let usual = &slot.details;
        usual.subject == *subject
            && usual.occurs_on(lesson.day, weeks)
            && usual.hours.start() < lesson.hours.end()
            && lesson.hours.start() < usual.hours.end()
    })
}

fn around(day: NaiveDate) -> (NaiveDate, NaiveDate) {
    (
        day.checked_sub_days(NEAR).unwrap_or(day),
        day.checked_add_days(NEAR).unwrap_or(day),
    )
}

/// Retire les annulations posées par l'import : sans ses cours, plus rien ne les
/// lèverait, et l'élève pourrait manquer un cours rétabli.
fn lift_cancellations(db: &Connection, owner: &ProfileId, school: &SchoolId) -> Result<()> {
    let imposed: Vec<(String, String)> = db
        .prepare(
            "SELECT DISTINCT slot_id, day FROM school_lessons
             WHERE profile_id = ? AND school_id = ? AND imposed = 1 AND slot_id IS NOT NULL",
        )?
        .query_map([owner.as_str(), school.as_str()], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    for (slot, day) in imposed {
        // Un autre établissement du profil, celui connecté de préférence, a déjà vérifié
        // la même annulation : il en hérite.
        let inherited = db.execute(
            "UPDATE school_lessons SET imposed = 1
             WHERE profile_id = ?1 AND slot_id = ?3 AND day = ?4 AND school_id = (
                 SELECT l.school_id FROM school_lessons l
                 JOIN schools s ON s.profile_id = l.profile_id AND s.id = l.school_id
                 WHERE l.profile_id = ?1 AND l.school_id <> ?2 AND l.slot_id = ?3 AND l.day = ?4
                 GROUP BY l.school_id
                 HAVING min(l.cancelled) = 1 AND max(l.imposed) IS NOT NULL
                 ORDER BY s.connected DESC, s.last_success_utc DESC, s.id LIMIT 1)",
            [owner.as_str(), school.as_str(), &slot, &day],
        )?;
        if inherited > 0 {
            continue;
        }
        let day = day
            .parse()
            .map_err(|_| StoreError::Unreadable("jour importé"))?;
        let Some(slot) = timetable::read(db, owner, &slot)? else {
            continue;
        };
        if slot.exceptions.get(&day) == Some(&Change::Cancelled) {
            accepted(timetable::except(
                db,
                owner,
                &slot.id,
                slot.version,
                day,
                None,
            )?)?;
        }
    }
    Ok(())
}

/// Notes déjà reçues avant un import, par matière et par jour.
type Known = HashMap<(String, NaiveDate), Vec<Received>>;

/// Un import en cours, dans sa transaction.
struct Run<'a> {
    db: &'a Connection,
    owner: &'a ProfileId,
    school: &'a str,
    choices: &'a Choices,
    trial: Trial,
    /// Matières reliées, par identifiant distant.
    linked: HashMap<String, SubjectId>,
}

/// Ce qu'un cours lu devient face aux créneaux saisis.
enum Place {
    New,
    /// Même cours qu'un créneau saisi.
    Slot(SlotId),
    /// À trancher d'abord.
    Asked,
}

impl Run<'_> {
    fn report(&mut self) -> &mut Report {
        &mut self.trial.report
    }

    fn subjects(&mut self, batch: &Batch) -> Result<()> {
        let mut known: HashMap<String, Option<String>> = HashMap::new();
        {
            let mut statement = self.db.prepare(
                "SELECT remote, subject_id FROM school_subjects
                 WHERE profile_id = ? AND school_id = ?",
            )?;
            let mut rows = statement.query([self.owner.as_str(), self.school])?;
            while let Some(row) = rows.next()? {
                known.insert(row.get(0)?, row.get(1)?);
            }
        }
        let mut free = subjects::all(self.db, self.owner)?;
        // Une matière reliée que ce lot ne cite plus a pu être renommée par la source.
        free.retain(|s| {
            !known.iter().any(|(remote, linked)| {
                linked.as_deref() == Some(s.id.as_str()) && batch.subjects.contains_key(remote)
            })
        });
        let mut unknown = Vec::new();
        for (remote, label) in &batch.subjects {
            let choice = self.choices.subjects.get(remote);
            match known.get(remote) {
                Some(Some(id)) => {
                    self.linked.insert(remote.clone(), SubjectId::new(id));
                    continue;
                }
                Some(None) if matches!(choice, None | Some(SubjectChoice::Ignore)) => {
                    let ignored = (remote.clone(), label.clone());
                    self.report().ignored_subjects.push(ignored);
                    continue;
                }
                _ => {}
            }
            // Un choix de l'élève passe avant une ressemblance.
            let everything = subjects::all(self.db, self.owner)?;
            let mut alike = everything
                .iter()
                .filter(|s| same_subject(&s.details.name, label));
            match (choice, alike.next(), alike.next()) {
                (Some(SubjectChoice::Ignore), ..) => {
                    self.save_subject(remote, None)?;
                    let ignored = (remote.clone(), label.clone());
                    self.report().ignored_subjects.push(ignored);
                }
                (Some(SubjectChoice::Link(id)), ..)
                    if exists(self.db, "subjects", self.owner, id.as_str())? =>
                {
                    let subject = subjects::require(self.db, self.owner, id)?;
                    free.retain(|s| s.id != *id);
                    self.link_subject(remote, label, &subject, false)?;
                }
                // Créer une matière du même nom serait refusé : c'est la même.
                (choice, Some(only), None)
                    if !matches!(choice, Some(SubjectChoice::Create))
                        || name_key(&only.details.name) == name_key(label) =>
                {
                    free.retain(|s| s.id != only.id);
                    self.link_subject(remote, label, only, false)?;
                }
                _ => unknown.push((remote, label)),
            }
        }
        for (remote, label) in unknown {
            let create = matches!(
                self.choices.subjects.get(remote),
                Some(SubjectChoice::Create)
            );
            // Rien à confondre : chaque matière du profil a déjà la sienne.
            if create || free.is_empty() {
                self.create_subject(remote, label, create)?;
            } else {
                self.trial.questions.push(Question::Subject {
                    remote: remote.clone(),
                    label: label.clone(),
                });
            }
        }
        Ok(())
    }

    fn save_subject(&self, remote: &str, subject: Option<&SubjectId>) -> Result<()> {
        self.db.execute(
            "INSERT INTO school_subjects(profile_id, school_id, remote, subject_id)
             VALUES (?, ?, ?, ?)
             ON CONFLICT(profile_id, school_id, remote) DO UPDATE SET subject_id = excluded.subject_id",
            params![
                self.owner.as_str(),
                self.school,
                remote,
                subject.map(SubjectId::as_str)
            ],
        )?;
        Ok(())
    }

    fn link_subject(
        &mut self,
        remote: &str,
        label: &str,
        subject: &Subject,
        created: bool,
    ) -> Result<()> {
        self.save_subject(remote, Some(&subject.id))?;
        self.linked.insert(remote.to_owned(), subject.id.clone());
        self.report().subjects.push(Matched {
            label: label.to_owned(),
            subject: subject.id.clone(),
            name: subject.details.name.clone(),
            created,
        });
        Ok(())
    }

    /// `asked` : l'élève a demandé une nouvelle matière, même si une autre lui
    /// ressemble.
    fn create_subject(&mut self, remote: &str, label: &str, asked: bool) -> Result<()> {
        let present = subjects::all(self.db, self.owner)?;
        // Le même nom serait refusé, et deux libellés lus peuvent désigner la matière
        // tout juste créée.
        let created = |s: &Subject| {
            let mut matched = self.trial.report.subjects.iter();
            matched.any(|m| m.created && m.subject == s.id)
        };
        if let Some(same) = present.iter().find(|s| {
            name_key(&s.details.name) == name_key(label)
                || (!asked && created(s) && same_subject(&s.details.name, label))
        }) {
            return self.link_subject(remote, label, same, false);
        }
        let used = |color| present.iter().filter(|s| s.details.color == color).count();
        let color = PALETTE
            .into_iter()
            .min_by_key(|color| used(*color))
            .unwrap_or(PALETTE[0]);
        let details = SubjectDetails::new(label, color)
            .normalized()
            .map_err(|_| StoreError::Unreadable("matière importée"))?;
        match subjects::add(self.db, self.owner, &details)? {
            SubjectWrite::Done(subject) => self.link_subject(remote, label, &subject, true),
            _ => Err(StoreError::Unreadable("matière importée")),
        }
    }

    fn lessons(&mut self, batch: &Batch) -> Result<()> {
        let mut lessons: Vec<&Lesson> = batch.lessons.iter().collect();
        lessons.sort_by_key(|l| (l.day, l.hours.start(), l.hours.end()));
        let read: HashSet<&str> = lessons.iter().map(|l| l.remote.as_str()).collect();
        let weeks = timetable::calendar(self.db, self.owner)?;
        let mut manual = timetable::all(self.db, self.owner)?;
        manual.retain(|s| s.source == SlotSource::Manual);
        let mut follows = self.slot_answers()?;
        let mut touched: BTreeSet<(String, NaiveDate)> = BTreeSet::new();
        // Créneaux et jours qu'un cours d'état inconnu occupe aussi.
        let mut doubtful: HashSet<(String, NaiveDate)> = HashSet::new();
        for lesson in lessons {
            let Some(subject) = self.linked.get(&lesson.subject).cloned() else {
                continue;
            };
            let Some(row) = self.known_lesson(lesson, &subject, &read)? else {
                let Some(cancelled) = lesson.cancelled else {
                    self.report().uncertain += 1;
                    let occupied = overlapping(&manual, lesson, &subject, &weeks);
                    doubtful.extend(occupied.map(|s| (s.id.as_str().to_owned(), lesson.day)));
                    continue;
                };
                let place = self.place(lesson, &subject, &manual, &weeks, &mut follows)?;
                let slot = match place {
                    Place::Asked => continue,
                    Place::Slot(id) => {
                        self.report().lessons_linked += 1;
                        id
                    }
                    Place::New => {
                        self.report().lessons_added += 1;
                        let details = SlotDetails {
                            last: Some(lesson.day),
                            place: lesson.place.clone(),
                            ..SlotDetails::new(
                                subject.clone(),
                                lesson.day.weekday(),
                                lesson.hours,
                                lesson.day,
                            )
                        };
                        let source = SlotSource::School;
                        accepted(timetable::add(self.db, self.owner, &details, source)?)?.id
                    }
                };
                touched.insert((slot.as_str().to_owned(), lesson.day));
                self.save_lesson(lesson, &subject, Some(&slot), cancelled)?;
                continue;
            };
            if row.day != lesson.day {
                self.report().uncertain += 1;
                continue;
            }
            if lesson.cancelled.is_none() {
                self.report().uncertain += 1;
            }
            let cancelled = lesson.cancelled.unwrap_or(row.cancelled);
            if let Some(id) = &row.slot {
                if lesson.cancelled.is_none() {
                    doubtful.insert((id.as_str().to_owned(), lesson.day));
                }
                touched.insert((id.as_str().to_owned(), lesson.day));
                self.refresh_slot(id, &row, lesson)?;
            }
            if row.remote != lesson.remote {
                self.db.execute(
                    "UPDATE school_lessons SET remote = ?
                     WHERE profile_id = ? AND school_id = ? AND remote = ?",
                    [
                        &lesson.remote,
                        self.owner.as_str(),
                        self.school,
                        &row.remote,
                    ],
                )?;
            }
            self.save_lesson(lesson, &subject, row.slot.as_ref(), cancelled)?;
        }
        for at in touched {
            let doubt = doubtful.contains(&at);
            self.settle_cancellation(&SlotId::new(at.0), at.1, doubt, &weeks)?;
        }
        Ok(())
    }

    /// Le cours du dernier import, par son identifiant, ou par son jour, son heure et
    /// sa matière si la source a renommé celle-ci.
    fn known_lesson(
        &self,
        lesson: &Lesson,
        subject: &SubjectId,
        read: &HashSet<&str>,
    ) -> Result<Option<LessonRow>> {
        let (owner, school) = (self.owner.as_str(), self.school);
        let same = params![owner, school, lesson.remote];
        if let Some(row) = lesson_rows(self.db, "remote = ?3", same)?.pop() {
            return Ok(Some(row));
        }
        let found = lesson_rows(
            self.db,
            "day = ?3 AND start_minute = ?4 AND subject_id = ?5",
            params![
                owner,
                school,
                lesson.day.to_string(),
                lesson.hours.start().minutes(),
                subject.as_str()
            ],
        )?;
        Ok(found
            .into_iter()
            .find(|row| !read.contains(row.remote.as_str())))
    }

    fn save_lesson(
        &self,
        lesson: &Lesson,
        subject: &SubjectId,
        slot: Option<&SlotId>,
        cancelled: bool,
    ) -> Result<()> {
        self.db.execute(
            "INSERT INTO school_lessons(profile_id, school_id, remote, subject_id,
                 slot_id, day, start_minute, end_minute, place, cancelled)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(profile_id, school_id, remote) DO UPDATE SET
                 subject_id = excluded.subject_id, start_minute = excluded.start_minute,
                 end_minute = excluded.end_minute, place = excluded.place,
                 cancelled = excluded.cancelled",
            params![
                self.owner.as_str(),
                self.school,
                lesson.remote,
                subject.as_str(),
                slot.map(SlotId::as_str),
                lesson.day.to_string(),
                lesson.hours.start().minutes(),
                lesson.hours.end().minutes(),
                lesson.place,
                cancelled,
            ],
        )?;
        Ok(())
    }

    fn slot_answers(&self) -> Result<HashMap<SlotId, bool>> {
        let mut statement = self.db.prepare(
            "SELECT slot_id, followed FROM school_slots WHERE profile_id = ? AND school_id = ?",
        )?;
        let rows = statement.query_map([self.owner.as_str(), self.school], |r| {
            Ok((SlotId::new(r.get::<_, String>(0)?), r.get(1)?))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Cherche le cours parmi les créneaux saisis de la même matière.
    fn place(
        &mut self,
        lesson: &Lesson,
        subject: &SubjectId,
        manual: &[Slot],
        weeks: &WeekCalendar,
        follows: &mut HashMap<SlotId, bool>,
    ) -> Result<Place> {
        // Les mêmes heures d'abord, quelle que soit la réponse gardée pour le reste.
        if let Some(same) = overlapping(manual, lesson, subject, weeks)
            .find(|slot| slot.details.hours == lesson.hours)
        {
            return Ok(Place::Slot(same.id.clone()));
        }
        let mut asked = false;
        for slot in overlapping(manual, lesson, subject, weeks) {
            let answer = match follows.get(&slot.id) {
                Some(answer) => Some(*answer),
                None => {
                    let choice = self.choices.slots.get(&slot.id);
                    let answer = choice.map(|choice| *choice == SlotChoice::Follow);
                    if let Some(followed) = answer {
                        self.db.execute(
                            "INSERT INTO school_slots(profile_id, school_id, slot_id, followed)
                             VALUES (?, ?, ?, ?)",
                            params![self.owner.as_str(), self.school, slot.id.as_str(), followed],
                        )?;
                        follows.insert(slot.id.clone(), followed);
                    }
                    answer
                }
            };
            match answer {
                Some(true) => return Ok(Place::Slot(slot.id.clone())),
                Some(false) => {}
                None => {
                    asked = true;
                    self.ask_slot(&slot.id, lesson);
                }
            }
        }
        Ok(if asked { Place::Asked } else { Place::New })
    }

    /// Une question par créneau, et non par cours.
    fn ask_slot(&mut self, id: &SlotId, lesson: &Lesson) {
        for question in &mut self.trial.questions {
            if let Question::Slot { slot, lessons, .. } = question
                && slot == id
            {
                *lessons += 1;
                return;
            }
        }
        self.trial.questions.push(Question::Slot {
            slot: id.clone(),
            day: lesson.day,
            hours: lesson.hours,
            lessons: 1,
        });
    }

    /// Reprend les heures et le lieu d'un créneau importé. Un créneau saisi reste tel
    /// que l'élève l'a écrit.
    fn refresh_slot(&mut self, id: &SlotId, row: &LessonRow, lesson: &Lesson) -> Result<()> {
        let slot = self.slot(id)?;
        if slot.source == SlotSource::Manual {
            return Ok(());
        }
        let (hours, corrected) = merged(&slot.details.hours, &row.hours, &lesson.hours);
        let (place, moved) = merged(&slot.details.place, &row.place, &lesson.place);
        self.report().kept += usize::from(corrected || moved);
        let details = SlotDetails {
            hours,
            place,
            ..slot.details.clone()
        };
        if details != slot.details {
            let written = timetable::update(self.db, self.owner, id, slot.version, &details)?;
            accepted(written)?;
            self.report().lessons_updated += 1;
        }
        Ok(())
    }

    fn slot(&self, id: &SlotId) -> Result<Slot> {
        timetable::read(self.db, self.owner, id.as_str())?.ok_or(StoreError::Unreadable("créneau"))
    }

    /// Montre l'annulation d'un jour dont tous les cours lus sont annulés, ou retire
    /// celle qu'un import avait posée. Ce que l'élève a changé ce jour-là reste. Un
    /// `doubt` sur l'un des cours empêche de poser l'annulation, pas de la lever.
    ///
    /// Entre deux établissements du profil qui se contredisent, le cours reste affiché :
    /// mieux vaut venir pour rien que manquer un cours.
    fn settle_cancellation(
        &mut self,
        id: &SlotId,
        day: NaiveDate,
        doubt: bool,
        weeks: &WeekCalendar,
    ) -> Result<()> {
        let date = day.to_string();
        let key = [self.owner.as_str(), self.school, id.as_str(), &date];
        let (cancelled, imposed): (bool, Option<bool>) = self
            .db
            .prepare_cached(
                "SELECT min(cancelled), max(imposed) FROM school_lessons
                 WHERE profile_id = ? AND school_id = ? AND slot_id = ? AND day = ?",
            )?
            .query_row(key, |r| Ok((r.get(0)?, r.get(1)?)))?;
        // Les autres établissements : l'un d'eux maintient-il un cours, ou a-t-il posé
        // l'annulation ?
        let (maintained, imposed_elsewhere): (bool, bool) = self
            .db
            .prepare_cached(
                "SELECT coalesce(min(cancelled), 1) = 0, coalesce(max(imposed), 0)
                 FROM school_lessons
                 WHERE profile_id = ? AND school_id <> ? AND slot_id = ? AND day = ?",
            )?
            .query_row(key, |r| Ok((r.get(0)?, r.get(1)?)))?;
        let settled = if cancelled {
            imposed.is_some() || doubt
        } else {
            imposed.is_none() && !imposed_elsewhere
        };
        if settled {
            return Ok(());
        }
        let slot = self.slot(id)?;
        let local = slot.exceptions.get(&day);
        if cancelled && maintained && local.is_none() {
            self.report().uncertain += 1;
            return Ok(());
        }
        let lifted = !cancelled
            && (imposed == Some(true) || imposed_elsewhere)
            && local == Some(&Change::Cancelled);
        let posed = cancelled && local.is_none() && slot.details.occurs_on(day, weeks);
        if lifted || posed {
            let change = posed.then_some(Change::Cancelled);
            let version = slot.version;
            let written =
                timetable::except(self.db, self.owner, id, version, day, change.as_ref())?;
            accepted(written)?;
            if posed {
                self.report().cancelled += 1;
            } else {
                self.report().restored += 1;
            }
        } else if cancelled || imposed.is_some() {
            self.report().kept += 1;
        }
        if !cancelled {
            // Le cours est maintenu : plus aucun établissement n'a d'annulation à lever ce
            // jour-là, même si l'élève l'a déjà retirée. La prochaine sera la sienne.
            self.db.execute(
                "UPDATE school_lessons SET imposed = NULL
                 WHERE profile_id = ? AND slot_id = ? AND day = ?",
                [key[0], key[2], key[3]],
            )?;
        } else {
            self.db.execute(
                "UPDATE school_lessons SET imposed = ?5
                 WHERE profile_id = ?1 AND school_id = ?2 AND slot_id = ?3 AND day = ?4",
                params![key[0], key[1], key[2], key[3], posed],
            )?;
        }
        Ok(())
    }

    fn grades(&mut self, batch: &Batch) -> Result<()> {
        // Par matière du profil et par jour : l'identifiant d'une note peut changer
        // quand une autre s'ajoute le même jour.
        let mut groups: BTreeMap<(String, NaiveDate), Vec<&Grade>> = BTreeMap::new();
        for grade in &batch.grades {
            if let Some(subject) = self.linked.get(&grade.subject) {
                let key = (subject.as_str().to_owned(), grade.day);
                groups.entry(key).or_default().push(grade);
            }
        }
        let mut before = Known::new();
        for (subject, day) in groups.keys() {
            let rows = grade_rows(
                self.db,
                "subject_id = ?3 AND day = ?4",
                params![self.owner.as_str(), self.school, subject, day.to_string()],
            )?;
            let known = rows.into_iter().map(|row| row.received).collect();
            before.insert((subject.clone(), *day), known);
        }
        // Tout ce qui se reconnaît d'abord : ce qui reste est ensuite sûrement libre.
        let read: HashSet<&str> = batch.grades.iter().map(|g| g.remote.as_str()).collect();
        let mut left = Vec::new();
        for ((subject, day), grades) in groups {
            let subject = SubjectId::new(subject);
            for grade in self.recognized(&subject, day, grades, batch, &before)? {
                left.push((grade, subject.clone()));
            }
        }
        // Ce qu'un autre appareil a déjà importé d'abord : le reste ne s'y confond plus.
        let mut unknown = Vec::new();
        for (grade, subject) in left {
            if !self.imported_elsewhere(grade, &subject, &read)? {
                unknown.push((grade, subject));
            }
        }
        for (grade, subject) in unknown {
            self.new_grade(grade, &subject, &read)?;
        }
        Ok(())
    }

    /// Retrouve les notes d'un jour déjà reçues, et rend les autres.
    fn recognized<'g>(
        &mut self,
        subject: &SubjectId,
        day: NaiveDate,
        grades: Vec<&'g Grade>,
        batch: &Batch,
        before: &Known,
    ) -> Result<Vec<&'g Grade>> {
        let (owner, school) = (self.owner.as_str(), self.school);
        let mut rows = grade_rows(
            self.db,
            "subject_id = ?3 AND day = ?4",
            params![owner, school, subject.as_str(), day.to_string()],
        )?;
        // Une source aux identifiants vraiment stables peut changer la date.
        for grade in &grades {
            let same = params![owner, school, grade.remote];
            for row in grade_rows(self.db, "remote = ?3", same)? {
                if rows.iter().all(|known| known.rowid != row.rowid) {
                    rows.push(row);
                }
            }
        }
        // Une seule note avant et après, sous le même identifiant : elle est corrigée.
        // À plusieurs, l'identifiant ne suffit pas, car le rang a pu se décaler.
        // Pas si la même note paraît un autre jour : elle a sans doute été redatée.
        let alone = match (&rows[..], &grades[..]) {
            ([row], [_]) => !self.redated(row, subject, batch, before),
            _ => false,
        };
        let mut pairs: Vec<(&Grade, GradeRow)> = Vec::new();
        let mut left = grades;
        // D'abord ce qui n'a pas changé, de préférence sous le même identifiant.
        for (same_id, same_value) in [(true, true), (false, true), (true, false)] {
            left.retain(|grade| {
                let found = rows.iter().position(|row| {
                    let id = row.remote.as_deref() == Some(&grade.remote);
                    let value = row.received == grade.received && row.day == day;
                    (id || !same_id)
                        && if same_value {
                            value
                        } else {
                            alone || row.day != day
                        }
                });
                match found {
                    Some(at) => {
                        pairs.push((grade, rows.remove(at)));
                        false
                    }
                    None => true,
                }
            });
        }
        // Les identifiants se libèrent avant d'être redonnés.
        for row in pairs.iter().map(|(_, row)| row).chain(&rows) {
            self.db.execute(
                "UPDATE school_grades SET remote = NULL WHERE rowid = ?",
                [row.rowid],
            )?;
        }
        for (grade, row) in pairs {
            self.refresh_grade(grade, subject, row)?;
        }
        // Une note absente de la lecture n'est pas supprimée. Elle garde son
        // identifiant, sauf si une autre note lue le porte.
        for row in rows {
            if left.iter().all(|g| Some(&g.remote) != row.remote.as_ref()) {
                self.db.execute(
                    "UPDATE OR IGNORE school_grades SET remote = ? WHERE rowid = ?",
                    params![row.remote, row.rowid],
                )?;
            }
        }
        Ok(left)
    }

    /// Le lot contient-il, un autre jour proche, plus de notes de cette valeur que la
    /// base `before` cet import ? Les identifiants n'en disent rien, car les rangs se décalent.
    fn redated(&self, row: &GradeRow, subject: &SubjectId, batch: &Batch, before: &Known) -> bool {
        let (from, to) = around(row.day);
        let mut days: BTreeMap<NaiveDate, usize> = BTreeMap::new();
        for grade in &batch.grades {
            if grade.day != row.day
                && (from..=to).contains(&grade.day)
                && grade.received == row.received
                && self.linked.get(&grade.subject) == Some(subject)
            {
                *days.entry(grade.day).or_default() += 1;
            }
        }
        days.into_iter().any(|(day, read)| {
            let key = (subject.as_str().to_owned(), day);
            let known = before.get(&key).map_or(0, |known| {
                known.iter().filter(|k| **k == row.received).count()
            });
            read > known
        })
    }

    fn refresh_grade(&mut self, grade: &Grade, subject: &SubjectId, row: GradeRow) -> Result<()> {
        if let Some(id) = &row.exam {
            let before = Some((row.day, row.received));
            let updated = self.report_grade(id, before, grade)?;
            self.report().grades_updated += usize::from(updated);
        }
        self.save_grade(grade, subject, row.exam.as_ref(), Some(row.rowid))
    }

    /// Écrit la note sur l'évaluation. `true` si elle change.
    fn report_grade(
        &mut self,
        id: &ExamId,
        before: Option<(NaiveDate, Received)>,
        grade: &Grade,
    ) -> Result<bool> {
        let exam = exams::require_exam(self.db, self.owner, id.as_str())?;
        let (details, kept) = merge_grade(&exam.details, before, grade.day, grade.received);
        self.report().kept += usize::from(kept);
        if details == exam.details {
            return Ok(false);
        }
        accepted(exams::update(
            self.db,
            self.owner,
            id,
            exam.version,
            &details,
        )?)?;
        Ok(true)
    }

    /// `read` : identifiants des notes de ce lot.
    fn new_grade(
        &mut self,
        grade: &Grade,
        subject: &SubjectId,
        read: &HashSet<&str>,
    ) -> Result<()> {
        let mut rows = self.lost_grades(grade, subject, read)?;
        let mut candidates = self.similar_exams(grade, subject)?;
        candidates.extend(rows.iter().filter_map(|row| row.exam.clone()));
        match self.choices.grades.get(&grade.remote) {
            Some(GradeChoice::Same(id)) if candidates.contains(id) => {
                if let Some(at) = rows.iter().position(|row| row.exam.as_ref() == Some(id)) {
                    return self.refresh_grade(grade, subject, rows.remove(at));
                }
                self.report_grade(id, None, grade)?;
                self.report().grades_linked += 1;
                self.save_grade(grade, subject, Some(id), None)
            }
            Some(GradeChoice::Ignore) => self.save_grade(grade, subject, None, None),
            // Rien à confondre, ou l'élève dit qu'elle est nouvelle.
            choice
                if matches!(choice, Some(GradeChoice::New))
                    || (rows.is_empty() && candidates.is_empty()) =>
            {
                let details = ExamDetails {
                    scale: grade.received.scale,
                    coefficient: grade.received.coefficient,
                    outcome: Some(grade.received.outcome),
                    // La source ne donne pas de chapitre : aucun n'est inventé.
                    ..ExamDetails::new(subject.clone(), Vec::new(), ExamKind::Other, grade.day)
                };
                let source = ExamSource::School;
                let exam = accepted(exams::add(self.db, self.owner, &details, source)?)?;
                self.report().grades_added += 1;
                self.save_grade(grade, subject, Some(&exam.id), None)
            }
            _ => {
                self.trial.questions.push(Question::Grade {
                    remote: grade.remote.clone(),
                    subject: subject.clone(),
                    day: grade.day,
                    received: grade.received,
                    candidates,
                });
                Ok(())
            }
        }
    }

    /// Notes déjà reçues, à quelques jours près, que ce lot ne contient plus : la
    /// source a pu en changer la date ou la valeur.
    fn lost_grades(
        &self,
        grade: &Grade,
        subject: &SubjectId,
        read: &HashSet<&str>,
    ) -> Result<Vec<GradeRow>> {
        let (from, to) = around(grade.day);
        let mut rows = grade_rows(
            self.db,
            "subject_id = ?3 AND day BETWEEN ?4 AND ?5",
            params![
                self.owner.as_str(),
                self.school,
                subject.as_str(),
                from.to_string(),
                to.to_string()
            ],
        )?;
        rows.retain(|row| {
            let lost = row.remote.as_deref().is_none_or(|id| !read.contains(id));
            // Retirée par l'élève : la demander seulement si c'est sans doute la même.
            let same = row.day == grade.day || row.received == grade.received;
            lost && (row.exam.is_some() || same)
        });
        Ok(rows)
    }

    /// Relie une note déjà importée par un autre appareil du profil, puis synchronisée :
    /// même jour, même résultat et même coefficient. Faux si elle reste à examiner.
    fn imported_elsewhere(
        &mut self,
        grade: &Grade,
        subject: &SubjectId,
        read: &HashSet<&str>,
    ) -> Result<bool> {
        if self.choices.grades.contains_key(&grade.remote)
            || !self.lost_grades(grade, subject, read)?.is_empty()
        {
            return Ok(false);
        }
        for id in self.similar_exams(grade, subject)? {
            let exam = exams::require_exam(self.db, self.owner, id.as_str())?;
            if exam.source == ExamSource::School
                && exam.details.date == grade.day
                && exam.details.coefficient == grade.received.coefficient
                && same_result(&exam.details, grade.received)
            {
                self.report_grade(&id, None, grade)?;
                self.report().grades_linked += 1;
                self.save_grade(grade, subject, Some(&id), None)?;
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Évaluations qui peuvent être cette note : même matière, à quelques jours près,
    /// sans note liée. Un résultat différent un autre jour les écarte. Elles sont saisies,
    /// ou importées par un autre appareil : aucune correspondance d'ici ne les cite.
    fn similar_exams(&self, grade: &Grade, subject: &SubjectId) -> Result<Vec<ExamId>> {
        let (from, to) = around(grade.day);
        let near = exams::between(self.db, self.owner, from, to)?;
        // Matière créée par l'import sur deux appareils avant tout échange : il y en a deux
        // du même nom, et la note peut être arrivée dans l'autre.
        let every = subjects::all(self.db, self.owner)?;
        let name = every.iter().find(|s| s.id == *subject);
        let twins: HashSet<&SubjectId> = every
            .iter()
            .filter(|s| name.is_some_and(|n| same_subject(&s.details.name, &n.details.name)))
            .map(|s| &s.id)
            .collect();
        let mut similar = Vec::new();
        for exam in near {
            let details = &exam.details;
            let imported = exam.source == ExamSource::School;
            let linked = || -> Result<bool> {
                Ok(self.db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM school_grades
                     WHERE profile_id = ?1 AND (school_id = ?2 OR ?4) AND exam_id = ?3)",
                    params![self.owner.as_str(), self.school, exam.id.as_str(), imported],
                    |r| r.get(0),
                )?)
            };
            if (details.subject == *subject || (imported && twins.contains(&details.subject)))
                && (imported || details.state == ExamState::Planned)
                && (details.outcome.is_none()
                    || details.date == grade.day
                    || same_result(details, grade.received))
                && !linked()?
            {
                similar.push(exam.id);
            }
        }
        Ok(similar)
    }

    fn save_grade(
        &self,
        grade: &Grade,
        subject: &SubjectId,
        exam: Option<&ExamId>,
        replaced: Option<i64>,
    ) -> Result<()> {
        let received = grade.received;
        let (outcome, score) = exams::outcome_columns(Some(received.outcome));
        // Sans numéro, la base en attribue un nouveau.
        self.db.execute(
            "INSERT OR REPLACE INTO school_grades(rowid, profile_id, school_id, remote,
                 subject_id, exam_id, day, out_of, coefficient, outcome, score)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            params![
                replaced,
                self.owner.as_str(),
                self.school,
                grade.remote,
                subject.as_str(),
                exam.map(ExamId::as_str),
                grade.day.to_string(),
                received.scale.map(Scale::hundredths),
                received.coefficient.map(Coefficient::hundredths),
                outcome,
                score,
            ],
        )?;
        Ok(())
    }
}
