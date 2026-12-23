use super::{
    Result, Store, StoreError,
    courses::{courses_of, day, exists, notions_of, read, target_parts},
    documents::{ANALYSIS, STUDENT, read_document, read_text},
    exams::{read_exam, require_exam},
    history,
    mock_exams::is_filled,
    redistribution::shift,
    reschedule::looked,
};
use crate::{
    domain::{
        course::{Notion, NotionId},
        cycle::{Cycle, CycleId, Target},
        document::{Certainty, DocumentId, Untrusted},
        exam::{ExamId, ExamState, Scale},
        marked_copy::{
            Author, Breakdown, Decision, Fault, MarkedCopy, Place, Question, Seen, Suggestion,
            cautious, gaps,
        },
        profile::{Invalid, ProfileId},
        redistribution::Origin,
        reschedule,
    },
    usecases::{
        courses::Write,
        extractions::{Outgoing, Stamp},
        marked_copies::MarkedCopies,
    },
};
use chrono::NaiveDate;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

fn encode(questions: &[Question]) -> String {
    let questions: Vec<Value> = (questions.iter())
        .map(|q| {
            let notions: Vec<&str> = q.notions.iter().map(NotionId::as_str).collect();
            json!({
                "label": q.label.as_untrusted(),
                "answer": q.answer.as_untrusted(),
                "comment": q.comment.as_untrusted(),
                "explanation": q.explanation.as_untrusted(),
                "points": q.points,
                "scale": q.scale.map(Scale::hundredths),
                "notions": notions,
                "fault": q.fault.map(Fault::code),
                "certainty": q.certainty.code(),
                "confirmed": q.confirmed,
            })
        })
        .collect();
    Value::Array(questions).to_string()
}

fn decode(raw: &str) -> Option<Vec<Question>> {
    let value: Value = serde_json::from_str(raw).ok()?;
    let question = |value: &Value| {
        let text = |name: &str| Some(Untrusted::new(value.get(name)?.as_str()?));
        let number = |name: &str| match value.get(name)? {
            Value::Null => Some(None),
            number => Some(Some(u32::try_from(number.as_u64()?).ok()?)),
        };
        let code = value.get("certainty")?.as_str()?;
        Some(Question {
            label: text("label")?,
            answer: text("answer")?,
            comment: text("comment")?,
            explanation: text("explanation")?,
            points: number("points")?,
            scale: match number("scale")? {
                Some(scale) => Some(Scale::from_hundredths(scale).ok()?),
                None => None,
            },
            notions: (value.get("notions")?.as_array()?.iter())
                .map(|id| id.as_str().map(NotionId::new))
                .collect::<Option<_>>()?,
            fault: match value.get("fault")? {
                Value::Null => None,
                fault => {
                    let code = fault.as_str()?;
                    Some(Fault::ALL.into_iter().find(|f| f.code() == code)?)
                }
            },
            certainty: Certainty::ALL.into_iter().find(|c| c.code() == code)?,
            confirmed: value.get("confirmed")?.as_bool()?,
        })
    };
    value.as_array()?.iter().map(question).collect()
}

/// Rattachement du document : sa clé et son évaluation.
fn link(
    db: &Connection,
    owner: &ProfileId,
    document: &DocumentId,
) -> Result<Option<(String, ExamId)>> {
    let row = db
        .query_row(
            "SELECT copy_key, exam_id FROM copies WHERE profile_id = ? AND document_id = ?",
            [owner.as_str(), document.as_str()],
            |r| Ok((r.get(0)?, ExamId::new(r.get::<_, String>(1)?))),
        )
        .optional()?;
    Ok(row)
}

/// Une page retirée emporte les questions qui en viennent peut-être.
pub(super) fn forget_text(db: &Connection, owner: &ProfileId, document: &DocumentId) -> Result<()> {
    db.execute(
        "DELETE FROM copy_questions WHERE profile_id = ? AND document_id = ?",
        [owner.as_str(), document.as_str()],
    )?;
    Ok(())
}

/// De quoi une analyse demandée maintenant serait tirée. `None` si la copie n'est pas
/// rattachée, ou si l'élève n'en a pas relu le texte.
pub(super) fn stamp_of(
    db: &Connection,
    owner: &ProfileId,
    document: &DocumentId,
) -> Result<Option<Stamp>> {
    let Some(seen) = read_copy(db, owner, document)?.map(|copy| copy.seen) else {
        return Ok(None);
    };
    Ok(seen.text.map(|text| Stamp::Copy {
        key: seen.key,
        pages: seen.pages,
        text,
    }))
}

