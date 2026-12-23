//! Préparations ciblées avant un contrôle (MJ-EXAM-002). Calcul pur : il propose,
//! l'élève décide.
//!
//! Une préparation occupe une place dans une journée, sans palier ni score : elle ne
//! fait avancer aucun cycle et n'entre dans aucune mesure de mémoire. Chaque chapitre
//! du contrôle en reçoit de une à trois selon sa difficulté et sa maîtrise, sur les
//! places que les J laissent libres.
use super::{
    capacity::Capacity,
    color::Color,
    course::ChapterId,
    cycle::{Cycle, CycleId},
    engine::Step,
    exam::ExamId,
    history::{Entry, Ratio},
    planning::{Card, french},
    redistribution::Loads,
    subject::IconId,
};
use chrono::{NaiveDate, TimeDelta};
use std::{cmp::Reverse, collections::HashMap, fmt};

/// Les préparations se placent dans les jours qui précèdent le contrôle, au plus tôt
/// à cette distance.
pub const PREPARATION_DAYS: i64 = 7;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PreparationId(String);

impl PreparationId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Préparation d'un chapitre pour un contrôle, acceptée par l'élève.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preparation {
    pub id: PreparationId,
    pub exam: ExamId,
    /// Jour du contrôle.
    pub exam_date: NaiveDate,
    pub chapter: ChapterId,
    /// Jour accepté.
    pub date: NaiveDate,
    /// Jour où elle a été faite.
    pub done: Option<NaiveDate>,
}

impl Preparation {
    /// Jour où elle est faite, ou à faire : aujourd'hui si elle est en retard. `None`
    /// si elle n'a pas été faite et que le contrôle est arrivé.
    pub fn day(&self, today: NaiveDate) -> Option<NaiveDate> {
        self.done
            .or_else(|| Some(self.date.max(today)).filter(|day| *day < self.exam_date))
    }
}

/// Une préparation dans le planning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scheduled {
    pub preparation: Preparation,
    pub subject_name: String,
    pub subject_icon: IconId,
    pub subject_color: Color,
    pub chapter_title: String,
    /// Cycles du chapitre, de ses cours et de leurs notions : eux seuls avancent.
    pub cycles: Vec<CycleId>,
}

impl fmt::Display for Scheduled {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Préparation du contrôle du {} : {}, {}. Elle ne fait avancer aucun J.",
            french(self.preparation.exam_date),
            self.subject_name,
            self.chapter_title
        )
    }
}

/// Ce qui décide du nombre de préparations d'un chapitre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Need {
    /// Notions signalées difficiles sur les notions du chapitre.
    pub difficult: Ratio,
    /// Cibles du chapitre dont la dernière restitution est sous son seuil, sur
    /// celles qui en ont une. J0 n'en est pas une. La dernière restitution d'une
    /// cible l'emporte, quel que soit son cycle : après un entretien arrêté, la
    /// cible reste fragile jusqu'à la restitution suivante, pas au-delà (#45).
    pub fragile: Ratio,
}

impl Need {
    /// `entries` : séances du chapitre, de la plus ancienne à la plus récente.
    pub fn new(difficult: Ratio, entries: &[Entry]) -> Self {
        let recalls = entries.iter().filter(|e| !e.is_learning());
        let last: HashMap<_, _> = recalls.map(|e| (&e.target, e.passed())).collect();
        let failed = last.values().filter(|passed| !**passed).count();
        let count = |n| u32::try_from(n).unwrap_or(u32::MAX);
        Self {
            difficult,
            fragile: Ratio {
                count: count(failed),
                total: count(last.len()),
            },
        }
    }

    /// Une, plus une si une notion est difficile, plus une si un J est fragile. Sans
    /// mesure, rien n'est supposé.
    pub fn wanted(&self) -> usize {
        1 + usize::from(self.difficult.count > 0) + usize::from(self.fragile.count > 0)
    }
}

