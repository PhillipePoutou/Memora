use super::{
    Result, Store, StoreError,
    courses::{day, exists, read},
    preparations,
};
use crate::{
    domain::{
        course::{Chapter, ChapterId},
        exam::{Exam, ExamDetails, ExamId, ExamKind, ExamSource, ExamState, Outcome, Scale},
        preparation::Preparation,
        profile::{Invalid, ProfileId},
        subject::{Coefficient, SubjectId},
    },
    usecases::{courses::Write, exams::Exams},
};
use chrono::NaiveDate;
use rusqlite::{Connection, OptionalExtension, Row, params};

const COLUMNS: &str = "id, version, created_utc, source, subject_id, kind, day, state, teacher, \
     out_of, coefficient, outcome, score";

const KINDS: [(ExamKind, &str); 7] = [
    (ExamKind::Test, "test"),
    (ExamKind::Quiz, "quiz"),
    (ExamKind::Oral, "oral"),
    (ExamKind::Homework, "homework"),
    (ExamKind::Mock, "mock"),
    (ExamKind::Exam, "exam"),
    (ExamKind::Other, "other"),
];

impl Exams for Store {
    type Error = StoreError;

    fn insert_exam(&self, owner: &ProfileId, details: &ExamDetails) -> Result<Write<Exam>> {
        self.committed(|db| add(db, owner, details, ExamSource::Manual))
    }

    fn load_exam(&self, owner: &ProfileId, id: &ExamId) -> Result<Option<Exam>> {
        read_exam(&*self.reading()?, owner, id.as_str())
    }

    fn list_exams(
        &self,
        owner: &ProfileId,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Option<Vec<Exam>>> {
        let tx = self.reading()?;
        let known: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM profiles WHERE id = ?)",
            [owner.as_str()],
            |r| r.get(0),
        )?;
        if !known {
            return Ok(None);
        }
        Ok(Some(between(&tx, owner, from, to)?))
    }

    fn update_exam(
        &self,
        owner: &ProfileId,
        id: &ExamId,
        version: i64,
        details: &ExamDetails,
    ) -> Result<Write<Exam>> {
        self.committed(|db| update(db, owner, id, version, details))
    }

    fn preview_exam_update(
        &self,
        owner: &ProfileId,
        id: &ExamId,
        version: i64,
        details: &ExamDetails,
    ) -> Result<Write<Vec<Preparation>>> {
        // La vraie écriture, puis abandonnée avec sa transaction : l'aperçu ne peut pas
        // suivre une autre règle qu'elle.
        let tx = self.writing()?;
        let mut removed = preparations::of_exam(&tx, owner, id)?;
        done!(update(&tx, owner, id, version, details));
        let kept = preparations::of_exam(&tx, owner, id)?;
        // Par identifiant : la date du contrôle, lue avec chaque préparation, a pu changer.
        removed.retain(|p| kept.iter().all(|k| k.id != p.id));
        Ok(Write::Done(removed))
    }

    fn delete_exam(&self, owner: &ProfileId, id: &ExamId, version: i64) -> Result<Write<()>> {
        self.committed(|db| {
            let Some(current) = read_exam(db, owner, id.as_str())? else {
                return Ok(Write::Missing);
            };
            if current.version != version {
                return Ok(Write::Stale);
            }
            // Les liaisons et les préparations partent avec elle, par les clés étrangères.
            db.execute(
                "DELETE FROM exams WHERE profile_id = ? AND id = ?",
                [owner.as_str(), id.as_str()],
            )?;
            Ok(Write::Done(()))
        })
    }
}

pub(super) fn add(
    db: &Connection,
    owner: &ProfileId,
    details: &ExamDetails,
    source: ExamSource,
) -> Result<Write<Exam>> {
    if let Some(refused) = refused(db, owner, details)? {
        return Ok(refused);
    }
    let (outcome, score) = outcome_columns(details.outcome);
    let id: String = db.query_row(
        "INSERT INTO exams(profile_id, source, subject_id, kind, day, state, teacher,
             out_of, coefficient, outcome, score)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) RETURNING id",
        params![
            owner.as_str(),
            source_name(source),
            details.subject.as_str(),
            kind_name(details.kind),
            details.date.to_string(),
            state_name(details.state),
            details.teacher,
            details.scale.map(Scale::hundredths),
            details.coefficient.map(Coefficient::hundredths),
            outcome,
            score,
        ],
        |r| r.get(0),
    )?;
    link(db, owner, &id, &details.chapters)?;
    Ok(Write::Done(require_exam(db, owner, &id)?))
}

