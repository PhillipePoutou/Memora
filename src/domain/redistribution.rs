//! Redistribution sur surcharge (MJ-ALGO-003). Calcul pur : il propose, l'élève
//! décide. Rien n'est déplacé ni masqué ici.
//!
//! Chaque jour surchargé garde ses J protégés puis les plus prioritaires. Les autres
//! vont au plus tôt dans les jours libres qui suivent, en équilibrant ceux-ci. Ce
//! qui ne peut pas partir reste sur son jour, dans un conflit à trancher.
use super::{
    capacity::{Capacity, Limit},
    cycle::CycleId,
    planning::french,
    priority::{Item, Ranking, rank_by},
};
use chrono::{Datelike, NaiveDate, TimeDelta};
use std::{collections::BTreeMap, fmt};

/// Jours examinés à partir d'aujourd'hui, et jours suivants où chercher une place.
pub const WINDOW_DAYS: usize = 7;

/// Jours décrits par une proposition : ceux examinés et leurs destinations.
pub const HORIZON_DAYS: usize = 2 * WINDOW_DAYS;

/// Qui a décidé d'un déplacement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// Proposition acceptée.
    Redistribution,
    /// Date choisie par l'élève (#18) : la redistribution n'y touche plus.
    Manual,
}

/// Déplacement enregistré. La date en vigueur est celle du cycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Moved {
    /// Version du cycle avant le déplacement.
    pub cycle_version: i64,
    pub origin: Origin,
    pub from: NaiveDate,
    pub to: NaiveDate,
}

/// Un J prévu dans l'horizon, et ce qui limite son déplacement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// Mesuré au jour où il est à faire.
    pub item: Item,
    /// Version du cycle.
    pub version: i64,
    /// Le score de sa séance est déjà confirmé.
    pub started: bool,
    /// L'élève a choisi cette date.
    pub manual: bool,
    /// Prochain jour où son cours doit être su, s'il a été saisi.
    pub deadline: Option<NaiveDate>,
}

/// Ce dont dépend une proposition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Situation {
    pub today: NaiveDate,
    pub capacity: Capacity,
    pub capacity_version: i64,
    /// J à faire dans les `HORIZON_DAYS` jours à partir d'aujourd'hui, retards
    /// compris.
    pub candidates: Vec<Candidate>,
    /// Jours des préparations à faire (#19). Elles prennent une place et ne sont pas
    /// déplacées ici : leur contrôle en repropose les jours.
    pub preparations: Vec<NaiveDate>,
}

/// Proposition complète. Deux propositions égales reposent sur les mêmes données :
/// l'acceptation la recalcule et la compare.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposal {
    /// Jour du calcul.
    pub date: NaiveDate,
    pub capacity_version: i64,
    /// Version de chaque cycle pris en compte, par identifiant.
    pub cycles: Vec<(CycleId, i64)>,
    /// Les `HORIZON_DAYS` jours, même vides.
    pub days: Vec<DayPlan>,
    pub moves: Vec<Move>,
    /// Jours qui resteraient surchargés après `moves`.
    pub conflicts: Vec<Conflict>,
}

impl Proposal {
    /// Aucune surcharge dans les jours examinés.
    pub fn is_empty(&self) -> bool {
        self.moves.is_empty() && self.conflicts.is_empty()
    }
}

/// Charge d'un jour, en nombre de J et de préparations : chaque cycle d'une bulle
/// compte. Celle d'aujourd'hui ne compte que ce qui reste à faire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DayPlan {
    pub date: NaiveDate,
    /// `None` : aucun plafond.
    pub limit: Option<Limit>,
    pub before: usize,
    pub after: usize,
    /// Préparations comprises dans `before` et `after`.
    pub preparations: usize,
}

impl DayPlan {
    /// Places restantes une fois la proposition appliquée. `None` : sans limite.
    pub fn room(&self) -> Option<usize> {
        self.limit
            .map(|limit| (limit.revisions() as usize).saturating_sub(self.after))
    }
}