/// Un chapitre du contrôle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Topic {
    pub chapter: ChapterId,
    pub title: String,
    pub need: Need,
    /// Cycles du chapitre, de ses cours et de leurs notions.
    pub cycles: Vec<CycleId>,
    /// Préparations de ce chapitre pour ce contrôle, faites ou non, par date.
    pub preparations: Vec<Preparation>,
}

/// Ce dont dépend une proposition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Situation {
    pub today: NaiveDate,
    pub exam: ExamId,
    pub exam_version: i64,
    pub exam_date: NaiveDate,
    /// Ni annulé, ni déjà noté.
    pub awaited: bool,
    pub topics: Vec<Topic>,
    pub capacity: Capacity,
    /// Cycles actifs du profil.
    pub open: Vec<(Card, Cycle)>,
    /// Jours et chapitres des préparations à faire pour les autres contrôles.
    pub others: Vec<(NaiveDate, ChapterId)>,
    /// Celles déjà faites, au jour où elles l'ont été. Elles ne prennent plus de place.
    pub done_elsewhere: Vec<(NaiveDate, ChapterId)>,
    /// Jours où la redistribution (#17) proposerait de déplacer un J en trop : leurs
    /// places restent aux J.
    pub reserved: Vec<NaiveDate>,
}

/// Proposition complète pour un contrôle. L'acceptation la recalcule et la compare.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposal {
    pub exam: ExamId,
    pub exam_version: i64,
    pub exam_date: NaiveDate,
    /// Jour du calcul.
    pub date: NaiveDate,
    /// Celui qui demande le plus de préparations en tête. Vide si le contrôle est
    /// annulé, noté ou arrivé.
    pub chapters: Vec<ChapterPlan>,
}

