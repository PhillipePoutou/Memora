//! Rappels : préférences, puis différence entre la file voulue et celle de l'appareil.
//!
//! Le client appelle `plan` au lancement, après chaque changement de données, au
//! retour au premier plan et quand la date, le fuseau ou l'autorisation changent.
use super::{
    Error,
    profiles::{self, Profiles},
    redistribution::Redistributions,
};
use crate::domain::{
    profile::ProfileId,
    reminder::{
        Agenda, Changes, HORIZON_DAYS, Kind, Permission, Reminder, Setting, Settings, reconcile,
        slots,
    },
};
use chrono::NaiveDate;

pub trait Reminders {
    type Error;

    /// `None` si le profil n'existe pas.
    fn load_reminders(&self, owner: &ProfileId) -> Result<Option<Settings>, Self::Error>;
    /// Faux, sans rien écrire, si le profil n'existe pas.
    fn save_reminder(
        &self,
        owner: &ProfileId,
        kind: Kind,
        setting: Setting,
    ) -> Result<bool, Self::Error>;
    /// Lecture cohérente au jour `today`, contrôles jusqu'au lendemain de `last`.
    fn load_agenda(
        &self,
        owner: &ProfileId,
        today: NaiveDate,
        last: NaiveDate,
    ) -> Result<Agenda, Self::Error>;
}

/// Préférences d'un profil.
pub fn settings<S: Reminders>(store: &S, owner: &ProfileId) -> Result<Settings, Error<S::Error>> {
    let found = store.load_reminders(owner).map_err(Error::Storage)?;
    found.ok_or(Error::NotFound)
}

/// Active, désactive ou déplace un type de rappel. Les autres ne changent pas.
pub fn set<S: Reminders>(
    store: &S,
    owner: &ProfileId,
    kind: Kind,
    setting: Setting,
) -> Result<(), Error<S::Error>> {
    let saved = store.save_reminder(owner, kind, setting);
    if saved.map_err(Error::Storage)? {
        Ok(())
    } else {
        Err(Error::NotFound)
    }
}

/// Ce que l'appareil doit annuler et programmer à l'instant `now_utc` (secondes Unix,
/// données par le client), pour tous ses profils. `scheduled` : identifiants des
/// rappels en attente, et de ceux partis depuis la veille, sans quoi une heure ou un
/// fuseau changé après l'envoi rappelle une seconde fois le même jour. Le client garde
/// ces identifiants même quand `cancel` les nomme, et les redonne. Sans
/// autorisation, tout est à annuler et rien d'autre n'est touché. N'écrit rien.
pub fn plan<S, E>(
    store: &S,
    permission: Permission,
    scheduled: &[String],
    now_utc: i64,
) -> Result<Changes, Error<E>>
where
    S: Reminders<Error = E> + Redistributions<Error = E> + Profiles<Error = E>,
{
    let mut wanted = Vec::new();
    let mut any_enabled = false;
    for profile in store.list().map_err(Error::Storage)? {
        let settings = settings(store, &profile.id)?;
        if !settings.any_enabled() {
            continue;
        }
        any_enabled = true;
        if permission == Permission::Granted {
            wanted.extend(queue(store, &profile.id, settings, scheduled, now_utc)?);
        }
    }
    Ok(Changes {
        ask_permission: any_enabled && permission == Permission::NeverAsked,
        ..reconcile(wanted, scheduled, now_utc)
    })
}

/// File voulue d'un profil.
fn queue<S, E>(
    store: &S,
    owner: &ProfileId,
    settings: Settings,
    scheduled: &[String],
    now_utc: i64,
) -> Result<Vec<Reminder>, Error<E>>
where
    S: Reminders<Error = E> + Redistributions<Error = E> + Profiles<Error = E>,
{
    let profile = store.load(owner).map_err(Error::Storage)?;
    let zone = profile.ok_or(Error::NotFound)?.details.time_zone;
    let today = profiles::today(store, owner, now_utc)?;
    let last = today.iter_days().nth(HORIZON_DAYS - 1).unwrap_or(today);
    let agenda = store.load_agenda(owner, today, last);
    let agenda = agenda.map_err(Error::Storage)?;

    let sent: Vec<_> = scheduled
        .iter()
        .filter_map(|id| Reminder::parse(id))
        .filter(|r| r.at_utc <= now_utc)
        .filter_map(|r| Some((r.kind, zone.date_at(r.at_utc)?)))
        .collect();
    let mut queue = Vec::new();
    for kind in Kind::ALL {
        let setting = settings.get(kind);
        if !setting.enabled {
            continue;
        }
        let slots = slots(zone, setting.at, today);
        // Déjà parti ce jour : rien de nouveau, mais ce qui est en attente reste.
        let mut remind = |day, instant| {
            let reminder = Reminder::new(kind, instant);
            let kept = !sent.contains(&(kind, day)) || scheduled.contains(&reminder.id);
            if kept {
                queue.push(reminder);
            }
            kept
        };
        match kind {
            Kind::DueReviews => {
                slots
                    .filter(|(day, _)| agenda.has_due(*day))
                    .for_each(|(day, instant)| {
                        remind(day, instant);
                    })
            }
            Kind::Exams => slots
                .filter(|(day, _)| agenda.has_exam_work(*day))
                .for_each(|(day, instant)| {
                    remind(day, instant);
                }),
            // Un seul à venir : la proposition des jours suivants n'est pas connue.
            Kind::Reorganisation => {
                for (day, instant) in slots {
                    let proposal = store.propose(owner, day).map_err(Error::Storage)?;
                    let proposed = !proposal.moves.is_empty();
                    let kept = proposed && remind(day, instant);
                    // Écarté parce qu'un rappel est déjà parti ce jour : voir demain.
                    if instant > now_utc && (kept || !proposed) {
                        break;
                    }
                }
            }
        }
    }
    Ok(queue)
}