/// Notions des chapitres de l'évaluation, dans l'ordre des cours.
fn notions(db: &Connection, owner: &ProfileId, copy: &MarkedCopy) -> Result<Vec<(Notion, Place)>> {
    let mut found = Vec::new();
    for chapter in &copy.exam.details.chapters {
        for course in courses_of(db, owner, chapter.as_str())? {
            for notion in notions_of(db, owner, course.id.as_str())? {
                let place = Place {
                    notion: notion.id.clone(),
                    course: course.id.clone(),
                    chapter: chapter.clone(),
                };
                found.push((notion, place));
            }
        }
    }
    Ok(found)
}

/// Ce qui partirait pour l'analyse d'une copie : le texte de l'élève et des titres.
pub(super) fn assessable(
    db: &Connection,
    owner: &ProfileId,
    document: &DocumentId,
) -> Result<Write<Outgoing>> {
    let Some(copy) = read_copy(db, owner, document)? else {
        return Ok(Write::Refused(Invalid::NoMarkedCopy));
    };
    let Some(stamp) = stamp_of(db, owner, document)? else {
        return Ok(Write::Refused(Invalid::UnverifiedTranscript));
    };
    let text = read_text(db, owner, document, STUDENT)?;
    let passages = text.map(|text| text.passages).unwrap_or_default();
    Ok(Write::Done(Outgoing {
        stamp,
        pages: Some(Vec::new()),
        texts: passages.into_iter().map(|passage| passage.text).collect(),
        notions: (notions(db, owner, &copy)?.into_iter())
            .map(|(notion, _)| (notion.id, notion.details.title))
            .collect(),
        brief: None,
        paper: Vec::new(),
        formats: Vec::new(),
    }))
}

/// Remplace les questions d'une origine, à l'état actuel des pages et du texte.
pub(super) fn replace_questions(
    db: &Connection,
    owner: &ProfileId,
    document: &DocumentId,
    origin: &str,
    questions: &[Question],
) -> Result<()> {
    db.execute(
        "INSERT INTO copy_questions(profile_id, document_id, origin, version, document_version,
             text_version, analysis_version, content)
         SELECT d.profile_id, d.id, ?3, 1, d.content_version,
             (SELECT t.version FROM document_texts t
              WHERE t.profile_id = d.profile_id AND t.document_id = d.id
                  AND t.origin = 'student' AND t.document_version = d.content_version),
             coalesce((SELECT q.version FROM copy_questions q
              WHERE q.profile_id = d.profile_id AND q.document_id = d.id
                  AND q.origin = 'analysis' AND ?3 = 'student'), 0), ?4
         FROM documents d WHERE d.profile_id = ?1 AND d.id = ?2
         ON CONFLICT DO UPDATE SET version = version + 1,
             document_version = excluded.document_version,
             text_version = excluded.text_version,
             analysis_version = excluded.analysis_version, content = excluded.content",
        params![owner.as_str(), document.as_str(), origin, encode(questions)],
    )?;
    Ok(())
}

