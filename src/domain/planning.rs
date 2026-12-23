//! Ce que les clients affichent des J : planning d'une période, courbe d'un cycle
//! et simulation d'un score.
//!
//! Trois natures à ne pas confondre : l'historique (séances faites, avec leur
//! score), la prochaine révision prévue, et la projection des suivantes. Seul
//! l'historique porte un score réel.
use super::{
    color::Color,
    cycle::{Cycle, CycleId, CycleState, Target},
    engine::{
        Adjustment, Attempt, Context, NextReview, Reason, Score, Step, Transition, next_step,
    },
    preparation::Scheduled,
    profile::Invalid,
    subject::IconId,
};
use chrono::{Datelike, Days, NaiveDate};
use std::{collections::BTreeMap, fmt};

/// De quoi reconnaître un J sans rien révéler du cours avant l'auto-évaluation :
/// ni titre de cours ni notion, comme la fiche d'une séance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub cycle_id: CycleId,
    pub target: Target,
    pub subject_name: String,
    pub subject_icon: IconId,
    pub subject_color: Color,
    pub chapter_title: String,
    /// Date du cours suivi, ou de celui de la notion. Absente d'un cycle de
    /// chapitre.
    pub course_date: Option<NaiveDate>,
}

/// Étendue affichée autour d'un jour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Day,
    /// Du lundi au dimanche.
    Week,
    /// Mois civil.
    Month,
}

