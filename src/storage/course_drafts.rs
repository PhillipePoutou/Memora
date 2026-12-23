use super::{
    Result, Store, StoreError,
    courses::{chapters_of, courses_of},
    documents::{read_document, text_stamp},
    new_course::{create, submitted},
};
use crate::{
    domain::{
        course::{ChapterId, CourseDetails, NotionDetails},
        course_draft::{CourseDraft, Doubt, DraftForm, DraftNotion, Seen, same_courses},
        document::{Certainty, DocumentId, PageId, Untrusted},
        new_course::{ChapterChoice, CreatedCourse, NewCourse, RequestKey},
        profile::{Invalid, ProfileId},
        subject::SubjectId,
    },
    usecases::{
        course_drafts::{CourseDrafts, FirstDraft},
        courses::Write,
    },
};
use chrono::NaiveDate;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

fn encode(form: &DraftForm, doubts: &[Doubt]) -> String {
    let (chapter_id, chapter_title) = match &form.chapter {
        ChapterChoice::Existing(id) => (Some(id.as_str()), None),
        ChapterChoice::Titled(title) => (None, Some(title.as_str())),
    };
    let day = |day: NaiveDate| day.to_string();
    let notions: Vec<Value> = (form.notions.iter())
        .map(|n| json!([n.details.title, n.details.difficult, n.doubtful]))
        .collect();
    let doubts: Vec<Value> = (doubts.iter())
        .map(|d| json!([d.page.as_str(), d.certainty.code(), d.text.as_untrusted()]))
        .collect();
    json!({
        "subject": form.subject.as_ref().map(SubjectId::as_str),
        "subject_doubtful": form.subject_doubtful,
        "chapter_id": chapter_id,
        "chapter_title": chapter_title,
        "chapter_doubtful": form.chapter_doubtful,
        "title": form.course.title,
        "description": form.course.description,
        "date": day(form.course.date),
        "deadline": form.course.deadline.map(day),
        "summary_doubtful": form.summary_doubtful,
        "notions": notions,
        "doubts": doubts,
    })
    .to_string()
}

fn decode(raw: &str) -> Option<(DraftForm, Vec<Doubt>)> {
    let value: Value = serde_json::from_str(raw).ok()?;
    let text = |name: &str| match value.get(name)? {
        Value::Null => Some(None),
        Value::String(text) => Some(Some(text.clone())),
        _ => None,
    };
    let flag = |name: &str| value.get(name)?.as_bool();
    let day = |raw: String| raw.parse::<NaiveDate>().ok();
    let chapter = match (text("chapter_id")?, text("chapter_title")?) {
        (Some(id), None) => ChapterChoice::Existing(ChapterId::new(id)),
        (None, Some(title)) => ChapterChoice::Titled(title),
        _ => return None,
    };
    let course = CourseDetails {
        title: text("title")?,
        description: text("description")?,
        date: day(text("date")??)?,
        deadline: match text("deadline")? {
            Some(raw) => Some(day(raw)?),
            None => None,
        },
    };
    let notions = (value.get("notions")?.as_array()?.iter())
        .map(|notion| {
            Some(DraftNotion {
                details: NotionDetails {
                    title: notion.get(0)?.as_str()?.to_owned(),
                    difficult: notion.get(1)?.as_bool()?,
                },
                doubtful: notion.get(2)?.as_bool()?,
            })
        })
        .collect::<Option<_>>()?;
    let doubts = (value.get("doubts")?.as_array()?.iter())
        .map(|doubt| {
            let code = doubt.get(1)?.as_str()?;
            Some(Doubt {
                page: PageId::new(doubt.get(0)?.as_str()?),
                certainty: Certainty::ALL.into_iter().find(|c| c.code() == code)?,
                text: Untrusted::new(doubt.get(2)?.as_str()?),
            })
        })
        .collect::<Option<_>>()?;
    let form = DraftForm {
        subject: text("subject")?.map(SubjectId::new),
        subject_doubtful: flag("subject_doubtful")?,
        chapter,
        chapter_doubtful: flag("chapter_doubtful")?,
        course,
        summary_doubtful: flag("summary_doubtful")?,
        notions,
    };
    Some((form, doubts))
}

/// Brouillon dont le cours n'est pas créé.
const UNACCEPTED: &str = "NOT EXISTS(SELECT 1 FROM course_requests q
    WHERE q.profile_id = course_drafts.profile_id
        AND q.request_key = course_drafts.request_key)";

/// Une page retirée emporte le texte qui en vient. Un brouillon non accepté part ; un
/// brouillon accepté ne garde que sa clé, pour ne pas créer un second cours.
pub(super) fn forget_text(db: &Connection, owner: &ProfileId, document: &DocumentId) -> Result<()> {
    let key = [owner.as_str(), document.as_str()];
    db.execute(
        &format!(
            "DELETE FROM course_drafts WHERE profile_id = ? AND document_id = ? AND {UNACCEPTED}"
        ),
        key,
    )?;
    db.execute(
        "UPDATE course_drafts SET content = json_set(content, '$.title', NULL,
             '$.description', NULL, '$.notions', json('[]'), '$.doubts', json('[]'),
             '$.chapter_title',
             iif(json_extract(content, '$.chapter_title') IS NULL, NULL, ''))
         WHERE profile_id = ? AND document_id = ?",
        key,
    )?;
    Ok(())
}