pub(super) fn read_copy(
    db: &Connection,
    owner: &ProfileId,
    document: &DocumentId,
) -> Result<Option<MarkedCopy>> {
    let Some((key, exam)) = link(db, owner, document)? else {
        return Ok(None);
    };
    let found = read_document(db, owner, document)?.ok_or(StoreError::Unreadable("copie"))?;
    let text = read_text(db, owner, document, STUDENT)?.filter(|text| !text.outdated);
    let mut seen = Seen {
        key,
        version: 0,
        analysis: 0,
        pages: found.content_version,
        text: text.as_ref().map(|text| text.version),
    };
    let mut statement = db.prepare_cached(
        "SELECT version, document_version, text_version, analysis_version, content
         FROM copy_questions
         WHERE profile_id = ? AND document_id = ? AND origin = ?",
    )?;
    let mut lists = Vec::new();
    let mut read_by_student = 0;
    for (author, origin) in [(Author::Student, STUDENT), (Author::Analysis, ANALYSIS)] {
        let row: Option<(i64, i64, Option<i64>, i64, String)> = statement
            .query_row([owner.as_str(), document.as_str(), origin], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })
            .optional()?;
        let Some((version, pages, text, known, content)) = row else {
            continue;
        };
        match author {
            Author::Student => {
                seen.version = version;
                read_by_student = known;
            }
            Author::Analysis => seen.analysis = version,
        }
        lists.push(Breakdown {
            author,
            outdated: pages != seen.pages || text != seen.text,
            questions: decode(&content).ok_or(StoreError::Unreadable("questions d'une copie"))?,
        });
    }
    // La liste à jour, celle de l'élève d'abord ; à défaut, la première est montrée
    // comme dépassée.
    lists.sort_by_key(|list| list.outdated);
    let read = |page: &_| {
        (text.iter())
            .flat_map(|text| &text.passages)
            .any(|passage| passage.page == *page)
    };
    let silent_pages = (found.pages.iter())
        .map(|page| &page.id)
        .filter(|page| !read(*page))
        .cloned()
        .collect();
    let new_analysis = (lists.first()).is_some_and(|list| list.author == Author::Student)
        && lists.len() > 1
        && !lists[1].outdated
        && seen.analysis != read_by_student;
    let mut lists = lists.into_iter();
    Ok(Some(MarkedCopy {
        document: document.clone(),
        exam: require_exam(db, owner, exam.as_str())?,
        seen,
        breakdown: lists.next(),
        hidden: lists.next(),
        new_analysis,
        silent_pages,
    }))
}