impl View {
    /// Premier et dernier jour affichés, bornés aux années à quatre chiffres.
    pub fn bounds(self, date: NaiveDate) -> Result<(NaiveDate, NaiveDate), Invalid> {
        if !(1..=9999).contains(&date.year()) {
            return Err(Invalid::Date);
        }
        let (first, last) = match self {
            Self::Day => (Some(date), Some(date)),
            Self::Week => {
                let back = u64::from(date.weekday().num_days_from_monday());
                let first = date.checked_sub_days(Days::new(back));
                (first, first.and_then(|d| d.checked_add_days(Days::new(6))))
            }
            Self::Month => {
                let last = u32::from(date.num_days_in_month());
                (date.with_day(1), date.with_day(last))
            }
        };
        let end = NaiveDate::from_ymd_opt(9999, 12, 31).ok_or(Invalid::Date)?;
        match (first, last) {
            (Some(first), Some(last)) => Ok((first, last.min(end))),
            _ => Err(Invalid::Date),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// Séance faite ce jour-là.
    Done { score: Score },
    /// Prochaine révision du cycle, prévue ce jour-là.
    Planned { recovering: bool },
    /// Prévue plus tôt et pas faite : montrée aujourd'hui.
    Late {
        due: NaiveDate,
        days: i64,
        recovering: bool,
    },
}

/// Un J d'une journée. `step` porte son numéro et son seuil.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub card: Card,
    pub step: Step,
    pub mark: Mark,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Day {
    pub date: NaiveDate,
    /// Vide un jour sans J.
    pub entries: Vec<Entry>,
    /// Préparations faites ou à faire ce jour. Elles prennent une place sans compter
    /// parmi les J, ni faits ni à faire.
    pub preparations: Vec<Scheduled>,
}

impl Day {
    /// J du même chapitre ce jour-là : eux seuls font avancer leur cycle, pas la
    /// préparation.
    pub fn advancing(&self, preparation: &Scheduled) -> impl Iterator<Item = &Entry> {
        let cycles = &preparation.cycles;
        self.entries
            .iter()
            .filter(|entry| cycles.contains(&entry.card.cycle_id))
    }
}

/// Ajoute à `days` les préparations de leur période. Celles qui n'ont pas été faites
/// avant leur contrôle n'y sont plus.
pub fn place(days: &mut [Day], today: NaiveDate, preparations: Vec<Scheduled>) {
    for scheduled in preparations {
        let date = scheduled.preparation.day(today);
        if let Some(day) = days.iter_mut().find(|day| Some(day.date) == date) {
            day.preparations.push(scheduled);
        }
    }
}

/// Jours de `first` à `last`, avec les séances faites puis les révisions prévues.
/// Un cycle n'a qu'une révision prévue : les suivantes ne sont que des
/// projections, absentes du planning.
pub fn days(
    first: NaiveDate,
    last: NaiveDate,
    today: NaiveDate,
    done: Vec<(Card, Attempt)>,
    open: Vec<(Card, Cycle)>,
) -> Vec<Day> {
    let mut days: Vec<Day> = first
        .iter_days()
        .take_while(|date| *date <= last)
        .map(|date| Day {
            date,
            entries: Vec::new(),
            preparations: Vec::new(),
        })
        .collect();
    let mut place = |date: NaiveDate, entry| {
        if let Some(day) = days.iter_mut().find(|day| day.date == date) {
            day.entries.push(entry);
        }
    };
    for (card, attempt) in done {
        let mark = Mark::Done {
            score: attempt.score,
        };
        let step = attempt.step;
        place(attempt.date, Entry { card, step, mark });
    }
    for (card, cycle) in open {
        let Some(due) = cycle.due else { continue };
        let recovering = cycle.lost.is_some();
        let late = (today - due).num_days();
        let mark = if late > 0 {
            Mark::Late {
                due,
                days: late,
                recovering,
            }
        } else {
            Mark::Planned { recovering }
        };
        let step = cycle.step;
        place(due.max(today), Entry { card, step, mark });
    }
    days
}

/// Révisions et préparations prévues après `today`, de la plus proche à la plus
/// lointaine, sans les jours vides. Celles du jour et les retards sont dans [`days`].
pub fn days_ahead(
    today: NaiveDate,
    open: Vec<(Card, Cycle)>,
    preparations: Vec<Scheduled>,
) -> Vec<Day> {
    let mut days: BTreeMap<NaiveDate, Vec<Entry>> = BTreeMap::new();
    for scheduled in &preparations {
        if let Some(date) = scheduled.preparation.day(today).filter(|day| *day > today) {
            days.entry(date).or_default();
        }
    }
    for (card, cycle) in open {
        let Some(due) = cycle.due.filter(|due| *due > today) else {
            continue;
        };
        days.entry(due).or_default().push(Entry {
            card,
            step: cycle.step,
            mark: Mark::Planned {
                recovering: cycle.lost.is_some(),
            },
        });
    }
    let mut days: Vec<_> = days
        .into_iter()
        .map(|(date, entries)| Day {
            date,
            entries,
            preparations: Vec::new(),
        })
        .collect();
    place(&mut days, today, preparations);
    days
}

/// Point réel de la courbe : le score d'une séance, son seuil et ce qui en a été
/// décidé.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Point {
    pub attempt: Attempt,
    pub reason: Reason,
    /// Tel qu'enregistré à la séance, jamais recalculé.
    pub adjustment: Option<Adjustment>,
}

/// Révision à venir supposée. Elle n'a pas de score.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Projected {
    pub date: NaiveDate,
    pub step: Step,
}

/// Courbe d'un cycle. Sa forme lue (`Display`) est son équivalent textuel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Curve {
    pub card: Card,
    /// Historique, du plus ancien au plus récent.
    pub points: Vec<Point>,
    /// Prochaine révision prévue, absente d'un J terminé.
    pub next: Option<NextReview>,
    /// Jours de retard de `next`, zéro si elle ne l'est pas.
    pub late_days: i64,
    /// Révisions qui suivraient si chaque seuil était atteint.
    pub projection: Vec<Projected>,
}

/// Résultat supposé, jamais enregistré.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Simulation {
    pub transition: Transition,
    pub projection: Vec<Projected>,
}

/// Le calcul de la validation.
fn decide(
    cycle: &Cycle,
    date: NaiveDate,
    score: Score,
    context: &Context,
) -> Result<Transition, Invalid> {
    next_step(cycle, date, score, &context.profile, &context.load)
}

