//! Lecture du livre par identifiants stables. Une année est celle du cours,
//! même si ses révisions se poursuivent après la rentrée.
use super::{Problem, Session};
use chrono::NaiveDate;
use memora::{
    domain::{
        color::Color,
        course::{Chapter, Course, Notion},
        cycle::{Cycle, Target},
        exam_format::{Hints, SchoolYear},
        history::Entry,
        sheet::{MAX_IMAGE_BYTES, Picture},
        subject::SubjectId,
        support::{Face, Filter, Kind},
    },
    storage::StoreError,
    usecases::{courses, history, mock_exams::MockExams, supports},
};
use std::path::PathBuf;

pub fn year(date: NaiveDate) -> i32 {
    SchoolYear::of(date).start()
}

pub struct Reading {
    pub lessons: Vec<(Course, Vec<Notion>)>,
    pub hints: Hints,
    pub supports: Vec<Face>,
    pub cycles: Vec<Cycle>,
    pub entries: Vec<Entry>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cover {
    pub tint: Color,
    pub motif: usize,
    pub photo: Option<Picture>,
}

impl Session {
    // Les cycles qui visent directement un chapitre n'ont pas de cours daté.
    pub fn chapter_cycles(&self, ch: &Chapter) -> Result<Vec<Cycle>, Problem> {
        courses::cycles(&self.store, self.owner()?, &Target::Chapter(ch.id.clone()))
    }
    pub fn course_cycles(&self, c: &Course) -> Result<Vec<Cycle>, Problem> {
        let owner = self.owner()?;
        let mut list = courses::cycles(&self.store, owner, &Target::Course(c.id.clone()))?;
        for n in courses::notions(&self.store, owner, &c.id)? {
            list.extend(courses::cycles(&self.store, owner, &Target::Notion(n.id))?);
        }
        Ok(list)
    }
    pub fn reading(
        &self,
        chapter: &Chapter,
        lessons: &[Course],
        selected: i32,
        cycles: &[Cycle],
    ) -> Result<Reading, Problem> {
        let owner = self.owner()?;
        let subject = &chapter.subject_id;
        let mut targets = vec![Target::Chapter(chapter.id.clone())];
        let mut rows = Vec::new();
        for course in lessons
            .iter()
            .filter(|c| c.chapter_id == chapter.id && year(c.details.date) == selected)
        {
            let notions = courses::notions(&self.store, owner, &course.id)?;
            targets.push(Target::Course(course.id.clone()));
            targets.extend(notions.iter().map(|n| Target::Notion(n.id.clone())));
            rows.push((course.clone(), notions));
        }
        rows.sort_by_key(|(c, _)| c.details.date);

        let mut entries = history::read(&self.store, owner, subject, Some(&chapter.id))?.entries;
        entries.retain(|entry| cycles.iter().any(|c| c.id == entry.cycle));
        entries.sort_by_key(|e| e.attempt.date);
        let filter = Filter {
            subject: Some(subject.clone()),
            within: Some(targets[0].clone()),
            deck: None,
        };
        let mut faces = Vec::new();
        for kind in [Kind::Card, Kind::Sheet] {
            for support in supports::library(&self.store, owner, kind, &filter)? {
                if support.links.iter().any(|t| targets.contains(t)) {
                    faces.push(support.face)
                }
            }
        }
        let date = NaiveDate::from_ymd_opt(selected, 8, 1).ok_or(Problem::NotFound)?;
        let (_, hints) = self
            .store
            .load_format(owner, subject, SchoolYear::of(date))
            .map_err(Problem::Storage)?
            .ok_or(Problem::NotFound)?;
        Ok(Reading {
            lessons: rows,
            hints,
            supports: faces,
            cycles: cycles.to_vec(),
            entries,
        })
    }

    // Préférences locales comme dans la maquette. Les identifiants importés
    // ne deviennent jamais des composants de chemin bruts.
    fn cover_path(&self, id: &SubjectId, year: i32) -> Result<PathBuf, Problem> {
        fn key(value: &str) -> String {
            value.bytes().map(|b| format!("{b:02x}")).collect()
        }
        Ok(self
            .folder
            .join("couvertures")
            .join(key(self.owner()?.as_str()))
            .join(format!("{}-{year}.book", key(id.as_str()))))
    }
    pub fn cover(&self, id: &SubjectId, year: i32) -> Result<Option<Cover>, Problem> {
        let path = self.cover_path(id, year)?;
        if !path.try_exists().map_err(|_| cover_error())? {
            return Ok(None);
        }
        let data = crate::files::read(&path, MAX_IMAGE_BYTES + 4).map_err(|_| cover_error())?;
        let [r, g, b, m, rest @ ..] = data.as_slice() else {
            return Err(cover_error());
        };
        let photo = if rest.is_empty() {
            None
        } else {
            Some(Picture::new(rest).ok_or_else(cover_error)?)
        };
        Ok(Some(Cover {
            tint: Color::rgb(*r, *g, *b),
            motif: *m as usize,
            photo,
        }))
    }
    pub fn save_cover(&self, id: &SubjectId, year: i32, cover: &Cover) -> Result<(), Problem> {
        if !self.subjects()?.iter().any(|s| &s.id == id) {
            return Err(Problem::NotFound);
        }
        let path = self.cover_path(id, year)?;
        super::create_private(path.parent().unwrap()).map_err(|_| cover_error())?;
        let Color { red, green, blue } = cover.tint;
        let mut data = vec![
            red,
            green,
            blue,
            u8::try_from(cover.motif).map_err(|_| cover_error())?,
        ];
        if let Some(photo) = &cover.photo {
            data.extend_from_slice(photo.bytes())
        }
        crate::files::write(&path, &data).map_err(|_| cover_error())
    }
}
fn cover_error() -> Problem {
    Problem::Storage(StoreError::Unreadable("couverture"))
}