/// Réponse déjà donnée pour ce cycle, avec cette copie ou une autre de la même
/// évaluation. Une avance l'emporte.
fn decided(
    db: &Connection,
    owner: &ProfileId,
    copy: &MarkedCopy,
    cycle: &CycleId,
) -> Result<Option<Decision>> {
    let row: Option<(Option<String>, Option<String>)> = db
        .query_row(
            "SELECT from_day, to_day FROM copy_decisions
             WHERE profile_id = ?1 AND cycle_id = ?2 AND (document_id = ?3 OR exam_id = ?4)
             ORDER BY to_day IS NULL LIMIT 1",
            [
                owner.as_str(),
                cycle.as_str(),
                copy.document.as_str(),
                copy.exam.id.as_str(),
            ],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    Ok(match row {
        None => None,
        Some((Some(from), Some(to))) => Some(Decision::Accepted {
            from: day(from)?,
            to: day(to)?,
        }),
        Some(_) => Some(Decision::Refused),
    })
}

/// Prochain J de cette cible, avancé au premier jour libre à partir de demain. `None`
/// s'il n'y a rien à avancer sans conflit.
fn adaptation(
    db: &Connection,
    owner: &ProfileId,
    target: &Target,
    today: NaiveDate,
) -> Result<Option<reschedule::Preview>> {
    let (column, _, id) = target_parts(target);
    let active: Option<String> = db
        .query_row(
            &format!(
                "SELECT id FROM cycles WHERE profile_id = ? AND {column} = ? AND state = 'active'"
            ),
            [owner.as_str(), id],
            |r| r.get(0),
        )
        .optional()?;
    let Some(active) = active else {
        return Ok(None);
    };
    let Some(cycle) = read::<Cycle>(db, owner, &active)? else {
        return Ok(None);
    };
    let (Some(due), Some(tomorrow)) = (cycle.due, today.succ_opt()) else {
        return Ok(None);
    };
    let mut day = tomorrow;
    // Demain, puis le premier jour libre que rend l'aperçu.
    for _ in 0..2 {
        if day >= due {
            return Ok(None);
        }
        match looked(db, owner, cycle.clone(), day, today)? {
            Write::Done(preview) if preview.conflicts.is_empty() => return Ok(Some(preview)),
            Write::Done(preview) => match preview.first_free {
                Some(free) => day = free,
                None => return Ok(None),
            },
            _ => return Ok(None),
        }
    }
    Ok(None)
}

fn suggestions(
    db: &Connection,
    owner: &ProfileId,
    copy: &MarkedCopy,
    today: NaiveDate,
) -> Result<Vec<Suggestion>> {
    let exam = &copy.exam.details;
    if copy.current().is_empty() || exam.state == ExamState::Cancelled {
        return Ok(Vec::new());
    }
    let places: Vec<Place> = (notions(db, owner, copy)?.into_iter())
        .map(|(_, place)| place)
        .collect();
    let mut entries = Vec::new();
    for chapter in &exam.chapters {
        entries.extend(history::entries(db, owner, &exam.subject, Some(chapter))?);
    }
    (gaps(exam, copy.current(), &places, &entries).into_iter())
        .map(|gap| {
            let decision = decided(db, owner, copy, &gap.cycle)?;
            let adaptation = match decision {
                None => adaptation(db, owner, &gap.target, today)?,
                Some(_) => None,
            };
            Ok(Suggestion {
                seen: copy.seen.clone(),
                gap,
                adaptation,
                decision,
            })
        })
        .collect()
}

/// Réponse gardée pour un cycle : document, évaluation, date quittée et date choisie.
pub(super) type Answered = (String, String, Option<String>, Option<String>);

pub(super) fn answers(db: &Connection, owner: &str, cycle: &str) -> Result<Vec<Answered>> {
    let mut statement = db.prepare(
        "SELECT document_id, exam_id, from_day, to_day FROM copy_decisions
         WHERE profile_id = ? AND cycle_id = ?",
    )?;
    let rows = statement.query_map([owner, cycle], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Rend au cycle qui reste les réponses de celui qu'il a absorbé. Une avance l'emporte.
pub(super) fn follow(
    db: &Connection,
    owner: &str,
    cycle: &str,
    answers: &[Answered],
) -> Result<()> {
    for (document, exam, from, to) in answers {
        db.execute(
            "INSERT INTO copy_decisions(profile_id, document_id, cycle_id, exam_id, from_day,
                 to_day)
             VALUES (?, ?, ?, ?, ?, ?)
             ON CONFLICT DO UPDATE SET exam_id = excluded.exam_id,
                 from_day = excluded.from_day, to_day = excluded.to_day
             WHERE to_day IS NULL",
            params![owner, document, cycle, exam, from, to],
        )?;
    }
    Ok(())
}

impl MarkedCopies for Store {
    type Error = StoreError;

    fn attach_copy(
        &self,
        owner: &ProfileId,
        document: &DocumentId,
        exam: &ExamId,
    ) -> Result<Write<MarkedCopy>> {
        self.committed(|db| {
            let Some(found) = read_exam(db, owner, exam.as_str())? else {
                return Ok(Write::Missing);
            };
            if !exists(db, "documents", owner, document.as_str())? {
                return Ok(Write::Missing);
            }
            if found.details.state == ExamState::Cancelled {
                return Ok(Write::Refused(Invalid::CancelledExam));
            }
            // La copie d'un sujet blanc ne devient jamais une vraie copie.
            if is_filled(db, owner, document)? {
                return Ok(Write::Refused(Invalid::FilledMockCopy));
            }
            if link(db, owner, document)?.is_none_or(|(_, current)| current != *exam) {
                // Les questions de l'ancienne évaluation partent avec le rattachement.
                db.execute(
                    "DELETE FROM copies WHERE profile_id = ? AND document_id = ?",
                    [owner.as_str(), document.as_str()],
                )?;
                db.execute(
                    "INSERT INTO copies(profile_id, document_id, exam_id) VALUES (?, ?, ?)",
                    [owner.as_str(), document.as_str(), exam.as_str()],
                )?;
            }
            Ok(read_copy(db, owner, document)?.map_or(Write::Missing, Write::Done))
        })
    }

    fn detach_copy(&self, owner: &ProfileId, document: &DocumentId) -> Result<bool> {
        let detached = self.0.execute(
            "DELETE FROM copies WHERE profile_id = ? AND document_id = ?",
            [owner.as_str(), document.as_str()],
        )?;
        Ok(detached > 0)
    }

    fn load_copy(&self, owner: &ProfileId, document: &DocumentId) -> Result<Option<MarkedCopy>> {
        let tx = self.reading()?;
        read_copy(&tx, owner, document)
    }

    fn list_copies(&self, owner: &ProfileId, exam: &ExamId) -> Result<Option<Vec<DocumentId>>> {
        let tx = self.reading()?;
        if !exists(&tx, "exams", owner, exam.as_str())? {
            return Ok(None);
        }
        let mut statement = tx.prepare(
            "SELECT document_id FROM copies WHERE profile_id = ? AND exam_id = ? ORDER BY rowid",
        )?;
        let found = statement.query_map([owner.as_str(), exam.as_str()], |r| {
            Ok(DocumentId::new(r.get::<_, String>(0)?))
        })?;
        Ok(Some(found.collect::<rusqlite::Result<_>>()?))
    }

    fn save_questions(
        &self,
        owner: &ProfileId,
        document: &DocumentId,
        seen: &Seen,
        questions: &[Question],
    ) -> Result<Write<MarkedCopy>> {
        self.committed(|db| {
            let Some(copy) = read_copy(db, owner, document)? else {
                return Ok(Write::Missing);
            };
            if copy.seen != *seen {
                return Ok(Write::Stale);
            }
            let known = notions(db, owner, &copy)?;
            // Un lien déjà montré se garde si les chapitres de l'évaluation ont changé :
            // aucun écart n'en est tiré.
            let shown =
                (copy.breakdown.iter().chain(&copy.hidden)).flat_map(|list| &list.questions);
            let linked: Vec<&NotionId> = shown.flat_map(|q| &q.notions).collect();
            let is_known = |id: &NotionId| {
                linked.contains(&id) || known.iter().any(|(notion, _)| notion.id == *id)
            };
            if !questions.iter().flat_map(|q| &q.notions).all(is_known) {
                return Ok(Write::Refused(Invalid::QuestionNotion));
            }
            let text = read_text(db, owner, document, STUDENT)?.filter(|text| !text.outdated);
            let passages = text.map(|text| text.passages).unwrap_or_default();
            let texts: Vec<_> = passages.into_iter().map(|passage| passage.text).collect();
            let questions = cautious(questions, &texts);
            replace_questions(db, owner, document, STUDENT, &questions)?;
            Ok(read_copy(db, owner, document)?.map_or(Write::Missing, Write::Done))
        })
    }

    fn list_suggestions(
        &self,
        owner: &ProfileId,
        document: &DocumentId,
        today: NaiveDate,
    ) -> Result<Option<Vec<Suggestion>>> {
        let tx = self.reading()?;
        let Some(copy) = read_copy(&tx, owner, document)? else {
            return Ok(None);
        };
        suggestions(&tx, owner, &copy, today).map(Some)
    }

    fn decide_suggestion(
        &self,
        owner: &ProfileId,
        document: &DocumentId,
        shown: &Suggestion,
        accepted: bool,
        today: NaiveDate,
    ) -> Result<Write<Decision>> {
        self.committed(|db| {
            let Some(copy) = read_copy(db, owner, document)? else {
                return Ok(Write::Missing);
            };
            // Une réponse déjà donnée se relit même si la copie a changé depuis.
            if let Some(decision) = decided(db, owner, &copy, &shown.gap.cycle)? {
                let same = matches!(decision, Decision::Accepted { .. }) == accepted;
                return Ok(if same {
                    Write::Done(decision)
                } else {
                    Write::Refused(Invalid::SuggestionDecided)
                });
            }
            if !suggestions(db, owner, &copy, today)?.contains(shown) {
                return Ok(Write::Stale);
            }
            let decision = if accepted {
                let Some(preview) = &shown.adaptation else {
                    return Ok(Write::Refused(Invalid::NothingToAdapt));
                };
                let (cycle, version, to) = (&preview.cycle_id, preview.version, preview.to);
                if !shift(db, owner, cycle, version, to, Origin::Manual)? {
                    return Err(StoreError::Unreadable("cycle à avancer"));
                }
                Decision::Accepted {
                    from: preview.from,
                    to,
                }
            } else {
                Decision::Refused
            };
            let days = match decision {
                Decision::Accepted { from, to } => Some((from.to_string(), to.to_string())),
                Decision::Refused => None,
            };
            let (from, to) = days.unzip();
            db.execute(
                "INSERT INTO copy_decisions(profile_id, document_id, cycle_id, exam_id, from_day,
                     to_day)
                 VALUES (?, ?, ?, ?, ?, ?)",
                params![
                    owner.as_str(),
                    document.as_str(),
                    shown.gap.cycle.as_str(),
                    copy.exam.id.as_str(),
                    from,
                    to
                ],
            )?;
            Ok(Write::Done(decision))
        })
    }
}