/// Motifs des résultats d'un cycle, du plus ancien au plus récent : chacun est
/// recalculé par le moteur, qui a gardé les règles de sa version. L'ajustement de
/// l'intervalle est celui enregistré : le profil et la charge d'alors ont changé.
pub fn points(
    cycle: &Cycle,
    attempts: &[(Attempt, Option<Adjustment>)],
) -> Result<Vec<Point>, Invalid> {
    let mut lost = None;
    // Ni le motif ni le palier perdu ne dépendent du profil ou de la charge.
    let context = Context::default();
    attempts
        .iter()
        .map(|&(attempt, adjustment)| {
            let before = Cycle {
                state: CycleState::Active,
                step: attempt.step,
                lost,
                due: Some(attempt.date),
                ..cycle.clone()
            };
            let transition = decide(&before, attempt.date, attempt.score, &context)?;
            lost = transition.next.and_then(|next| next.lost);
            Ok(Point {
                attempt,
                reason: transition.reason,
                adjustment,
            })
        })
        .collect()
}

/// Suite de `next` si chaque séance est faite à sa date, ou `today` pour une
/// révision en retard, avec juste le score du seuil. Ces séances supposées
/// n'entrent pas dans le profil de l'élève.
pub fn projection(
    cycle: &Cycle,
    next: Option<NextReview>,
    today: NaiveDate,
    context: &Context,
) -> Vec<Projected> {
    let mut projected = Vec::new();
    let mut current = next;
    while let Some(review) = current {
        let date = review.due.max(today);
        let assumed = Cycle {
            state: CycleState::Active,
            step: review.step,
            lost: review.lost,
            due: Some(date),
            ..cycle.clone()
        };
        // Le moteur ne refuse ici que des dates hors du calendrier.
        current = decide(&assumed, date, review.step.threshold(), context)
            .ok()
            .and_then(|t| t.next)
            .filter(|n| n.due.year() <= 9999);
        projected.extend(current.map(|n| Projected {
            date: n.due,
            step: n.step,
        }));
    }
    projected
}

/// Ce que donnerait `score` à `date`, sans rien écrire. Sans date, le jour où la
/// révision peut être faite au plus tôt : aujourd'hui, ou son échéance. Une date
/// passée est refusée : la validation date toujours la séance du jour.
pub fn simulate(
    cycle: &Cycle,
    today: NaiveDate,
    date: Option<NaiveDate>,
    score: Score,
    context: &Context,
) -> Result<Simulation, Invalid> {
    let date = date.unwrap_or_else(|| cycle.due.map_or(today, |due| due.max(today)));
    if date < today {
        return Err(Invalid::PastDate);
    }
    let transition = decide(cycle, date, score, context)?;
    let projection = projection(cycle, transition.next, date, context);
    Ok(Simulation {
        transition,
        projection,
    })
}

pub(super) fn french(date: NaiveDate) -> impl fmt::Display {
    let (day, month, year) = (date.day(), date.month(), date.year());
    fmt::from_fn(move |f| write!(f, "{day:02}/{month:02}/{year:04}"))
}

fn explained(reason: Reason) -> &'static str {
    match reason {
        Reason::Learned => "apprentissage initial fait, J1 le lendemain",
        Reason::Forgotten => "zéro : rattrapage depuis J1 dès le lendemain",
        Reason::BelowThreshold => "sous le seuil : même palier le lendemain",
        Reason::Recovering => "rattrapage en cours : palier suivant le lendemain",
        Reason::Passed => "seuil atteint : palier suivant à son intervalle",
        Reason::Finished => "dernier palier validé : J terminé",
    }
}

/// Rien à dire d'un intervalle resté nominal.
fn adapted(f: &mut fmt::Formatter<'_>, step: Step, adjustment: &Adjustment) -> fmt::Result {
    let Adjustment {
        observed,
        percent,
        window,
        days,
    } = adjustment;
    if (*percent, *window) == (100, 0) {
        return Ok(());
    }
    write!(f, " (règles {}, {days} j", step.rules().number())?;
    if *percent != 100 {
        write!(
            f,
            ", coefficient {percent} % d’après {observed} essais antérieurs"
        )?;
    }
    if *window > 0 {
        write!(
            f,
            ", très bon score : jour le moins chargé sur {window} j de plus"
        )?;
    }
    write!(f, ")")
}

