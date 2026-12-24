use super::{
    Result, Store, StoreError,
    courses::{courses_of, exists, notions_of},
    documents::{ANALYSIS, STUDENT, read_document, read_text},
    extractions, marked_copies,
};
use crate::{
    domain::{
        course::{ChapterId, NotionId},
        document::{Certainty, DocumentId, Transcript, Untrusted},
        exam::Scale,
        exam_format::{Feature, Format, Hints, MAX_EXAMPLES, Origin, QuestionKind, Sample},
        extraction::{About, Purpose},
        marked_copy::{Author, Fault, Seen},
        mock_exam::{
            Asked, FilledCopy, Grading, Level, Mark, MockExam, MockExamId, MockQuestion, Plan,
            Settings, corrected,
        },
        profile::{Invalid, ProfileId},
        subject::SubjectId,
    },
    usecases::{
        courses::Write,
        extractions::{Outgoing, Stamp},
        mock_exams::MockExams,
    },
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

const PLAN: StoreError = StoreError::Unreadable("sujet blanc");

/// Formes enregistrées. Un code ou un nombre inconnu rend l'objet illisible.
#[derive(Serialize, Deserialize)]
struct HintsRow {
    kinds: Vec<String>,
    questions: Option<usize>,
    total: Option<u32>,
    minutes: Option<u32>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum OriginRow {
    Observed(Vec<String>),
    Declared,
    Supposed,
}

type Features<T> = Vec<(T, OriginRow)>;

#[derive(Serialize, Deserialize)]
struct PlanRow {
    chapters: Vec<String>,
    notions: Vec<String>,
    level: String,
    questions: usize,
    total: u32,
    minutes: Option<u32>,
    examples: Vec<String>,
    unread: Vec<String>,
    seen_kinds: Features<String>,
    seen_questions: Features<usize>,
    seen_total: Features<u32>,
    seen_minutes: Features<u32>,
}

#[derive(Serialize, Deserialize)]
struct QuestionRow {
    kind: String,
    statement: String,
    choices: Vec<String>,
    answer: String,
    explanation: String,
    points: u32,
    notions: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct MarkRow {
    answer: String,
    points: Option<u32>,
    explanation: String,
    fault: Option<String>,
    certainty: String,
    confirmed: bool,
}

fn encode<T: Serialize>(value: &T) -> Result<String> {
    serde_json::to_string(value).map_err(|_| PLAN)
}

fn decode<T: for<'a> Deserialize<'a>>(raw: &str) -> Result<T> {
    serde_json::from_str(raw).map_err(|_| PLAN)
}

fn kind(code: &str) -> Result<QuestionKind> {
    let known = QuestionKind::ALL.into_iter().find(|k| k.code() == code);
    known.ok_or(PLAN)
}

fn scale(hundredths: u32) -> Result<Scale> {
    Scale::from_hundredths(hundredths).map_err(|_| PLAN)
}

fn documents(ids: Vec<String>) -> Vec<DocumentId> {
    ids.into_iter().map(DocumentId::new).collect()
}

fn names(ids: &[DocumentId]) -> Vec<String> {
    ids.iter().map(|id| id.as_str().to_owned()).collect()
}

fn pack<T, R>(features: &[Feature<T>], value: impl Fn(&T) -> R) -> Features<R> {
    let origin = |origin: &Origin| match origin {
        Origin::Observed(sources) => OriginRow::Observed(names(sources)),
        Origin::Declared => OriginRow::Declared,
        Origin::Supposed => OriginRow::Supposed,
    };
    (features.iter())
        .map(|f| (value(&f.value), origin(&f.origin)))
        .collect()
}

fn unpack<T, R>(rows: Features<R>, value: impl Fn(R) -> Result<T>) -> Result<Vec<Feature<T>>> {
    (rows.into_iter())
        .map(|(raw, origin)| {
            Ok(Feature {
                value: value(raw)?,
                origin: match origin {
                    OriginRow::Observed(sources) => Origin::Observed(documents(sources)),
                    OriginRow::Declared => Origin::Declared,
                    OriginRow::Supposed => Origin::Supposed,
                },
            })
        })
        .collect()
}

fn plan_row(plan: &Plan) -> PlanRow {
    let format = &plan.format;
    PlanRow {
        chapters: plan.chapters.iter().map(|c| c.as_str().into()).collect(),
        notions: plan.notions.iter().map(|n| n.as_str().into()).collect(),
        level: plan.level.code().into(),
        questions: plan.questions,
        total: plan.total.hundredths(),
        minutes: plan.minutes,
        examples: names(&format.examples),
        unread: names(&format.unread),
        seen_kinds: pack(&format.kinds, |kind| kind.code().into()),
        seen_questions: pack(&format.questions, |count| *count),
        seen_total: pack(&format.total, |total| total.hundredths()),
        seen_minutes: pack(&format.minutes, |minutes| *minutes),
    }
}

fn plan(subject: String, row: PlanRow) -> Result<Plan> {
    let level = Level::ALL.into_iter().find(|l| l.code() == row.level);
    Ok(Plan {
        subject: SubjectId::new(subject),
        chapters: row.chapters.into_iter().map(ChapterId::new).collect(),
        notions: row.notions.into_iter().map(NotionId::new).collect(),
        level: level.ok_or(PLAN)?,
        questions: row.questions,
        total: scale(row.total)?,
        minutes: row.minutes,
        format: Format {
            examples: documents(row.examples),
            unread: documents(row.unread),
            kinds: unpack(row.seen_kinds, |code| kind(&code))?,
            questions: unpack(row.seen_questions, Ok)?,
            total: unpack(row.seen_total, scale)?,
            minutes: unpack(row.seen_minutes, Ok)?,
        },
    })
}

fn text(raw: &Untrusted) -> String {
    raw.as_untrusted().to_owned()
}

fn question_row(q: &MockQuestion) -> QuestionRow {
    QuestionRow {
        kind: q.kind.code().into(),
        statement: text(&q.statement),
        choices: q.choices.iter().map(text).collect(),
        answer: text(&q.answer),
        explanation: text(&q.explanation),
        points: q.points.hundredths(),
        notions: q.notions.iter().map(|n| n.as_str().into()).collect(),
    }
}

fn question(row: QuestionRow) -> Result<MockQuestion> {
    Ok(MockQuestion {
        kind: kind(&row.kind)?,
        statement: Untrusted::new(&row.statement),
        choices: row.choices.iter().map(|c| Untrusted::new(c)).collect(),
        answer: Untrusted::new(&row.answer),
        explanation: Untrusted::new(&row.explanation),
        points: scale(row.points)?,
        notions: row.notions.into_iter().map(NotionId::new).collect(),
    })
}

fn mark_row(mark: &Mark) -> MarkRow {
    MarkRow {
        answer: text(&mark.answer),
        points: mark.points,
        explanation: text(&mark.explanation),
        fault: mark.fault.map(|fault| fault.code().into()),
        certainty: mark.certainty.code().into(),
        confirmed: mark.confirmed,
    }
}

fn mark(row: MarkRow) -> Result<Mark> {
    let fault = |code: String| Fault::ALL.into_iter().find(|f| f.code() == code);
    let certainty = (Certainty::ALL.into_iter()).find(|c| c.code() == row.certainty);
    Ok(Mark {
        answer: Untrusted::new(&row.answer),
        points: row.points,
        explanation: Untrusted::new(&row.explanation),
        fault: match row.fault {
            Some(code) => Some(fault(code).ok_or(PLAN)?),
            None => None,
        },
        certainty: certainty.ok_or(PLAN)?,
        confirmed: row.confirmed,
    })
}

/// Texte de l'élève, seulement s'il correspond aux pages actuelles.
fn verified(db: &Connection, owner: &ProfileId, id: &DocumentId) -> Result<Option<Transcript>> {
    Ok(read_text(db, owner, id, STUDENT)?.filter(|text| !text.outdated))
}

fn passages(text: Transcript) -> Vec<Untrusted> {
    text.passages
        .into_iter()
        .map(|passage| passage.text)
        .collect()
}

fn holds(db: &Connection, table: &str, owner: &ProfileId, document: &DocumentId) -> Result<bool> {
    let query =
        format!("SELECT EXISTS(SELECT 1 FROM {table} WHERE profile_id = ? AND document_id = ?)");
    Ok(db.query_row(&query, [owner.as_str(), document.as_str()], |r| r.get(0))?)
}

/// Le document est la photo d'un sujet blanc rempli.
pub(super) fn is_filled(db: &Connection, owner: &ProfileId, document: &DocumentId) -> Result<bool> {
    holds(db, "mock_copies", owner, document)
}

fn hints(db: &Connection, owner: &ProfileId, subject: &SubjectId) -> Result<Hints> {
    let raw: Option<String> = db
        .query_row(
            "SELECT content FROM format_hints WHERE profile_id = ? AND subject_id = ?",
            [owner.as_str(), subject.as_str()],
            |r| r.get(0),
        )
        .optional()?;
    let Some(raw) = raw else {
        return Ok(Hints::default());
    };
    let row: HintsRow = decode(&raw)?;
    Ok(Hints {
        kinds: row.kinds.iter().map(|k| kind(k)).collect::<Result<_>>()?,
        questions: row.questions,
        total: row.total.map(scale).transpose()?,
        minutes: row.minutes,
    })
}

/// Relit les exemples de la matière, du dernier ajouté au premier.
fn format(db: &Connection, owner: &ProfileId, subject: &SubjectId) -> Result<Format> {
    let mut statement = db.prepare(
        "SELECT document_id FROM format_examples WHERE profile_id = ? AND subject_id = ?
         ORDER BY rowid DESC",
    )?;
    let ids = statement
        .query_map([owner.as_str(), subject.as_str()], |r| r.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    let (mut samples, mut unread) = (Vec::new(), Vec::new());
    for id in documents(ids) {
        let Some(text) = verified(db, owner, &id)? else {
            unread.push(id);
            continue;
        };
        let mut sample = Sample::read(id.clone(), &passages(text));
        // Une copie corrigée (#30) en dit plus que son texte.
        if let Some(copy) = marked_copies::read_copy(db, owner, &id)? {
            let asked = copy.current().len();
            if asked > 0 {
                sample.questions = Some(asked);
            }
            sample.total = copy.exam.details.scale.or(sample.total);
        }
        samples.push(sample);
    }
    Ok(Format::new(&samples, unread, &hints(db, owner, subject)?))
}

const COLUMNS: &str = "m.id, m.created_utc, m.subject_id, s.name, m.plan, m.questions
    FROM mock_exams m JOIN subjects s ON s.profile_id = m.profile_id AND s.id = m.subject_id";

type Row = (String, i64, String, String, String, Option<String>);

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Row> {
    Ok((
        r.get(0)?,
        r.get(1)?,
        r.get(2)?,
        r.get(3)?,
        r.get(4)?,
        r.get(5)?,
    ))
}

fn mock((id, created_utc, subject_id, subject, raw, questions): Row) -> Result<MockExam> {
    let questions: Vec<QuestionRow> = match questions {
        Some(raw) => decode(&raw)?,
        None => Vec::new(),
    };
    Ok(MockExam {
        id: MockExamId::new(id),
        created_utc,
        subject,
        plan: plan(subject_id, decode(&raw)?)?,
        questions: questions.into_iter().map(question).collect::<Result<_>>()?,
    })
}

fn read_mock(db: &Connection, owner: &ProfileId, id: &MockExamId) -> Result<Option<MockExam>> {
    db.query_row(
        &format!("SELECT {COLUMNS} WHERE m.profile_id = ? AND m.id = ?"),
        [owner.as_str(), id.as_str()],
        row,
    )
    .optional()?
    .map(mock)
    .transpose()
}

/// Ce qui partirait pour composer un sujet : les exemples figés à la préparation, relus. Un
/// exemple que l'élève a retiré depuis ne part plus.
pub(super) fn composable(
    db: &Connection,
    owner: &ProfileId,
    id: &MockExamId,
) -> Result<Write<Outgoing>> {
    let Some(mock) = read_mock(db, owner, id)? else {
        return Ok(Write::Missing);
    };
    if !mock.questions.is_empty() {
        return Ok(Write::Refused(Invalid::MockComposed));
    }
    let mut texts = Vec::new();
    for example in &mock.plan.format.examples {
        let kept: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM format_examples
                 WHERE profile_id = ? AND document_id = ? AND subject_id = ?)",
            [owner.as_str(), example.as_str(), mock.plan.subject.as_str()],
            |r| r.get(0),
        )?;
        if !kept {
            return Ok(Write::Refused(Invalid::MissingExample));
        }
        let Some(text) = verified(db, owner, example)? else {
            return Ok(Write::Refused(Invalid::UnverifiedTranscript));
        };
        texts.extend(passages(text));
    }
    let mut title = db.prepare("SELECT title FROM notions WHERE profile_id = ? AND id = ?")?;
    let mut notions = Vec::new();
    for notion in &mock.plan.notions {
        let found: Option<String> = title
            .query_row([owner.as_str(), notion.as_str()], |r| r.get(0))
            .optional()?;
        notions.extend(found.map(|title| (notion.clone(), title)));
    }
    let mut title = db.prepare("SELECT title FROM chapters WHERE profile_id = ? AND id = ?")?;
    let mut chapters = Vec::new();
    for chapter in &mock.plan.chapters {
        let found = title.query_row([owner.as_str(), chapter.as_str()], |r| r.get(0));
        chapters.extend(found.optional()?);
    }
    Ok(Write::Done(Outgoing {
        stamp: Stamp::Plan,
        pages: Some(Vec::new()),
        texts,
        notions,
        brief: Some(mock.plan.brief(mock.subject, chapters)),
        paper: Vec::new(),
        formats: Vec::new(),
    }))
}

/// Faux si le sujet n'existe plus ou a déjà ses questions.
pub(super) fn is_open(db: &Connection, owner: &ProfileId, id: &MockExamId) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM mock_exams
             WHERE profile_id = ? AND id = ? AND questions IS NULL)",
        [owner.as_str(), id.as_str()],
        |r| r.get(0),
    )?)
}

