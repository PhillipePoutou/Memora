use super::{
    Result, Store, StoreError,
    courses::{add_chapter, add_course, add_cycle, add_notion, chapters_of, read, require},
};
use crate::{
    domain::{
        course::{Chapter, ChapterDetails, ChapterId},
        cycle::Target,
        new_course::{ChapterChoice, CreatedCourse, NewCourse, RequestKey},
        profile::{Invalid, ProfileId},
        subject::{SubjectId, name_key},
    },
    usecases::{courses::Write, new_course::NewCourses},
};
use rusqlite::{Connection, OptionalExtension, params};

/// Rend la valeur écrite, ou interrompt l'ensemble : la transaction abandonnée
/// annule tout ce qui précède.
macro_rules! done {
    ($write:expr) => {
        match $write? {
            Write::Done(value) => value,
            Write::Missing => return Ok(Write::Missing),
            Write::Stale => return Ok(Write::Stale),
            Write::Refused(cause) => return Ok(Write::Refused(cause)),
        }
    };
}

impl NewCourses for Store {
    type Error = StoreError;

    fn new_request_key(&self) -> Result<RequestKey> {
        let key: String = self
            .0
            .query_row("SELECT lower(hex(randomblob(16)))", [], |r| r.get(0))?;
        Ok(RequestKey::new(key))
    }

    fn insert_new_course(
        &self,
        owner: &ProfileId,
        form: &NewCourse,
    ) -> Result<Write<CreatedCourse>> {
        // Le verrou pris avant de chercher la clé départage deux soumissions
        // simultanées.
        self.committed(|db| match submitted(db, owner, &form.key)? {
            Some(initial) => Ok(Write::Done(initial)),
            None => create(db, owner, form),
        })
    }
}

fn submitted(
    db: &Connection,
    owner: &ProfileId,
    key: &RequestKey,
) -> Result<Option<CreatedCourse>> {
    let ids: Option<(String, String)> = db
        .query_row(
            "SELECT course_id, cycle_id FROM course_requests
             WHERE profile_id = ? AND request_key = ?",
            [owner.as_str(), key.as_str()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    ids.map(|(course, cycle)| {
        Ok(CreatedCourse {
            course: require(db, owner, &course)?,
            cycle: require(db, owner, &cycle)?,
        })
    })
    .transpose()
}

/// Chapitre choisi dans la matière, retrouvé par son titre, ou créé.
fn chapter_of(
    db: &Connection,
    owner: &ProfileId,
    subject: &SubjectId,
    choice: &ChapterChoice,
) -> Result<Write<ChapterId>> {
    let found = match choice {
        ChapterChoice::Existing(id) => {
            let chapter = read::<Chapter>(db, owner, id.as_str())?;
            return Ok(match chapter.filter(|c| c.subject_id == *subject) {
                Some(chapter) => Write::Done(chapter.id),
                None => Write::Missing,
            });
        }
        ChapterChoice::Titled(title) => {
            let key = name_key(title);
            let same = chapters_of(db, owner, subject.as_str())?
                .into_iter()
                .find(|c| name_key(&c.details.title) == key);
            match same {
                Some(chapter) => chapter.id,
                None => {
                    done!(add_chapter(
                        db,
                        owner,
                        subject,
                        &ChapterDetails::new(title.as_str())
                    ))
                    .id
                }
            }
        }
    };
    Ok(Write::Done(found))
}

fn create(db: &Connection, owner: &ProfileId, form: &NewCourse) -> Result<Write<CreatedCourse>> {
    let Some(subject) = &form.subject else {
        return Ok(Write::Refused(Invalid::MissingSubject));
    };
    let chapter = done!(chapter_of(db, owner, subject, &form.chapter));
    let course = done!(add_course(db, owner, &chapter, &form.course));
    for notion in &form.notions {
        done!(add_notion(db, owner, &course.id, notion));
    }
    let target = Target::Course(course.id.clone());
    let cycle = done!(add_cycle(db, owner, &target, course.details.date));
    db.execute(
        "INSERT INTO course_requests(profile_id, request_key, course_id, cycle_id)
         VALUES (?, ?, ?, ?)",
        params![
            owner.as_str(),
            form.key.as_str(),
            course.id.as_str(),
            cycle.id.as_str()
        ],
    )?;
    Ok(Write::Done(CreatedCourse { course, cycle }))
}
