//! Rappels facultatifs (MJ-NOTIF-001). Calcul pur : la file que l'appareil devrait
//! avoir, et ce qui la sépare de celle qu'il a. Le client programme et annule.
//!
//! L'identifiant d'un rappel dit son type et son instant, rien d'autre : un rappel
//! inchangé n'est pas reprogrammé, et un report, un autre horaire ou un autre fuseau
//! annulent l'ancien. Rien de la file n'est donc enregistré par le cœur.
use super::{time_zone::TimeZone, timetable::ClockTime};
use chrono::NaiveDate;
use std::collections::HashSet;

/// Jours programmés d'avance, aujourd'hui compris : l'application peut rester fermée.
pub const HORIZON_DAYS: usize = 14;

/// Rappels programmés au plus, les plus proches : iOS n'en garde que 64.
pub const MOST: usize = 60;

/// Début des identifiants du cœur. Il n'annule aucune autre notification.
const PREFIX: &str = "memora.rappel.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// J à faire.
    DueReviews,
    /// Contrôle le lendemain, ou préparation à faire.
    Exams,
    /// Redistribution à accepter.
    Reorganisation,
}

impl Kind {
    pub const ALL: [Self; 3] = [Self::DueReviews, Self::Exams, Self::Reorganisation];

    /// Code enregistré et repris dans les identifiants : ne pas le renommer.
    pub fn code(self) -> &'static str {
        match self {
            Self::DueReviews => "reviews",
            Self::Exams => "exams",
            Self::Reorganisation => "reorganisation",
        }
    }

    /// Texte visible sur un écran verrouillé : ni matière, ni chapitre, ni note, ni
    /// nom. Il est fixe, aucune donnée ne peut y entrer.
    pub fn message(self) -> &'static str {
        match self {
            Self::DueReviews => "Tes J t’attendent.",
            Self::Exams => "Un contrôle se prépare.",
            Self::Reorganisation => "Une réorganisation attend ta réponse.",
        }
    }
}

/// Préférence d'un type de rappel. Désactivé tant que l'élève n'a rien activé.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Setting {
    pub enabled: bool,
    /// Heure dans le fuseau du profil.
    pub at: ClockTime,
}

impl Default for Setting {
    fn default() -> Self {
        Self {
            enabled: false,
            at: ClockTime::from_minutes(17 * 60).expect("heure valide"),
        }
    }
}

/// Les préférences d'un profil, une par type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Settings {
    pub due_reviews: Setting,
    pub exams: Setting,
    pub reorganisation: Setting,
}

impl Settings {
    pub fn get(&self, kind: Kind) -> Setting {
        match kind {
            Kind::DueReviews => self.due_reviews,
            Kind::Exams => self.exams,
            Kind::Reorganisation => self.reorganisation,
        }
    }

    pub fn set(&mut self, kind: Kind, setting: Setting) {
        match kind {
            Kind::DueReviews => self.due_reviews = setting,
            Kind::Exams => self.exams = setting,
            Kind::Reorganisation => self.reorganisation = setting,
        }
    }

    pub fn any_enabled(&self) -> bool {
        Kind::ALL.iter().any(|kind| self.get(*kind).enabled)
    }
}

/// Autorisation de notifier, telle que le système la donne au client. Un système
/// qui n'en demande aucune vaut `Granted`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permission {
    NeverAsked,
    Granted,
    Denied,
}

/// Ce qui, dans les données d'un profil, peut appeler un rappel.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Agenda {
    /// Plus ancienne date prévue d'un J à faire.
    pub first_due: Option<NaiveDate>,
    /// Jours des contrôles prévus, sans résultat.
    pub exams: Vec<NaiveDate>,
    /// Préparations à faire : jour accepté et jour du contrôle.
    pub preparations: Vec<(NaiveDate, NaiveDate)>,
}

impl Agenda {
    /// Un J est à faire le jour `day`, retards compris.
    pub fn has_due(&self, day: NaiveDate) -> bool {
        self.first_due.is_some_and(|first| first <= day)
    }