pub(super) fn fill(
    db: &Connection,
    owner: &ProfileId,
    id: &MockExamId,
    questions: &[MockQuestion],
) -> Result<()> {
    let rows: Vec<QuestionRow> = questions.iter().map(question_row).collect();
    db.execute(
        "UPDATE mock_exams SET questions = ? WHERE profile_id = ? AND id = ?
             AND questions IS NULL",
        [&encode(&rows)?, owner.as_str(), id.as_str()],
    )?;
    Ok(())
}

pub(super) fn read_filled(
    db: &Connection,
    owner: &ProfileId,
    document: &DocumentId,
) -> Result<Option<FilledCopy>> {
    let link: Option<(String, String)> = db
        .query_row(
            "SELECT copy_key, mock_id FROM mock_copies WHERE profile_id = ? AND document_id = ?",
            [owner.as_str(), document.as_str()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((key, id)) = link else {
        return Ok(None);
    };
    let mock = read_mock(db, owner, &MockExamId::new(id))?.ok_or(PLAN)?;
    let found = read_document(db, owner, document)?.ok_or(PLAN)?;
    let mut seen = Seen {
        key,
        version: 0,
        analysis: 0,
        pages: found.content_version,
        text: verified(db, owner, document)?.map(|text| text.version),
    };
    let mut grading = |author, origin: &str| -> Result<Option<Grading>> {
        let row: Option<(i64, i64, Option<i64>, String)> = db
            .query_row(
                "SELECT version, document_version, text_version, content FROM mock_gradings
                 WHERE profile_id = ? AND document_id = ? AND origin = ?",
                [owner.as_str(), document.as_str(), origin],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        let Some((version, pages, text, content)) = row else {
            return Ok(None);
        };
        match author {
            Author::Student => seen.version = version,
            Author::Analysis => seen.analysis = version,
        }
        let marks: Vec<MarkRow> = decode(&content)?;
        Ok(Some(Grading {
            author,
            outdated: pages != seen.pages || text != seen.text,
            marks: marks.into_iter().map(mark).collect::<Result<_>>()?,
        }))
    };
    let written = grading(Author::Student, STUDENT)?;
    let proposed = grading(Author::Analysis, ANALYSIS)?;
    Ok(Some(FilledCopy {
        document: document.clone(),
        mock,
        seen,
        written,
        proposed,
    }))
}

/// De quoi une correction demandée maintenant serait tirée.
pub(super) fn stamp_of(
    db: &Connection,
    owner: &ProfileId,
    document: &DocumentId,
) -> Result<Option<Stamp>> {
    let seen = read_filled(db, owner, document)?.map(|copy| copy.seen);
    Ok(seen.and_then(|seen| {
        Some(Stamp::Copy {
            text: seen.text?,
            key: seen.key,
            pages: seen.pages,
        })
    }))
}

/// Ce qui partirait pour corriger une copie : son texte relu, le sujet et ses réponses.
pub(super) fn gradable(
    db: &Connection,
    owner: &ProfileId,
    document: &DocumentId,
) -> Result<Write<Outgoing>> {
    // Le document d'un autre est introuvable, pas seulement sans sujet.
    if !exists(db, "documents", owner, document.as_str())? {
        return Ok(Write::Missing);
    }
    let Some(copy) = read_filled(db, owner, document)? else {
        return Ok(Write::Refused(Invalid::NoFilledCopy));
    };
    let (Some(stamp), Some(text)) = (
        stamp_of(db, owner, document)?,
        verified(db, owner, document)?,
    ) else {
        return Ok(Write::Refused(Invalid::UnverifiedTranscript));
    };
    Ok(Write::Done(Outgoing {
        stamp,
        pages: Some(Vec::new()),
        texts: passages(text),
        notions: Vec::new(),
        brief: None,
        paper: copy.mock.questions.iter().map(Asked::from).collect(),
        formats: Vec::new(),
    }))
}

/// Remplace les corrections d'une origine, à l'état actuel des pages et du texte.
pub(super) fn replace_marks(
    db: &Connection,
    owner: &ProfileId,
    document: &DocumentId,
    origin: &str,
    marks: &[Mark],
) -> Result<()> {
    let rows: Vec<MarkRow> = marks.iter().map(mark_row).collect();
    db.execute(
        "INSERT INTO mock_gradings(profile_id, document_id, origin, version, document_version,
             text_version, content)
         SELECT d.profile_id, d.id, ?3, 1, d.content_version,
             (SELECT t.version FROM document_texts t
              WHERE t.profile_id = d.profile_id AND t.document_id = d.id
                  AND t.origin = 'student' AND t.document_version = d.content_version), ?4
         FROM documents d WHERE d.profile_id = ?1 AND d.id = ?2
         ON CONFLICT DO UPDATE SET version = version + 1,
             document_version = excluded.document_version,
             text_version = excluded.text_version, content = excluded.content",
        params![owner.as_str(), document.as_str(), origin, encode(&rows)?],
    )?;
    Ok(())
}

/// Une page retirée emporte les corrections qui en viennent peut-être.
pub(super) fn forget_text(db: &Connection, owner: &ProfileId, document: &DocumentId) -> Result<()> {
    db.execute(
        "DELETE FROM mock_gradings WHERE profile_id = ? AND document_id = ?",
        [owner.as_str(), document.as_str()],
    )?;
    Ok(())
}

impl MockExams for Store {
    type Error = StoreError;

    fn insert_example(
        &self,
        owner: &ProfileId,
        subject: &SubjectId,
        document: &DocumentId,
        now_utc: i64,
    ) -> Result<Write<()>> {
        self.committed(|db| {
            if !exists(db, "subjects", owner, subject.as_str())?
                || !exists(db, "documents", owner, document.as_str())?
            {
                return Ok(Write::Missing);
            }
            if is_filled(db, owner, document)? {
                return Ok(Write::Refused(Invalid::FilledMockCopy));
            }
            let others: usize = db.query_row(
                "SELECT count(*) FROM format_examples
                 WHERE profile_id = ? AND subject_id = ? AND document_id <> ?",
                [owner.as_str(), subject.as_str(), document.as_str()],
                |r| r.get(0),
            )?;
            if others >= MAX_EXAMPLES {
                return Ok(Write::Refused(Invalid::TooManyExamples));
            }
            let elsewhere: bool = db.query_row(
                "SELECT EXISTS(SELECT 1 FROM format_examples
                     WHERE profile_id = ? AND document_id = ? AND subject_id <> ?)",
                [owner.as_str(), document.as_str(), subject.as_str()],
                |r| r.get(0),
            )?;
            if elsewhere {
                extractions::cancel_composing(db, owner, document, now_utc)?;
                // Réinséré ensuite : il devient le dernier choisi de sa nouvelle matière.
                db.execute(
                    "DELETE FROM format_examples WHERE profile_id = ? AND document_id = ?",
                    [owner.as_str(), document.as_str()],
                )?;
            }
            db.execute(
                "INSERT INTO format_examples(profile_id, document_id, subject_id)
                 VALUES (?, ?, ?) ON CONFLICT DO NOTHING",
                [owner.as_str(), document.as_str(), subject.as_str()],
            )?;
            Ok(Write::Done(()))
        })
    }

    fn delete_example(
        &self,
        owner: &ProfileId,
        document: &DocumentId,
        now_utc: i64,
    ) -> Result<bool> {
        let tx = self.writing()?;
        let removed = tx.execute(
            "DELETE FROM format_examples WHERE profile_id = ? AND document_id = ?",
            [owner.as_str(), document.as_str()],
        )?;
        if removed > 0 {
            extractions::cancel_composing(&tx, owner, document, now_utc)?;
        }
        tx.commit()?;
        Ok(removed > 0)
    }

    fn load_format(
        &self,
        owner: &ProfileId,
        subject: &SubjectId,
    ) -> Result<Option<(Format, Hints)>> {
        let tx = self.reading()?;
        if !exists(&tx, "subjects", owner, subject.as_str())? {
            return Ok(None);
        }
        Ok(Some((
            format(&tx, owner, subject)?,
            hints(&tx, owner, subject)?,
        )))
    }

    fn save_hints(&self, owner: &ProfileId, subject: &SubjectId, hints: &Hints) -> Result<bool> {
        let tx = self.writing()?;
        if !exists(&tx, "subjects", owner, subject.as_str())? {
            return Ok(false);
        }
        let row = HintsRow {
            kinds: hints.kinds.iter().map(|k| k.code().into()).collect(),
            questions: hints.questions,
            total: hints.total.map(Scale::hundredths),
            minutes: hints.minutes,
        };
        tx.execute(
            "INSERT INTO format_hints(profile_id, subject_id, content) VALUES (?, ?, ?)
             ON CONFLICT DO UPDATE SET content = excluded.content",
            [owner.as_str(), subject.as_str(), &encode(&row)?],
        )?;
        tx.commit()?;
        Ok(true)
    }

    fn insert_mock(
        &self,
        owner: &ProfileId,
        subject: &SubjectId,
        chapters: &[ChapterId],
        settings: Settings,
        now_utc: i64,
    ) -> Result<Write<MockExam>> {
        self.committed(|db| {
            if !exists(db, "subjects", owner, subject.as_str())? {
                return Ok(Write::Missing);
            }
            let mut notions = Vec::new();
            for chapter in chapters {
                let of: Option<String> = db
                    .query_row(
                        "SELECT subject_id FROM chapters WHERE profile_id = ? AND id = ?",
                        [owner.as_str(), chapter.as_str()],
                        |r| r.get(0),
                    )
                    .optional()?;
                match of {
                    None => return Ok(Write::Missing),
                    Some(of) if of != subject.as_str() => {
                        return Ok(Write::Refused(Invalid::ChapterSubject));
                    }
                    Some(_) => (),
                }
                for course in courses_of(db, owner, chapter.as_str())? {
                    let found = notions_of(db, owner, course.id.as_str())?;
                    notions.extend(found.into_iter().map(|notion| notion.id));
                }
            }
            let format = format(db, owner, subject)?;
            let made = Plan::new(
                subject.clone(),
                chapters.to_vec(),
                notions,
                settings,
                format,
            );
            let made = match made {
                Ok(plan) => plan,
                Err(cause) => return Ok(Write::Refused(cause)),
            };
            let id: String = db.query_row(
                "INSERT INTO mock_exams(profile_id, subject_id, created_utc, plan)
                 VALUES (?, ?, ?, ?) RETURNING id",
                params![
                    owner.as_str(),
                    subject.as_str(),
                    now_utc,
                    encode(&plan_row(&made))?
                ],
                |r| r.get(0),
            )?;
            for example in &made.format.examples {
                db.execute(
                    "INSERT INTO mock_sources(profile_id, mock_id, document_id) VALUES (?, ?, ?)",
                    [owner.as_str(), &id, example.as_str()],
                )?;
            }
            let mock = read_mock(db, owner, &MockExamId::new(id))?;
            Ok(mock.map_or(Write::Missing, Write::Done))
        })
    }

    fn load_mock(&self, owner: &ProfileId, id: &MockExamId) -> Result<Option<MockExam>> {
        read_mock(&self.0, owner, id)
    }

    fn list_mocks(&self, owner: &ProfileId, subject: &SubjectId) -> Result<Option<Vec<MockExam>>> {
        let tx = self.reading()?;
        if !exists(&tx, "subjects", owner, subject.as_str())? {
            return Ok(None);
        }
        let mut statement = tx.prepare(&format!(
            "SELECT {COLUMNS} WHERE m.profile_id = ? AND m.subject_id = ?
             ORDER BY m.created_utc DESC, m.rowid DESC"
        ))?;
        let rows = statement
            .query_map([owner.as_str(), subject.as_str()], row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows.into_iter().map(mock).collect::<Result<_>>().map(Some)
    }

    fn delete_mock(&self, owner: &ProfileId, id: &MockExamId, now_utc: i64) -> Result<bool> {
        let tx = self.writing()?;
        // Note d'abord ce qui reste à effacer chez le fournisseur : le sujet, puis les
        // corrections en cours de ses copies.
        extractions::cancel(&tx, owner, Some(&About::Mock(id.clone())), now_utc)?;
        for document in filled_of(&tx, owner, id)? {
            extractions::cancel_grading(&tx, owner, &document, now_utc)?;
        }
        let deleted = tx.execute(
            "DELETE FROM mock_exams WHERE profile_id = ? AND id = ?",
            [owner.as_str(), id.as_str()],
        )?;
        tx.commit()?;
        Ok(deleted > 0)
    }

    fn attach_filled(
        &self,
        owner: &ProfileId,
        id: &MockExamId,
        document: &DocumentId,
    ) -> Result<Write<FilledCopy>> {
        self.committed(|db| {
            let Some(mock) = read_mock(db, owner, id)? else {
                return Ok(Write::Missing);
            };
            if !exists(db, "documents", owner, document.as_str())? {
                return Ok(Write::Missing);
            }
            if mock.questions.is_empty() {
                return Ok(Write::Refused(Invalid::NoQuestion));
            }
            for table in ["copies", "format_examples", "mock_sources"] {
                if holds(db, table, owner, document)? {
                    return Ok(Write::Refused(Invalid::DocumentInUse));
                }
            }
            let current = read_filled(db, owner, document)?;
            if current.is_none_or(|copy| copy.mock.id != *id) {
                // Les corrections de l'ancien sujet partent avec le rattachement.
                db.execute(
                    "DELETE FROM mock_copies WHERE profile_id = ? AND document_id = ?",
                    [owner.as_str(), document.as_str()],
                )?;
                db.execute(
                    "INSERT INTO mock_copies(profile_id, document_id, mock_id) VALUES (?, ?, ?)",
                    [owner.as_str(), document.as_str(), id.as_str()],
                )?;
            }
            Ok(read_filled(db, owner, document)?.map_or(Write::Missing, Write::Done))
        })
    }

    fn detach_filled(&self, owner: &ProfileId, document: &DocumentId) -> Result<bool> {
        let detached = self.0.execute(
            "DELETE FROM mock_copies WHERE profile_id = ? AND document_id = ?",
            [owner.as_str(), document.as_str()],
        )?;
        Ok(detached > 0)
    }

    fn load_filled(&self, owner: &ProfileId, document: &DocumentId) -> Result<Option<FilledCopy>> {
        let tx = self.reading()?;
        read_filled(&tx, owner, document)
    }

    fn list_filled(&self, owner: &ProfileId, id: &MockExamId) -> Result<Option<Vec<DocumentId>>> {
        let tx = self.reading()?;
        if !exists(&tx, "mock_exams", owner, id.as_str())? {
            return Ok(None);
        }
        filled_of(&tx, owner, id).map(Some)
    }

    fn save_marks(
        &self,
        owner: &ProfileId,
        document: &DocumentId,
        seen: &Seen,
        marks: &[Mark],
    ) -> Result<Write<FilledCopy>> {
        self.committed(|db| {
            let Some(copy) = read_filled(db, owner, document)? else {
                return Ok(Write::Missing);
            };
            if copy.seen != *seen {
                return Ok(Write::Stale);
            }
            let shown = copy.current().map(|grading| &grading.marks[..]);
            let marks = match corrected(marks, shown, &copy.mock.questions) {
                Ok(marks) => marks,
                Err(cause) => return Ok(Write::Refused(cause)),
            };
            replace_marks(db, owner, document, STUDENT, &marks)?;
            Ok(read_filled(db, owner, document)?.map_or(Write::Missing, Write::Done))
        })
    }
}

fn filled_of(db: &Connection, owner: &ProfileId, id: &MockExamId) -> Result<Vec<DocumentId>> {
    let mut statement = db.prepare(
        "SELECT document_id FROM mock_copies WHERE profile_id = ? AND mock_id = ? ORDER BY rowid",
    )?;
    let found = statement.query_map([owner.as_str(), id.as_str()], |r| r.get(0))?;
    Ok(documents(found.collect::<rusqlite::Result<_>>()?))
}

/// Ce qu'une tâche de ce type enverrait, si elle va avec cet objet.
pub(super) fn outgoing(
    db: &Connection,
    owner: &ProfileId,
    about: &About,
    purpose: Purpose,
) -> Result<Write<Outgoing>> {
    match (about, purpose) {
        (About::Mock(id), Purpose::Compose) => composable(db, owner, id),
        (About::Document(id), Purpose::Grade) => gradable(db, owner, id),
        _ => Ok(Write::Missing),
    }
}
