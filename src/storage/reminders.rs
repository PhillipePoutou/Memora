use super::{Result, Store, StoreError, courses::day, preparations};
use crate::{
    domain::{
        profile::ProfileId,
        reminder::{Agenda, Kind, Setting, Settings},
        timetable::ClockTime,
    },
    usecases::reminders::Reminders,
};
use chrono::NaiveDate;
use rusqlite::params;

impl Reminders for Store {
    type Error = StoreError;

    fn load_reminders(&self, owner: &ProfileId) -> Result<Option<Settings>> {
        let tx = self.reading()?;
        let known: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM profiles WHERE id = ?)",
            [owner.as_str()],
            |r| r.get(0),
        )?;
        if !known {
            return Ok(None);
        }
        let mut statement =
            tx.prepare("SELECT kind, enabled, minute FROM reminder_settings WHERE profile_id = ?")?;
        let mut rows = statement.query([owner.as_str()])?;
        let mut settings = Settings::default();
        while let Some(row) = rows.next()? {
            let code: String = row.get(0)?;
            let kind = Kind::ALL
                .into_iter()
                .find(|kind| kind.code() == code)
                .ok_or(StoreError::Unreadable("type de rappel"))?;
            let at = ClockTime::from_minutes(row.get(2)?)
                .map_err(|_| StoreError::Unreadable("heure d'un rappel"))?;
            let enabled = row.get(1)?;
            settings.set(kind, Setting { enabled, at });
        }
        Ok(Some(settings))
    }

    fn save_reminder(&self, owner: &ProfileId, kind: Kind, setting: Setting) -> Result<bool> {
        let written = self.0.execute(
            "INSERT INTO reminder_settings(profile_id, kind, enabled, minute)
             SELECT id, ?2, ?3, ?4 FROM profiles WHERE id = ?1
             ON CONFLICT(profile_id, kind) DO UPDATE SET
                 enabled = excluded.enabled, minute = excluded.minute",
            params![
                owner.as_str(),
                kind.code(),
                setting.enabled,
                setting.at.minutes()
            ],
        )?;
        Ok(written > 0)
    }

    fn load_agenda(&self, owner: &ProfileId, today: NaiveDate, last: NaiveDate) -> Result<Agenda> {
        let tx = self.reading()?;
        let first_due: Option<String> = tx.query_row(
            "SELECT min(due_day) FROM cycles WHERE profile_id = ? AND state = 'active'",
            [owner.as_str()],
            |r| r.get(0),
        )?;
        let mut statement = tx.prepare(
            "SELECT day FROM exams WHERE profile_id = ? AND state = 'planned'
                 AND outcome IS NULL AND day > ? AND day <= date(?, '+1 day')",
        )?;
        let exams = statement
            .query_map(
                [owner.as_str(), &today.to_string(), &last.to_string()],
                |r| r.get(0),
            )?
            .map(|found| day(found?))
            .collect::<Result<_>>()?;
        let preparations = preparations::pending(&tx, owner, today)?
            .into_iter()
            .map(|(_, p)| (p.date, p.exam_date))
            .collect();
        Ok(Agenda {
            first_due: first_due.map(day).transpose()?,
            exams,
            preparations,
        })
    }
}