/// Pourquoi un J quitte son jour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    /// Plafond à zéro ou date indisponible.
    Unavailable,
    OverLimit {
        /// J et préparations.
        planned: usize,
        /// Préparations comprises dans `planned`.
        preparations: usize,
        limit: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Move {
    /// `item.due` est la date prévue, antérieure à `from` pour un J en retard.
    pub item: Item,
    pub version: i64,
    /// Jour surchargé.
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub cause: Cause,
}

/// Pourquoi un J reste sur un jour surchargé.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blocker {
    /// Le score de la séance est confirmé : la déplacer le perdrait.
    Started,
    /// Date choisie par l'élève.
    Manual,
    /// Contrôle imminent du chapitre, à cette date.
    Exam(NaiveDate),
    /// Rattrapage en cours.
    Retry,
    /// Aucune place dans les sept jours suivants, ou pas avant son échéance.
    NoRoom,
}

/// J à trancher par l'élève.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub item: Item,
    pub version: i64,
    pub blocker: Blocker,
    /// Premier jour encore libre avant son échéance, la proposition appliquée.
    /// Une piste seulement, calculée pour ce J seul : rien ne l'impose.
    pub first_free: Option<NaiveDate>,
}

/// Jour qui reste surchargé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conflict {
    pub date: NaiveDate,
    pub limit: Limit,
    /// Nombre de J et de préparations au-delà du plafond, la proposition appliquée.
    pub excess: usize,
    /// Préparations de ce jour, comprises dans la charge.
    pub preparations: usize,
    /// Tous les J qui restent ce jour, le plus prioritaire en tête. Vide si seules des
    /// préparations le surchargent.
    pub choices: Vec<Choice>,
}

impl Candidate {
    /// Prochain contrôle ou échéance du cours : la révision doit rester avant.
    fn due_before(&self, day: NaiveDate) -> Option<NaiveDate> {
        let exam = exam_day(day, self.item.measures.exam_in);
        exam.into_iter().chain(self.deadline).min()
    }

    /// Raison de ne jamais déplacer ce J sans que l'élève le demande lui-même.
    fn protection(&self, day: NaiveDate) -> Option<Blocker> {
        if self.started {
            Some(Blocker::Started)
        } else if self.manual {
            Some(Blocker::Manual)
        } else if let Some(exam) = exam_day(day, self.item.measures.imminent_exam()) {
            Some(Blocker::Exam(exam))
        } else {
            self.item.retry.then_some(Blocker::Retry)
        }
    }
}

/// Date d'un contrôle qui a lieu `days` jours après `day`.
fn exam_day(day: NaiveDate, days: Option<i64>) -> Option<NaiveDate> {
    day.checked_add_signed(TimeDelta::try_days(days?)?)
}

/// Nombre de J et de préparations par jour, au fil des places proposées.
pub(super) struct Loads<'a> {
    capacity: &'a Capacity,
    counts: BTreeMap<NaiveDate, usize>,
}

impl<'a> Loads<'a> {
    pub(super) fn new(capacity: &'a Capacity) -> Self {
        Self {
            capacity,
            counts: BTreeMap::new(),
        }
    }

    pub(super) fn add(&mut self, day: NaiveDate) {
        *self.counts.entry(day).or_default() += 1;
    }

    pub(super) fn on(&self, day: NaiveDate) -> usize {
        self.counts.get(&day).copied().unwrap_or(0)
    }

    pub(super) fn room(&self, day: NaiveDate) -> usize {
        self.capacity.on(day).map_or(usize::MAX, |limit| {
            (limit.revisions() as usize).saturating_sub(self.on(day))
        })
    }

    /// Jours où chercher une place pour un J qui quitte `from`.
    fn targets(from: NaiveDate) -> impl Iterator<Item = NaiveDate> {
        // Années à quatre chiffres : le format des dates enregistrées.
        from.iter_days()
            .skip(1)
            .take(WINDOW_DAYS)
            .take_while(|day| day.year() <= 9999)
    }

    /// Places suffisantes pour des J quittant `from`, chacun ayant son dernier jour
    /// possible dans `lasts`, croissants. Tous partent du même jour : il suffit que
    /// les places jusqu'à chaque dernier jour couvrent les J qui s'y arrêtent.
    fn fits(&self, from: NaiveDate, lasts: impl Iterator<Item = NaiveDate>) -> bool {
        lasts.enumerate().all(|(earlier, last)| {
            let days = Self::targets(from).take_while(|day| *day <= last);
            let room = days.fold(0_usize, |sum, day| sum.saturating_add(self.room(day)));
            room > earlier
        })
    }