fn source_name(source: ExamSource) -> &'static str {
    match source {
        ExamSource::Manual => "manual",
        ExamSource::School => "school",
    }
}

pub(super) fn update(
    db: &Connection,
    owner: &ProfileId,
    id: &ExamId,
    version: i64,
    details: &ExamDetails,
) -> Result<Write<Exam>> {
    let Some(current) = read_exam(db, owner, id.as_str())? else {
        return Ok(Write::Missing);
    };
    if current.version != version {
        return Ok(Write::Stale);
    }
    if current.details == *details {
        return Ok(Write::Done(current));
    }
    if let Some(refused) = refused(db, owner, details)? {
        return Ok(refused);
    }
    let (outcome, score) = outcome_columns(details.outcome);
    db.execute(
        "UPDATE exams SET subject_id = ?, kind = ?, day = ?, state = ?, teacher = ?,
             out_of = ?, coefficient = ?, outcome = ?, score = ?, version = version + 1
         WHERE profile_id = ? AND id = ?",
        params![
            details.subject.as_str(),
            kind_name(details.kind),
            details.date.to_string(),
            state_name(details.state),
            details.teacher,
            details.scale.map(Scale::hundredths),
            details.coefficient.map(Coefficient::hundredths),
            outcome,
            score,
            owner.as_str(),
            id.as_str(),
        ],
    )?;
    db.execute(
        "DELETE FROM exam_chapters WHERE profile_id = ? AND exam_id = ?",
        [owner.as_str(), id.as_str()],
    )?;
    link(db, owner, id.as_str(), &details.chapters)?;
    preparations::settle(db, owner, id)?;
    Ok(Write::Done(require_exam(db, owner, id.as_str())?))
}

