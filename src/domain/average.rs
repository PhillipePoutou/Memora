//! Moyennes calculées par Memora à partir des notes, et leur série datée.
//!
//! Une moyenne calculée n'est pas la moyenne publiée par la source scolaire
//! ([`crate::school::Average`]) : l'une ne remplace ni ne complète l'autre. Les
//! scores des J, déclarés avant révision, n'y entrent jamais.
use super::{
    exam::{Exam, ExamId, Outcome},
    subject::{Subject, SubjectId},
};
use chrono::{Months, NaiveDate};
use std::collections::BTreeMap;

/// Valeur sur 20, au centième : de 0 à 2 000.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnTwenty(u32);

impl OnTwenty {
    /// 1500 vaut 15 sur 20.
    pub fn hundredths(self) -> u32 {
        self.0
    }

    /// Arrondi au centième le plus proche, le demi vers le haut. La marge
    /// rattrape une division qui tombe juste sous ce demi.
    fn rounded(hundredths: f64) -> Self {
        Self((hundredths + 1e-7).round() as u32)
    }
}

/// Durée affichée. Elle glisse : ce n'est ni un mois civil, ni un trimestre ou
/// une année scolaire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Period {
    Month,
    Quarter,
    Year,
}

impl Period {
    /// La durée qui se termine le jour `to`, inclus. Elle commence le lendemain
    /// du même quantième un, trois ou douze mois plus tôt, ramené à la fin du
    /// mois s'il n'existe pas.
    pub fn ending(self, to: NaiveDate) -> Window {
        let months = match self {
            Self::Month => 1,
            Self::Quarter => 3,
            Self::Year => 12,
        };
        let from = to
            .checked_sub_months(Months::new(months))
            .and_then(|day| day.succ_opt())
            .unwrap_or(NaiveDate::MIN);
        Window { from, to }
    }
}

/// Jours affichés, bornes incluses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window {
    pub from: NaiveDate,
    pub to: NaiveDate,
}

impl Window {
    pub fn contains(self, day: NaiveDate) -> bool {
        (self.from..=self.to).contains(&day)
    }
}

/// Une note qui compte, ramenée sur 20.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mark {
    pub exam: ExamId,
    pub subject: SubjectId,
    pub value: OnTwenty,
}

/// Un jour qui a reçu au moins une note comptée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Point {
    pub date: NaiveDate,
    /// Moyenne générale des notes de la durée affichée, jusqu'à ce jour inclus.
    pub general: OnTwenty,
    /// Les notes de ce jour.
    pub marks: Vec<Mark>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubjectAverage {
    pub subject: SubjectId,
    pub average: OnTwenty,
}

/// Ce que Memora calcule sur une durée. Sans note comptée, il n'y a ni moyenne
/// ni point : rien n'est mis à zéro ni prolongé d'un jour sur l'autre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComputedAverages {
    pub window: Window,
    /// Égale à celle du dernier point.
    pub general: Option<OnTwenty>,
    /// Les matières notées sur la durée, dans l'ordre reçu.
    pub subjects: Vec<SubjectAverage>,
    /// Par date. Les jours absents sont des lacunes.
    pub points: Vec<Point>,
    /// Notes de la durée laissées de côté faute de coefficient, par date.
    pub without_coefficient: Vec<ExamId>,
    /// Premier et dernier jour noté, toutes durées confondues : les limites
    /// utiles d'un glissement.
    pub noted_days: Option<(NaiveDate, NaiveDate)>,
}

/// Somme pondérée des notes d'une matière, en centièmes sur 20.
#[derive(Default)]
struct Tally {
    sum: f64,
    weight: f64,
}