impl Proposal {
    /// Accepter n'écrirait rien. Des places peuvent manquer malgré tout.
    pub fn is_empty(&self) -> bool {
        let chapters = &self.chapters;
        chapters
            .iter()
            .all(|c| c.removed.is_empty() && c.slots.iter().all(|slot| slot.kept.is_some()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChapterPlan {
    pub chapter: ChapterId,
    pub title: String,
    pub need: Need,
    /// Déjà faites pour ce contrôle, dans les jours qui le précèdent.
    pub done: usize,
    /// Préparations à faire, par date.
    pub slots: Vec<Slot>,
    /// Préparations acceptées, à remplacer ou à retirer.
    pub removed: Vec<Preparation>,
    /// Préparations sans place avant le contrôle.
    pub missing: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slot {
    pub date: NaiveDate,
    /// Préparation déjà acceptée, laissée en place.
    pub kept: Option<PreparationId>,
    /// J du même chapitre prévus ce jour : eux seuls font avancer leur cycle.
    pub advancing: Vec<(Card, Step)>,
}

/// Un chapitre en cours de placement.
struct Draft {
    topic: Topic,
    plan: ChapterPlan,
    /// Jours où ce chapitre a déjà une préparation, faite ou non, tous contrôles
    /// confondus.
    taken: Vec<NaiveDate>,
    /// Jours où un J de ce chapitre est prévu.
    busy: Vec<NaiveDate>,
}

impl Draft {
    fn put(&mut self, date: NaiveDate) {
        self.taken.push(date);
        self.plan.slots.push(Slot {
            date,
            kept: None,
            advancing: Vec::new(),
        });
    }

    /// Libère un jour choisi par ce calcul, jamais une préparation déjà acceptée.
    fn leave(&mut self, date: NaiveDate) {
        self.taken.retain(|day| *day != date);
        self.plan.slots.retain(|slot| slot.date != date);
    }

    fn may_leave(&self, date: NaiveDate) -> bool {
        let mut slots = self.plan.slots.iter();
        slots.any(|slot| slot.date == date && slot.kept.is_none())
    }
}

/// Place une préparation du chapitre `index` : un jour libre, sans J du chapitre, puis
/// le moins chargé, puis le plus proche du contrôle. Quand tous ses jours sont pleins,
/// un autre chapitre lui laisse le sien s'il peut aller ailleurs, de proche en proche.
/// Faux, sans rien changer, si aucun échange n'est possible.
fn place(
    drafts: &mut [Draft],
    index: usize,
    days: &[NaiveDate],
    loads: &mut Loads<'_>,
    seen: &mut Vec<NaiveDate>,
) -> bool {
    let draft = &drafts[index];
    let mut possible: Vec<_> = days
        .iter()
        .copied()
        .filter(|day| !draft.taken.contains(day))
        .collect();
    possible.sort_by_key(|day| {
        let (full, overlaps) = (loads.room(*day) == 0, draft.busy.contains(day));
        (full, overlaps, loads.on(*day), Reverse(*day))
    });
    for day in possible {
        if seen.contains(&day) {
            continue;
        }
        seen.push(day);
        if loads.room(day) > 0 {
            loads.add(day);
            drafts[index].put(day);
            return true;
        }
        for other in 0..drafts.len() {
            if drafts[other].may_leave(day) && place(drafts, other, days, loads, seen) {
                drafts[other].leave(day);
                drafts[index].put(day);
                return true;
            }
        }
    }
    false
}

/// Choisit les jours de préparation. Une préparation acceptée reste où elle est tant
/// que son jour convient. Les autres vont, chapitre le moins pourvu d'abord, sur un
/// jour sans J du chapitre, puis le moins chargé, puis le plus proche du contrôle. Si
/// les places manquent, les chapitres échangent leurs jours pour n'en perdre aucune.
/// Aucun J n'est déplacé, aucun plafond n'est dépassé, et les places dont un jour
/// surchargé a besoin pour ses J sont laissées libres.
pub fn propose(situation: Situation) -> Proposal {
    let Situation {
        today,
        exam,
        exam_version,
        exam_date,
        awaited,
        topics,
        capacity,
        open,
        others,
        done_elsewhere,
        reserved,
    } = situation;
    let first = TimeDelta::try_days(PREPARATION_DAYS)
        .and_then(|days| exam_date.checked_sub_signed(days))
        .unwrap_or(exam_date);
    let days: Vec<_> = first
        .max(today)
        .iter_days()
        .take_while(|day| *day < exam_date)
        .collect();
    let reviews: Vec<_> = open
        .into_iter()
        .filter_map(|(card, cycle)| Some((cycle.due?.max(today), card, cycle.step)))
        .collect();
    let mut loads = Loads::new(&capacity);
    let due = reviews.iter().map(|review| review.0);
    for day in due
        .chain(others.iter().map(|other| other.0))
        .chain(reserved)
    {
        loads.add(day);
    }

    let topics = if awaited && !days.is_empty() {
        topics
    } else {
        Vec::new()
    };
    let advancing = |topic: &Topic, day: NaiveDate| {
        reviews
            .iter()
            .filter(|(due, card, _)| *due == day && topic.cycles.contains(&card.cycle_id))
            .map(|(_, card, step)| (card.clone(), *step))
            .collect::<Vec<_>>()
    };
    let mut drafts: Vec<_> = topics
        .into_iter()
        .map(|topic| {
            let same = others
                .iter()
                .chain(&done_elsewhere)
                .filter(|(_, chapter)| *chapter == topic.chapter);
            let elsewhere = same.map(|(day, _)| *day).collect();
            let busy = days.iter().copied();
            let busy = busy.filter(|day| !advancing(&topic, *day).is_empty());
            let busy = busy.collect();
            let (plan, taken) = keep(&topic, first, today, &days, elsewhere, &mut loads);
            Draft {
                topic,
                plan,
                taken,
                busy,
            }
        })
        .collect();
    drafts.sort_by_key(|d| Reverse(d.topic.need.wanted()));

    // Un chapitre sans jour possible, même par échange, n'en retrouvera pas : les
    // places ne font que diminuer.
    let mut full = vec![false; drafts.len()];
    while let Some(index) = (0..drafts.len())
        .filter(|index| !full[*index] && drafts[*index].plan.missing > 0)
        .min_by_key(|index| drafts[*index].plan.done + drafts[*index].plan.slots.len())
    {
        if place(&mut drafts, index, &days, &mut loads, &mut Vec::new()) {
            drafts[index].plan.missing -= 1;
        } else {
            full[index] = true;
        }
    }

    let chapters = drafts.into_iter().map(|draft| {
        let Draft {
            topic, mut plan, ..
        } = draft;
        plan.slots.sort_by_key(|slot| slot.date);
        for slot in &mut plan.slots {
            slot.advancing = advancing(&topic, slot.date);
        }
        plan
    });
    Proposal {
        exam,
        exam_version,
        exam_date,
        date: today,
        chapters: chapters.collect(),
    }
}

/// Garde les préparations acceptées dont le jour convient encore : avant le contrôle,
/// dans `days`, une par jour, sans dépasser ni le besoin ni le plafond. Rend aussi les
/// jours que le chapitre occupe.
fn keep(
    topic: &Topic,
    first: NaiveDate,
    today: NaiveDate,
    days: &[NaiveDate],
    elsewhere: Vec<NaiveDate>,
    loads: &mut Loads<'_>,
) -> (ChapterPlan, Vec<NaiveDate>) {
    // Une préparation faite longtemps avant ne compte plus si le contrôle recule.
    let done = topic.preparations.iter().filter_map(|p| p.done);
    let mut taken: Vec<_> = done.filter(|day| *day >= first).collect();
    let done = taken.len();
    taken.extend(elsewhere);
    let mut plan = ChapterPlan {
        chapter: topic.chapter.clone(),
        title: topic.title.clone(),
        need: topic.need,
        done,
        slots: Vec::new(),
        removed: Vec::new(),
        missing: topic.need.wanted().saturating_sub(done),
    };
    for preparation in topic.preparations.iter().filter(|p| p.done.is_none()) {
        let day = preparation.day(today).filter(|day| {
            plan.missing > 0 && days.contains(day) && !taken.contains(day) && loads.room(*day) > 0
        });
        let Some(date) = day else {
            plan.removed.push(preparation.clone());
            continue;
        };
        loads.add(date);
        taken.push(date);
        plan.missing -= 1;
        plan.slots.push(Slot {
            date,
            kept: Some(preparation.id.clone()),
            advancing: Vec::new(),
        });
    }
    (plan, taken)
}

impl fmt::Display for ChapterPlan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Need { difficult, fragile } = self.need;
        write!(f, "{} : {} préparation(s)", self.title, self.need.wanted())?;
        if difficult.count > 0 {
            write!(f, ", {} notion(s) difficile(s)", difficult.count)?;
        }
        if fragile.count > 0 {
            write!(f, ", {} J sous son seuil", fragile.count)?;
        }
        writeln!(f, ".")?;
        if self.done > 0 {
            writeln!(f, "Déjà faite(s) : {}.", self.done)?;
        }
        for slot in &self.slots {
            slot.fmt(f)?;
        }
        for removed in &self.removed {
            writeln!(f, "Retirée : le {}.", french(removed.date))?;
        }
        if self.missing > 0 {
            let missing = self.missing;
            writeln!(f, "Sans place avant le contrôle : {missing}.")?;
        }
        Ok(())
    }
}

impl fmt::Display for Slot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Préparation le {}", french(self.date))?;
        for (_, step) in &self.advancing {
            write!(
                f,
                ". Le J{} prévu ce jour fait seul avancer son cycle",
                step.day()
            )?;
        }
        writeln!(f, ".")
    }
}