fn attempted(
    f: &mut fmt::Formatter<'_>,
    attempt: &Attempt,
    reason: Reason,
    adjustment: Option<&Adjustment>,
) -> fmt::Result {
    write!(
        f,
        "le {}, J{}, score {} %, seuil {} %, {}",
        french(attempt.date),
        attempt.step.day(),
        attempt.score.percent(),
        attempt.step.threshold().percent(),
        explained(reason)
    )?;
    if let Some(adjustment) = adjustment {
        adapted(f, attempt.step, adjustment)?;
    }
    writeln!(f, ".")
}

fn upcoming(f: &mut fmt::Formatter<'_>, label: &str, date: NaiveDate, step: Step) -> fmt::Result {
    writeln!(
        f,
        "{label} : le {}, J{}, seuil {} %, pas encore faite.",
        french(date),
        step.day(),
        step.threshold().percent()
    )
}

/// Chaque ligne commence par sa nature, pour rester identifiable lue seule.
impl fmt::Display for Curve {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Courbe : {}, {}",
            self.card.subject_name, self.card.chapter_title
        )?;
        if let Some(date) = self.card.course_date {
            write!(f, ", cours du {}", french(date))?;
        }
        writeln!(f, ".")?;
        if self.points.is_empty() {
            writeln!(f, "Historique : aucune séance enregistrée.")?;
        }
        for point in &self.points {
            write!(f, "Historique : ")?;
            attempted(f, &point.attempt, point.reason, point.adjustment.as_ref())?;
        }
        match self.next {
            Some(next) => {
                upcoming(f, "Prévue", next.due, next.step)?;
                if self.late_days > 0 {
                    writeln!(
                        f,
                        "Prévue : en retard de {} j, projection comptée d’aujourd’hui.",
                        self.late_days
                    )?;
                }
            }
            // Un entretien quitté pour une reprise n'a pas fini ses paliers.
            None if self
                .points
                .last()
                .is_some_and(|p| p.reason != Reason::Finished) =>
            {
                writeln!(f, "Prévue : aucune, cycle arrêté.")?;
            }
            None => writeln!(f, "Prévue : aucune, J terminé.")?,
        }
        for projected in &self.projection {
            upcoming(f, "Projection", projected.date, projected.step)?;
        }
        Ok(())
    }
}

impl fmt::Display for Simulation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Simulation, rien n’est enregistré : ")?;
        let transition = &self.transition;
        let adjustment = transition.adjustment.as_ref();
        attempted(f, &transition.attempt, transition.reason, adjustment)?;
        match transition.next {
            Some(next) => upcoming(f, "Simulation", next.due, next.step)?,
            None => writeln!(f, "Simulation : J terminé.")?,
        }
        for projected in &self.projection {
            upcoming(f, "Projection", projected.date, projected.step)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn periods_cover_the_day_the_monday_week_and_the_month() {
        let date = |d: &str| d.parse::<NaiveDate>().unwrap();
        for (view, anchor, first, last) in [
            (View::Day, "2027-01-01", "2027-01-01", "2027-01-01"),
            (View::Week, "2027-01-01", "2026-12-28", "2027-01-03"),
            (View::Week, "2026-12-28", "2026-12-28", "2027-01-03"),
            (View::Month, "2028-02-17", "2028-02-01", "2028-02-29"),
            (View::Week, "9999-12-31", "9999-12-27", "9999-12-31"),
        ] {
            assert_eq!(view.bounds(date(anchor)), Ok((date(first), date(last))));
        }
        let far = NaiveDate::from_ymd_opt(10_000, 1, 1).unwrap();
        assert_eq!(View::Day.bounds(far), Err(Invalid::Date));
    }
}