pub(super) fn between(
    db: &Connection,
    owner: &ProfileId,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Vec<Exam>> {
    // Sans jointure sur les chapitres : une évaluation donne une seule ligne.
    let mut statement = db.prepare(
        "SELECT id FROM exams WHERE profile_id = ? AND day BETWEEN ? AND ?
         ORDER BY day, created_utc, rowid",
    )?;
    let mut rows = statement.query([owner.as_str(), &from.to_string(), &to.to_string()])?;
    let mut exams = Vec::new();
    while let Some(row) = rows.next()? {
        exams.push(require_exam(db, owner, &row.get::<_, String>(0)?)?);
    }
    Ok(exams)
}

/// Matière ou chapitre absent de ce profil, ou chapitre d'une autre matière.
fn refused<T>(
    db: &Connection,
    owner: &ProfileId,
    details: &ExamDetails,
) -> Result<Option<Write<T>>> {
    if !exists(db, "subjects", owner, details.subject.as_str())? {
        return Ok(Some(Write::Missing));
    }
    for id in &details.chapters {
        let Some(chapter) = read::<Chapter>(db, owner, id.as_str())? else {
            return Ok(Some(Write::Missing));
        };
        if chapter.subject_id != details.subject {
            return Ok(Some(Write::Refused(Invalid::ChapterSubject)));
        }
    }
    Ok(None)
}

fn link(db: &Connection, owner: &ProfileId, exam: &str, chapters: &[ChapterId]) -> Result<()> {
    let mut insert =
        db.prepare("INSERT INTO exam_chapters(profile_id, exam_id, chapter_id) VALUES (?, ?, ?)")?;
    for chapter in chapters {
        insert.execute([owner.as_str(), exam, chapter.as_str()])?;
    }
    Ok(())
}

pub(super) fn require_exam(db: &Connection, owner: &ProfileId, id: &str) -> Result<Exam> {
    read_exam(db, owner, id)?.ok_or(StoreError::Unreadable("évaluation"))
}

pub(super) fn read_exam(db: &Connection, owner: &ProfileId, id: &str) -> Result<Option<Exam>> {
    let found = db
        .query_row(
            &format!("SELECT {COLUMNS} FROM exams WHERE profile_id = ? AND id = ?"),
            [owner.as_str(), id],
            |r| Ok(decode(r)),
        )
        .optional()?
        .transpose()?;
    let Some(mut exam) = found else {
        return Ok(None);
    };
    let mut statement = db.prepare(
        "SELECT chapter_id FROM exam_chapters WHERE profile_id = ? AND exam_id = ?
         ORDER BY chapter_id",
    )?;
    let mut rows = statement.query([owner.as_str(), id])?;
    while let Some(row) = rows.next()? {
        exam.details
            .chapters
            .push(ChapterId::new(row.get::<_, String>(0)?));
    }
    Ok(Some(exam))
}

/// Lit une ligne dans l'ordre de `COLUMNS`, sans les chapitres.
fn decode(row: &Row<'_>) -> Result<Exam> {
    let source = match row.get::<_, String>(3)?.as_str() {
        "manual" => ExamSource::Manual,
        "school" => ExamSource::School,
        _ => return Err(StoreError::Unreadable("source de l'évaluation")),
    };
    let kind: String = row.get(5)?;
    let kind = KINDS
        .iter()
        .find(|(_, name)| *name == kind)
        .ok_or(StoreError::Unreadable("type d'évaluation"))?
        .0;
    let state = match row.get::<_, String>(7)?.as_str() {
        "planned" => ExamState::Planned,
        "cancelled" => ExamState::Cancelled,
        _ => return Err(StoreError::Unreadable("état de l'évaluation")),
    };
    let outcome = read_outcome(row.get(11)?, row.get(12)?)?;
    Ok(Exam {
        id: ExamId::new(row.get::<_, String>(0)?),
        version: row.get(1)?,
        created_utc: row.get(2)?,
        source,
        details: ExamDetails {
            subject: SubjectId::new(row.get::<_, String>(4)?),
            chapters: Vec::new(),
            kind,
            date: day(row.get(6)?)?,
            state,
            teacher: row.get(8)?,
            scale: read_scale(row.get(9)?)?,
            coefficient: read_coefficient(row.get(10)?)?,
            outcome,
        },
    })
}

pub(super) fn read_outcome(name: Option<String>, score: Option<u32>) -> Result<Option<Outcome>> {
    Ok(match (name.as_deref(), score) {
        (None, None) => None,
        (Some("score"), Some(points)) => Some(Outcome::Score(points)),
        (Some("absent"), None) => Some(Outcome::Absent),
        (Some("not_graded"), None) => Some(Outcome::NotGraded),
        _ => return Err(StoreError::Unreadable("note")),
    })
}

pub(super) fn read_scale(value: Option<u32>) -> Result<Option<Scale>> {
    value
        .map(Scale::from_hundredths)
        .transpose()
        .map_err(|_| StoreError::Unreadable("barème"))
}

pub(super) fn read_coefficient(value: Option<u32>) -> Result<Option<Coefficient>> {
    value
        .map(Coefficient::from_hundredths)
        .transpose()
        .map_err(|_| StoreError::Unreadable("coefficient"))
}

fn kind_name(kind: ExamKind) -> &'static str {
    match kind {
        ExamKind::Test => "test",
        ExamKind::Quiz => "quiz",
        ExamKind::Oral => "oral",
        ExamKind::Homework => "homework",
        ExamKind::Mock => "mock",
        ExamKind::Exam => "exam",
        ExamKind::Other => "other",
    }
}

fn state_name(state: ExamState) -> &'static str {
    match state {
        ExamState::Planned => "planned",
        ExamState::Cancelled => "cancelled",
    }
}

pub(super) fn outcome_columns(outcome: Option<Outcome>) -> (Option<&'static str>, Option<u32>) {
    match outcome {
        None => (None, None),
        Some(Outcome::Score(points)) => (Some("score"), Some(points)),
        Some(Outcome::Absent) => (Some("absent"), None),
        Some(Outcome::NotGraded) => (Some("not_graded"), None),
    }
}