    /// Contrôle le lendemain de `day`, ou préparation encore à faire ce jour. Rien
    /// le jour du contrôle ni après.
    pub fn has_exam_work(&self, day: NaiveDate) -> bool {
        let eve = day
            .succ_opt()
            .is_some_and(|next| self.exams.contains(&next));
        eve || self
            .preparations
            .iter()
            .any(|(date, exam)| (*date..*exam).contains(&day))
    }
}

/// Un rappel à programmer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reminder {
    pub id: String,
    pub kind: Kind,
    /// Instant Unix, en secondes.
    pub at_utc: i64,
}

impl Reminder {
    pub fn new(kind: Kind, at_utc: i64) -> Self {
        Self {
            id: format!("{PREFIX}{}.{at_utc}", kind.code()),
            kind,
            at_utc,
        }
    }

    /// Relit un identifiant du cœur. `None` pour toute autre notification.
    pub fn parse(id: &str) -> Option<Self> {
        let (code, at) = id.strip_prefix(PREFIX)?.split_once('.')?;
        let kind = Kind::ALL.into_iter().find(|kind| kind.code() == code)?;
        Some(Self::new(kind, at.parse().ok()?))
    }
}

/// Jours de l'horizon et instant d'un rappel à cette heure, aujourd'hui compris même
/// si l'heure est passée.
pub fn slots(
    zone: TimeZone,
    at: ClockTime,
    today: NaiveDate,
) -> impl Iterator<Item = (NaiveDate, i64)> {
    today
        .iter_days()
        .take(HORIZON_DAYS)
        .filter_map(move |day| Some((day, zone.instant(day, at)?)))
}

/// Différence à appliquer sur l'appareil, dans cet ordre.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Changes {
    /// Identifiants à annuler.
    pub cancel: Vec<String>,
    /// Rappels à programmer.
    pub schedule: Vec<Reminder>,
    /// Un rappel est activé et le système n'a jamais été interrogé : demander
    /// l'autorisation, puis recalculer.
    pub ask_permission: bool,
}

/// `scheduled` : identifiants connus de l'appareil. Deux rappels de même type au même
/// instant n'en font qu'un. Un rappel voulu dont l'heure est passée n'est pas
/// programmé, mais pas annulé non plus : le système peut encore le délivrer.
pub fn reconcile(mut wanted: Vec<Reminder>, scheduled: &[String], now_utc: i64) -> Changes {
    wanted.sort_by_key(|r| (r.at_utc, r.kind));
    wanted.dedup_by(|a, b| a.id == b.id);
    let past = wanted.partition_point(|r| r.at_utc <= now_utc);
    wanted.truncate(past + MOST);
    let kept: HashSet<&str> = wanted.iter().map(|r| r.id.as_str()).collect();
    let mut seen = HashSet::new();
    let cancel = scheduled
        .iter()
        .filter(|id| id.starts_with(PREFIX) && !kept.contains(id.as_str()))
        .filter(|id| seen.insert(id.as_str()))
        .cloned()
        .collect();
    let known: HashSet<&str> = scheduled.iter().map(String::as_str).collect();
    wanted.retain(|r| r.at_utc > now_utc && !known.contains(r.id.as_str()));
    Changes {
        cancel,
        schedule: wanted,
        ask_permission: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_nearest_reminders_are_kept_and_no_foreign_one_is_cancelled() {
        let wanted: Vec<_> = (0..100)
            .rev()
            .map(|at| Reminder::new(Kind::Exams, at))
            .chain([Reminder::new(Kind::Exams, 0)])
            .collect();
        let late = Reminder::new(Kind::Exams, 99).id;
        let scheduled = [late.clone(), late.clone(), "autre.son".to_owned()];
        let changes = reconcile(wanted, &scheduled, -1);
        assert_eq!(changes.cancel, [late]);
        assert_eq!(changes.schedule.len(), MOST);
        assert_eq!(changes.schedule[0].at_utc, 0);
        assert_eq!(changes.schedule[1].at_utc, 1);
    }
}