    /// Réserve une place par J : au plus tôt pour l'ensemble, puis à chaque fois le
    /// jour le moins chargé, le plus tardif à égalité. `lasts` est croissant et
    /// tient (`fits`). Rend les dates croissantes, chacune au plus tard à celle de
    /// même rang dans `lasts`.
    fn reserve(&mut self, from: NaiveDate, lasts: &[NaiveDate]) -> Vec<NaiveDate> {
        let end = Self::targets(from)
            .find(|end| self.fits(from, lasts.iter().map(|last| *last.min(end))))
            .unwrap_or(from);
        let mut reserved = Vec::new();
        for last in lasts {
            let mut days: Vec<_> = Self::targets(from)
                .take_while(|day| day <= last.min(&end))
                .filter(|day| self.room(*day) > 0)
                .collect();
            days.reverse();
            if let Some(day) = days.into_iter().min_by_key(|day| self.on(*day)) {
                self.add(day);
                reserved.push(day);
            }
        }
        reserved.sort();
        reserved
    }
}

/// Propose une place aux J en trop des `WINDOW_DAYS` premiers jours.
pub fn propose(situation: Situation) -> Proposal {
    let Situation {
        today,
        capacity,
        capacity_version,
        candidates,
        preparations,
    } = situation;
    let mut cycles: Vec<_> = candidates
        .iter()
        .map(|c| (c.item.card.cycle_id.clone(), c.version))
        .collect();
    cycles.sort_by(|a, b| a.0.as_str().cmp(b.0.as_str()));
    let mut loads = Loads::new(&capacity);
    let mut waiting: BTreeMap<NaiveDate, Vec<Candidate>> = BTreeMap::new();
    for candidate in candidates {
        let day = candidate.item.due.max(today);
        loads.add(day);
        waiting.entry(day).or_default().push(candidate);
    }
    let mut prepared: BTreeMap<NaiveDate, usize> = BTreeMap::new();
    for day in preparations {
        loads.add(day);
        *prepared.entry(day).or_default() += 1;
    }
    let prepared = |day| prepared.get(&day).copied().unwrap_or(0);
    let before = loads.counts.clone();

    let mut moves = Vec::new();
    let mut stuck = Vec::new();
    for from in today.iter_days().take(WINDOW_DAYS) {
        let Some(limit) = capacity.on(from) else {
            continue;
        };
        let mut planned = waiting.remove(&from).unwrap_or_default();
        let total = planned.len() + prepared(from);
        let allowed = limit.revisions() as usize;
        let excess = total.saturating_sub(allowed);
        if excess == 0 {
            continue;
        }
        let cause = if allowed == 0 {
            Cause::Unavailable
        } else {
            Cause::OverLimit {
                planned: total,
                preparations: prepared(from),
                limit: allowed,
            }
        };
        rank_by(&mut planned, |c| &c.item, Ranking::ACTIVE);
        let (leaving, staying) = split(&loads, from, planned, excess);
        let lasts: Vec<_> = leaving.iter().map(|(last, _)| *last).collect();
        let days = loads.reserve(from, &lasts);
        let count = loads.counts.entry(from).or_default();
        *count = count.saturating_sub(days.len());
        if days.len() < excess {
            stuck.push((from, limit, excess - days.len(), staying));
        }
        moves.extend(leaving.into_iter().zip(days).map(|((_, c), to)| Move {
            item: c.item,
            version: c.version,
            from,
            to,
            cause,
        }));
    }

    // Les pistes tiennent compte de tous les déplacements proposés.
    let conflicts = stuck.into_iter().map(|(date, limit, excess, staying)| {
        let choices = staying.into_iter().map(|c| Choice {
            blocker: c.protection(date).unwrap_or(Blocker::NoRoom),
            first_free: last_day(&c, date).and_then(|last| {
                Loads::targets(date)
                    .take_while(|day| *day <= last)
                    .find(|day| loads.room(*day) > 0)
            }),
            item: c.item,
            version: c.version,
        });
        Conflict {
            date,
            limit,
            excess,
            preparations: prepared(date),
            choices: choices.collect(),
        }
    });
    let conflicts = conflicts.collect();
    let days = today.iter_days().take(HORIZON_DAYS).map(|date| DayPlan {
        date,
        limit: capacity.on(date),
        before: before.get(&date).copied().unwrap_or(0),
        after: loads.on(date),
        preparations: prepared(date),
    });
    Proposal {
        date: today,
        capacity_version,
        cycles,
        days: days.collect(),
        moves,
        conflicts,
    }
}