#[cfg(test)]
mod tests {
    use super::{super::migrations, *};
    use crate::usecases::{Error, exams as usecases};

    /// Base au schéma `schema`, avec deux profils, leurs matières et chapitres.
    fn open(schema: usize) -> Connection {
        let mut db = Connection::open_in_memory().unwrap();
        migrations::run_first(&mut db, schema).unwrap();
        db.execute_batch(
            "INSERT INTO profiles(id, name) VALUES ('a', 'A'), ('b', 'B');
             INSERT INTO subjects(id, profile_id, name, color, icon, coefficient)
             VALUES ('m', 'a', 'Maths', '#000000', 'generic', 100),
                    ('n', 'b', 'Maths', '#000000', 'generic', 100);
             INSERT INTO chapters(id, profile_id, subject_id, title)
             VALUES ('c', 'a', 'm', 'Fractions'), ('d', 'a', 'm', 'Angles'),
                    ('e', 'b', 'n', 'Fractions')",
        )
        .unwrap();
        db
    }

    fn details(chapter: &str) -> ExamDetails {
        ExamDetails::new(
            SubjectId::new("m"),
            vec![ChapterId::new(chapter)],
            ExamKind::Test,
            "2026-12-21".parse().unwrap(),
        )
    }

    #[test]
    fn chapters_from_the_previous_schema_can_be_assessed() {
        let store = Store::prepare(open(6)).unwrap();
        assert!(usecases::create(&store, &ProfileId::new("a"), details("c")).is_ok());
    }

    /// Les contraintes tiennent sans passer par les cas d'usage.
    #[test]
    fn the_database_refuses_cross_profile_links_and_false_marks() {
        let store = Store::prepare(open(6)).unwrap();
        let exam = usecases::create(&store, &ProfileId::new("a"), details("c")).unwrap();
        let refused = |sql: &str, constraint: &str| {
            let error = store.0.execute(sql, []).expect_err(sql).to_string();
            assert!(error.contains(constraint), "{sql} : {error}");
        };
        for sql in [
            "INSERT INTO exams(profile_id, source, subject_id, kind, day, state)
             VALUES ('b', 'manual', 'm', 'test', '2026-12-21', 'planned')",
            "INSERT INTO exam_chapters SELECT 'a', id, 'e' FROM exams",
            "INSERT INTO exam_chapters SELECT 'b', id, 'e' FROM exams",
        ] {
            refused(sql, "FOREIGN KEY");
        }
        for change in [
            "out_of = 0",
            "coefficient = 0",
            "outcome = 'score'",
            "score = 0, out_of = 2000",
            "outcome = 'absent', score = 0, out_of = 2000",
            "outcome = 'score', score = 0",
            "outcome = 'score', score = 2001, out_of = 2000",
            "outcome = 'absent', state = 'cancelled'",
            "day = '2026-02-30'",
        ] {
            refused(&format!("UPDATE exams SET {change}"), "CHECK");
        }
        assert_eq!(
            usecases::exam(&store, &ProfileId::new("a"), &exam.id),
            Ok(exam)
        );
    }

    #[test]
    fn a_failed_update_keeps_the_chapters_and_the_version() {
        let store = Store::prepare(open(6)).unwrap();
        let a = ProfileId::new("a");
        let exam = usecases::create(&store, &a, details("c")).unwrap();
        // La panne survient après l'écriture de l'évaluation.
        store
            .0
            .execute_batch(
                "CREATE TRIGGER panne BEFORE INSERT ON exam_chapters
                 BEGIN SELECT RAISE(ABORT, 'panne'); END",
            )
            .unwrap();
        let result = usecases::update(&store, &a, &exam.id, exam.version, details("d"));
        assert!(matches!(result, Err(Error::Storage(_))));
        let other = usecases::create(&store, &a, details("d"));
        assert!(matches!(other, Err(Error::Storage(_))));
        let day = "2026-12-21".parse().unwrap();
        assert_eq!(usecases::agenda(&store, &a, day, day), Ok(vec![exam]));
    }
}