/// Calcule les moyennes des évaluations de `window`. `subjects` donne le
/// coefficient actuel de chaque matière.
pub fn computed(exams: &[Exam], subjects: &[Subject], window: Window) -> ComputedAverages {
    let mut noted_days: Option<(NaiveDate, NaiveDate)> = None;
    let mut days: BTreeMap<NaiveDate, Vec<(&Exam, f64)>> = BTreeMap::new();
    for exam in exams {
        // Seuls des points sur un barème sont une note : une mention ne vaut pas zéro.
        let (Some(Outcome::Score(points)), Some(scale)) =
            (exam.details.outcome, exam.details.scale)
        else {
            continue;
        };
        let date = exam.details.date;
        let (first, last) = noted_days.unwrap_or((date, date));
        noted_days = Some((first.min(date), last.max(date)));
        if window.contains(date) {
            let value = f64::from(points) * 2000.0 / f64::from(scale.hundredths());
            days.entry(date).or_default().push((exam, value));
        }
    }

    let mut tallies: Vec<Tally> = subjects.iter().map(|_| Tally::default()).collect();
    let mut points = Vec::new();
    let mut without_coefficient = Vec::new();
    for (date, notes) in days {
        let mut marks = Vec::new();
        for (exam, value) in notes {
            let Some(coefficient) = exam.details.coefficient else {
                without_coefficient.push(exam.id.clone());
                continue;
            };
            let Some(index) = subjects.iter().position(|s| s.id == exam.details.subject) else {
                continue;
            };
            let weight = f64::from(coefficient.hundredths());
            tallies[index].sum += value * weight;
            tallies[index].weight += weight;
            marks.push(Mark {
                exam: exam.id.clone(),
                subject: exam.details.subject.clone(),
                value: OnTwenty::rounded(value),
            });
        }
        if let Some(general) = general(subjects, &tallies).filter(|_| !marks.is_empty()) {
            points.push(Point {
                date,
                general,
                marks,
            });
        }
    }

    ComputedAverages {
        window,
        general: general(subjects, &tallies),
        subjects: subjects
            .iter()
            .zip(&tallies)
            .filter(|(_, tally)| tally.weight > 0.0)
            .map(|(subject, tally)| SubjectAverage {
                subject: subject.id.clone(),
                average: OnTwenty::rounded(tally.sum / tally.weight),
            })
            .collect(),
        points,
        without_coefficient,
        noted_days,
    }
}

/// Moyenne des matières notées, pondérée par leur coefficient. Les moyennes de
/// matière entrent sans arrondi.
fn general(subjects: &[Subject], tallies: &[Tally]) -> Option<OnTwenty> {
    let mut total = Tally::default();
    for (subject, tally) in subjects.iter().zip(tallies) {
        if tally.weight > 0.0 {
            let weight = f64::from(subject.details.coefficient.hundredths());
            total.sum += tally.sum / tally.weight * weight;
            total.weight += weight;
        }
    }
    (total.weight > 0.0).then(|| OnTwenty::rounded(total.sum / total.weight))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(day: &str) -> NaiveDate {
        day.parse().unwrap()
    }

    #[test]
    fn periods_have_exact_bounds() {
        for (period, to, from) in [
            (Period::Month, "2026-12-23", "2026-11-24"),
            (Period::Quarter, "2026-12-23", "2026-09-24"),
            (Period::Year, "2026-12-23", "2025-12-24"),
            (Period::Month, "2027-03-31", "2027-03-01"),
            (Period::Month, "2027-02-28", "2027-01-29"),
            (Period::Month, "2028-03-29", "2028-03-01"),
            (Period::Quarter, "2027-05-31", "2027-03-01"),
            (Period::Year, "2028-02-29", "2027-03-01"),
            (Period::Month, "2027-01-15", "2026-12-16"),
        ] {
            let window = period.ending(date(to));
            assert_eq!(window.from, date(from), "{period:?} {to}");
            assert!(window.contains(window.from) && window.contains(window.to));
            assert!(!window.contains(window.from.pred_opt().unwrap()));
            assert!(!window.contains(window.to.succ_opt().unwrap()));
        }
    }

    #[test]
    fn a_half_hundredth_rounds_up() {
        assert_eq!(OnTwenty::rounded(1234.5).hundredths(), 1235);
        assert_eq!(OnTwenty::rounded(1_234.499_999_999_9).hundredths(), 1235);
        assert_eq!(OnTwenty::rounded(1234.49).hundredths(), 1234);
    }
}
