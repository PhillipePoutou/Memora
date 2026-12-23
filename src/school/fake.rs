use super::{
    Average, Grade, Homework, Lesson, Mark, Read, Reading, SchoolSource, Subject, TeacherAbsence,
    Test, Unavailable,
};

/// Faux fournisseur : chaque réponse est réglable, toutes les données sont
/// fictives et rien ne sort du processus.
#[derive(Clone, Debug)]
pub struct FakeSource {
    pub subjects: Read<Subject>,
    pub lessons: Read<Lesson>,
    pub homework: Read<Homework>,
    pub tests: Read<Test>,
    pub grades: Read<Grade>,
    pub averages: Read<Average>,
    pub teacher_absences: Read<TeacherAbsence>,
}

impl FakeSource {
    /// Jeu fictif couvrant chaque champ, dont un cours maintenu, un cours annulé
    /// et un cours dont l'état est inconnu.
    pub fn demo() -> Self {
        let subject = || Some("fictif-maths".to_owned());
        let lesson = |id: &str, date: &str, cancelled| Lesson {
            external_id: id.into(),
            subject_id: subject(),
            date: date.into(),
            start: "08:00".into(),
            end: "09:00".into(),
            place: None,
            cancelled,
        };
        Self {
            subjects: available(vec![Subject {
                external_id: "fictif-maths".into(),
                label: "Mathématiques".into(),
            }]),
            lessons: available(vec![
                lesson("fictif-cours-1", "2030-01-07", Some(false)),
                lesson("fictif-cours-2", "2030-01-08", Some(true)),
                lesson("fictif-cours-3", "2030-01-09", None),
            ]),
            homework: available(vec![Homework {
                external_id: "fictif-devoir".into(),
                subject_id: subject(),
                due: "2030-01-09".into(),
                description: "Exercice fictif".into(),
            }]),
            tests: available(vec![Test {
                external_id: "fictif-controle".into(),
                subject_id: subject(),
                date: "2030-01-14".into(),
                label: "Contrôle fictif".into(),
            }]),
            grades: available(vec![Grade {
                external_id: "fictif-note".into(),
                subject_id: subject(),
                date: "2030-01-07".into(),
                mark: Mark::Points {
                    value: 14.0,
                    out_of: 20.0,
                },
                coefficient: None,
                bonus: false,
                optional: false,
            }]),
            averages: Ok(Reading::Unavailable(Unavailable::NotShared)),
            teacher_absences: available(vec![TeacherAbsence {
                external_id: "fictif-absence".into(),
                subject_id: subject(),
                date: "2030-01-08".into(),
            }]),
        }
    }
}

fn available<T>(items: Vec<T>) -> Read<T> {
    Ok(Reading::Available(items))
}

/// Les dates `AAAA-MM-JJ` se comparent comme des chaînes.
fn between<T: Clone>(read: &Read<T>, from: &str, to: &str, date: fn(&T) -> &str) -> Read<T> {
    let mut read = read.clone();
    if let Ok(Reading::Available(items)) = &mut read {
        items.retain(|item| (from..=to).contains(&date(item)));
    }
    read
}

impl SchoolSource for FakeSource {
    fn subjects(&self) -> Read<Subject> {
        self.subjects.clone()
    }
    fn lessons(&self, from: &str, to: &str) -> Read<Lesson> {
        between(&self.lessons, from, to, |l| &l.date)
    }
    fn homework(&self, from: &str, to: &str) -> Read<Homework> {
        between(&self.homework, from, to, |h| &h.due)
    }
    fn tests(&self, from: &str, to: &str) -> Read<Test> {
        between(&self.tests, from, to, |t| &t.date)
    }
    fn grades(&self, from: &str, to: &str) -> Read<Grade> {
        between(&self.grades, from, to, |g| &g.date)
    }
    fn averages(&self) -> Read<Average> {
        self.averages.clone()
    }
    fn teacher_absences(&self, from: &str, to: &str) -> Read<TeacherAbsence> {
        between(&self.teacher_absences, from, to, |a| &a.date)
    }
}