/// Dernier jour où déplacer un J qui quitte `from`, sans atteindre son échéance.
fn last_day(candidate: &Candidate, from: NaiveDate) -> Option<NaiveDate> {
    let end = Loads::targets(from).last()?;
    match candidate.due_before(from) {
        Some(limit) => Some(end.min(limit.pred_opt()?)),
        None => Some(end),
    }
}

/// Partage un jour surchargé, trié : au plus `excess` J non protégés qui ont une
/// place, choisis du moins au plus prioritaire, et ceux qui restent. Les premiers
/// sont rendus par dernier jour possible croissant, puis par priorité.
fn split(
    loads: &Loads<'_>,
    from: NaiveDate,
    planned: Vec<Candidate>,
    excess: usize,
) -> (Vec<(NaiveDate, Candidate)>, Vec<Candidate>) {
    let mut leaving: Vec<(NaiveDate, Candidate)> = Vec::new();
    let mut staying = Vec::new();
    for candidate in planned.into_iter().rev() {
        let last = last_day(&candidate, from)
            .filter(|_| leaving.len() < excess && candidate.protection(from).is_none());
        if let Some(last) = last {
            // Du moins au plus prioritaire : à dernier jour égal, il passe devant.
            let rank = leaving.partition_point(|(other, _)| *other < last);
            let others = leaving.iter().map(|(other, _)| *other);
            let lasts = others.clone().take(rank).chain([last]);
            if loads.fits(from, lasts.chain(others.skip(rank))) {
                leaving.insert(rank, (last, candidate));
                continue;
            }
        }
        staying.push(candidate);
    }
    staying.reverse();
    (leaving, staying)
}

/// Charge d'un jour en toutes lettres. `preparations` est compris dans `planned`.
pub(super) fn counted(planned: usize, preparations: usize) -> impl fmt::Display {
    fmt::from_fn(move |f| {
        write!(f, "{} J", planned.saturating_sub(preparations))?;
        if preparations > 0 {
            write!(f, " et {preparations} préparation(s)")?;
        }
        Ok(())
    })
}

impl fmt::Display for Cause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unavailable => write!(f, "jour indisponible"),
            Self::OverLimit {
                planned,
                preparations,
                limit,
            } => {
                let counted = counted(*planned, *preparations);
                write!(
                    f,
                    "{counted} prévus pour un plafond de {limit}, celui-ci est parmi les moins \
                     prioritaires qui peuvent être déplacés"
                )
            }
        }
    }
}

impl fmt::Display for Blocker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Started => write!(f, "séance déjà commencée"),
            Self::Manual => write!(f, "date que tu as choisie"),
            Self::Exam(date) => write!(f, "contrôle le {}", french(*date)),
            Self::Retry => write!(f, "rattrapage en cours"),
            Self::NoRoom => write!(
                f,
                "aucune place dans les {WINDOW_DAYS} jours suivants ou avant son échéance"
            ),
        }
    }
}

fn named(f: &mut fmt::Formatter<'_>, item: &Item) -> fmt::Result {
    let card = &item.card;
    let day = item.step.day();
    write!(f, "{}, {}, J{day}", card.subject_name, card.chapter_title)
}

impl fmt::Display for Move {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        named(f, &self.item)?;
        let (from, to) = (french(self.from), french(self.to));
        write!(f, " : du {from} au {to}, {}.", self.cause)
    }
}

impl fmt::Display for Choice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        named(f, &self.item)?;
        write!(f, " : {}.", self.blocker)?;
        match self.first_free {
            Some(day) => write!(f, " Premier jour libre : le {}.", french(day)),
            None => write!(f, " Aucun jour libre à proposer."),
        }
    }
}
