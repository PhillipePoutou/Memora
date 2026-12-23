//! Emploi du temps, suggestions du jour et saisie groupée. Comme le reste de la session,
//! seuls des appels aux cas d'usage.
use super::{ExamBoard, Problem, Session};
use chrono::NaiveDate;
use memora::{
    domain::{
        batch::Line,
        suggestion::Suggestion,
        timetable::{Change, Day, Slot, SlotDetails, SlotId, WeekCalendar, WeekLetter, monday_of},
    },
    usecases::{batch, suggestions, timetable},
};

/// Un jour ou une semaine de l'emploi du temps, et de quoi agir sur ce qu'on y lit.
pub struct TimetableBoard {
    pub days: Vec<Day>,
    pub slots: Vec<Slot>,
    /// La semaine affichée porte-t-elle son propre repère A ou B ?
    pub marked: bool,
    /// Matières et contrôles : le détail derrière chaque pictogramme.
    pub school: ExamBoard,
}

impl Session {
    pub fn timetable(
        &self,
        week: bool,
        date: Option<NaiveDate>,
    ) -> Result<TimetableBoard, Problem> {
        let owner = self.owner()?;
        let school = self.exam_board()?;
        let date = date.unwrap_or(school.today);
        let days = if week {
            timetable::week(&self.store, owner, date)?
        } else {
            vec![timetable::day(&self.store, owner, date)?]
        };
        let weeks: WeekCalendar = timetable::weeks(&self.store, owner)?;
        let monday = monday_of(date);
        Ok(TimetableBoard {
            days,
            slots: timetable::slots(&self.store, owner)?,
            marked: weeks.references().any(|r| r.monday == monday),
            school,
        })
    }

    /// Crée un créneau, ou corrige celui désigné avec la version lue.
    pub fn save_slot(
        &self,
        existing: Option<(&SlotId, i64)>,
        details: SlotDetails,
    ) -> Result<Slot, Problem> {
        let owner = self.owner()?;
        match existing {
            Some((id, version)) => timetable::update_slot(&self.store, owner, id, version, details),
            None => timetable::create_slot(&self.store, owner, details),
        }
    }

    pub fn delete_slot(&self, id: &SlotId, version: i64) -> Result<(), Problem> {
        timetable::delete_slot(&self.store, self.owner()?, id, version)
    }

    /// Annule ou déplace le cours d'une seule date.
    pub fn change_lesson(
        &self,
        id: &SlotId,
        version: i64,
        occurrence: NaiveDate,
        change: Change,
    ) -> Result<(), Problem> {
        let owner = self.owner()?;
        timetable::change(&self.store, owner, id, version, occurrence, change).map(drop)
    }

    pub fn restore_lesson(
        &self,
        id: &SlotId,
        version: i64,
        occurrence: NaiveDate,
    ) -> Result<(), Problem> {
        timetable::restore(&self.store, self.owner()?, id, version, occurrence).map(drop)
    }

    pub fn set_week(&self, date: NaiveDate, letter: Option<WeekLetter>) -> Result<(), Problem> {
        timetable::set_week(&self.store, self.owner()?, date, letter).map(drop)
    }

    /// Les matières qui ont cours aujourd'hui, avec leur brouillon.
    pub fn suggestions(&self) -> Result<Vec<Suggestion>, Problem> {
        suggestions::today(&self.store, self.owner()?, self.now())
    }

    /// Un problème par ligne, ou aucun. Rien n'est écrit.
    pub fn check_batch(
        &self,
        lines: &[Line],
    ) -> Result<Vec<Option<batch::Problem<BatchCause>>>, Problem> {
        Ok(batch::check(&self.store, self.owner()?, lines))
    }

    /// Crée les lignes confirmées qui ne le sont pas encore.
    pub fn submit_batch(
        &self,
        lines: &mut [Line],
    ) -> Result<Vec<Option<batch::Problem<BatchCause>>>, Problem> {
        Ok(batch::submit(&self.store, self.owner()?, lines))
    }
}

/// Erreur de stockage portée par les problèmes d'une ligne.
pub type BatchCause = memora::storage::StoreError;