fn read(db: &Connection, owner: &ProfileId, document: &DocumentId) -> Result<Option<CourseDraft>> {
    let row = db
        .query_row(
            "SELECT c.request_key, c.version, c.updated_utc,
                    c.document_version <> d.content_version, d.content_version, c.text_stamp,
                    EXISTS(SELECT 1 FROM course_requests q
                        WHERE q.profile_id = c.profile_id AND q.request_key = c.request_key),
                    c.content
             FROM course_drafts c
             JOIN documents d ON d.profile_id = c.profile_id AND d.id = c.document_id
             WHERE c.profile_id = ? AND c.document_id = ?",
            [owner.as_str(), document.as_str()],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get::<_, bool>(3)?,
                    r.get(4)?,
                    r.get::<_, Option<String>>(5)?,
                    r.get(6)?,
                    r.get::<_, String>(7)?,
                ))
            },
        )
        .optional()?;
    let Some((key, version, updated_utc, changed, pages, stamp, accepted, content)) = row else {
        return Ok(None);
    };
    let text = text_stamp(db, owner, document)?;
    let outdated = changed || stamp.is_some_and(|stamp| stamp != text);
    let key = RequestKey::new(key);
    let (form, doubts) = decode(&content).ok_or(StoreError::Unreadable("brouillon de cours"))?;
    Ok(Some(CourseDraft {
        document: document.clone(),
        version,
        seen: Seen {
            key: key.clone(),
            version,
            pages,
            text,
        },
        key,
        updated_utc,
        outdated,
        accepted,
        form,
        doubts,
    }))
}

impl CourseDrafts for Store {
    type Error = StoreError;

    fn purge_drafts(&self, owner: &ProfileId, before_utc: i64) -> Result<()> {
        self.0.execute(
            &format!(
                "DELETE FROM course_drafts
                 WHERE profile_id = ? AND updated_utc <= ? AND {UNACCEPTED}"
            ),
            params![owner.as_str(), before_utc],
        )?;
        Ok(())
    }

    fn insert_draft(
        &self,
        owner: &ProfileId,
        document: &DocumentId,
        first: &FirstDraft,
        now_utc: i64,
    ) -> Result<Write<CourseDraft>> {
        self.committed(|db| {
            let Some(found) = read_document(db, owner, document)? else {
                return Ok(Write::Missing);
            };
            if found.content_version != first.content_version
                || text_stamp(db, owner, document)? != first.text
            {
                return Ok(Write::Stale);
            }
            db.execute(
                "INSERT INTO course_drafts(profile_id, document_id, request_key, updated_utc,
                     document_version, text_stamp, content)
                 VALUES (?, ?, ?, ?, ?, ?, ?) ON CONFLICT DO NOTHING",
                params![
                    owner.as_str(),
                    document.as_str(),
                    first.key.as_str(),
                    now_utc,
                    first.content_version,
                    first.text,
                    encode(&first.form, &first.doubts)
                ],
            )?;
            Ok(read(db, owner, document)?.map_or(Write::Missing, Write::Done))
        })
    }

    fn load_draft(&self, owner: &ProfileId, document: &DocumentId) -> Result<Option<CourseDraft>> {
        let tx = self.reading()?;
        read(&tx, owner, document)
    }

    fn save_draft(
        &self,
        owner: &ProfileId,
        document: &DocumentId,
        seen: &Seen,
        form: &DraftForm,
        now_utc: i64,
    ) -> Result<Write<CourseDraft>> {
        self.committed(|db| {
            let Some(draft) = read(db, owner, document)? else {
                return Ok(Write::Missing);
            };
            if draft.accepted {
                return Ok(Write::Refused(Invalid::DraftAccepted));
            }
            if draft.seen != *seen {
                return Ok(Write::Stale);
            }
            db.execute(
                "UPDATE course_drafts SET version = version + 1, updated_utc = ?, content = ?,
                     text_stamp = ?,
                     document_version = (SELECT content_version FROM documents d
                         WHERE d.profile_id = course_drafts.profile_id
                             AND d.id = course_drafts.document_id)
                 WHERE profile_id = ? AND document_id = ?",
                params![
                    now_utc,
                    encode(form, &draft.doubts),
                    draft.seen.text,
                    owner.as_str(),
                    document.as_str()
                ],
            )?;
            Ok(read(db, owner, document)?.map_or(Write::Missing, Write::Done))
        })
    }

    fn accept_draft(
        &self,
        owner: &ProfileId,
        document: &DocumentId,
        seen: &Seen,
        despite_duplicates: bool,
        form: &NewCourse,
    ) -> Result<Write<CreatedCourse>> {
        self.committed(|db| {
            let Some(draft) = read(db, owner, document)? else {
                return Ok(Write::Missing);
            };
            if let Some(created) = submitted(db, owner, &draft.key)? {
                return Ok(Write::Done(created));
            }
            if draft.version != seen.version || draft.key != seen.key || draft.key != form.key {
                return Ok(Write::Stale);
            }
            if draft.outdated {
                return Ok(Write::Refused(Invalid::OutdatedDraft));
            }
            if let Some(subject) = form.subject.as_ref().filter(|_| !despite_duplicates) {
                let mut chapters = Vec::new();
                for chapter in chapters_of(db, owner, subject.as_str())? {
                    let inside = courses_of(db, owner, chapter.id.as_str())?;
                    chapters.push((chapter, inside));
                }
                if !same_courses(&form.chapter, &form.course, &chapters).is_empty() {
                    return Ok(Write::Refused(Invalid::PossibleDuplicate));
                }
            }
            create(db, owner, form)
        })
    }

    fn delete_draft(&self, owner: &ProfileId, document: &DocumentId) -> Result<bool> {
        let deleted = self.0.execute(
            &format!(
                "DELETE FROM course_drafts
                 WHERE profile_id = ? AND document_id = ? AND {UNACCEPTED}"
            ),
            [owner.as_str(), document.as_str()],
        )?;
        Ok(deleted > 0)
    }
}
