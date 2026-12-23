//! Suggestions du jour : les matières que l'emploi du temps prévoit à une date.
//! Une suggestion vit en mémoire ; l'ignorer suffit à la fermer.
use super::{
    color::Color,
    new_course::NewCourse,
    subject::SubjectId,
    timetable::{Day, Hours, Status},
};

/// Matière qui a cours ce jour-là.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lesson {
    pub subject: SubjectId,
    pub subject_name: String,
    pub color: Color,
    /// Horaires de ses cours du jour, par heure de début.
    pub hours: Vec<Hours>,
}

/// Une matière du jour et le formulaire « Nouveau J » qu'elle préremplit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    pub lesson: Lesson,
    /// Matière et date préremplies, chapitre vide. Tout se corrige, et rien
    /// n'existe tant qu'il n'est pas soumis.
    pub draft: NewCourse,
}

impl Day {
    /// Une entrée par matière, dans l'ordre de son premier cours. Un cours annulé
    /// ou reporté à un autre jour n'a pas lieu ce jour-là.
    pub fn lessons(&self) -> Vec<Lesson> {
        let mut lessons: Vec<Lesson> = Vec::new();
        for entry in &self.entries {
            match entry.status {
                Status::Cancelled | Status::MovedAway { .. } => continue,
                Status::Planned | Status::Moved { .. } => {}
            }
            match lessons.iter_mut().find(|l| l.subject == entry.subject) {
                Some(lesson) => lesson.hours.push(entry.hours),
                None => lessons.push(Lesson {
                    subject: entry.subject.clone(),
                    subject_name: entry.subject_name.clone(),
                    color: entry.color,
                    hours: vec![entry.hours],
                }),
            }
        }
        lessons
    }
}
