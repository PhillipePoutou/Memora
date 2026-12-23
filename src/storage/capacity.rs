use super::{Result, Store, StoreError};
use crate::{
    domain::{
        capacity::{Capacity, Limit, NaiveDate, Weekday},
        profile::ProfileId,
    },
    usecases::capacity::{Capacities, CapacitySettings, CapacityUpdate},
};
use rusqlite::{Connection, OptionalExtension, params};

/// Du lundi au dimanche, enregistrés de 1 à 7.
const WEEK: [Weekday; 7] = [
    Weekday::Mon,
    Weekday::Tue,
    Weekday::Wed,
    Weekday::Thu,
    Weekday::Fri,
    Weekday::Sat,
    Weekday::Sun,
];

impl Capacities for Store {
    type Error = StoreError;

    fn load_capacity(&self, id: &ProfileId) -> Result<Option<CapacitySettings>> {
        read(&*self.reading()?, id)
    }

    fn save_capacity(
        &self,
        id: &ProfileId,
        version: i64,
        capacity: &Capacity,
    ) -> Result<CapacityUpdate> {
        let tx = self.writing()?;
        let Some(current) = read(&tx, id)? else {
            return Ok(CapacityUpdate::Missing);
        };
        if current.version != version {
            return Ok(CapacityUpdate::Stale);
        }
        if current.capacity == *capacity {
            return Ok(CapacityUpdate::Done(current));
        }
        let version = version + 1;
        tx.execute(
            "INSERT INTO capacity_versions(profile_id, version) VALUES (?, ?)
             ON CONFLICT(profile_id) DO UPDATE SET version = excluded.version",
            params![id.as_str(), version],
        )?;
        tx.execute(
            "DELETE FROM weekly_limits WHERE profile_id = ?",
            [id.as_str()],
        )?;
        for (number, day) in (1..).zip(WEEK) {
            if let Some(limit) = capacity.weekly(day) {
                tx.execute(
                    "INSERT INTO weekly_limits(profile_id, weekday, revisions) VALUES (?, ?, ?)",
                    params![id.as_str(), number, limit.revisions()],
                )?;
            }
        }
        tx.execute("DELETE FROM leave_days WHERE profile_id = ?", [id.as_str()])?;
        {
            let mut insert = tx.prepare("INSERT INTO leave_days(profile_id, day) VALUES (?, ?)")?;
            for day in capacity.leave() {
                insert.execute([id.as_str(), &day.to_string()])?;
            }
        }
        tx.commit()?;
        Ok(CapacityUpdate::Done(CapacitySettings {
            version,
            capacity: capacity.clone(),
        }))
    }
}

pub(super) fn read(db: &Connection, id: &ProfileId) -> Result<Option<CapacitySettings>> {
    let version = db
        .query_row(
            "SELECT coalesce(v.version, 0) FROM profiles p
             LEFT JOIN capacity_versions v ON v.profile_id = p.id WHERE p.id = ?",
            [id.as_str()],
            |r| r.get(0),
        )
        .optional()?;
    let Some(version) = version else {
        return Ok(None);
    };
    let unreadable = || StoreError::Unreadable("plafonds");
    let mut capacity = Capacity::default();

    let mut limits =
        db.prepare("SELECT weekday, revisions FROM weekly_limits WHERE profile_id = ?")?;
    let mut rows = limits.query([id.as_str()])?;
    while let Some(row) = rows.next()? {
        let number: usize = row.get(0)?;
        let day = number.checked_sub(1).and_then(|index| WEEK.get(index));
        capacity.set_weekly(*day.ok_or_else(unreadable)?, Some(Limit::new(row.get(1)?)));
    }

    let mut leave = db.prepare("SELECT day FROM leave_days WHERE profile_id = ?")?;
    let mut rows = leave.query([id.as_str()])?;
    while let Some(row) = rows.next()? {
        let day: NaiveDate = row.get::<_, String>(0)?.parse().map_err(|_| unreadable())?;
        capacity.add_leave(day, day).map_err(|_| unreadable())?;
    }
    Ok(Some(CapacitySettings { version, capacity }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{preferences::Preferences, profile::ProfileDetails};
    use crate::usecases::profiles::Profiles;

    fn store_with_profile() -> (Store, ProfileId) {
        let store = Store::prepare(Connection::open_in_memory().unwrap()).unwrap();
        let details = ProfileDetails {
            name: "Élève".into(),
            program: None,
            establishment: None,
            time_zone: "Europe/Paris".parse().unwrap(),
            preferences: Preferences::default(),
        };
        let id = store.insert(&details).unwrap().id;
        (store, id)
    }

    #[test]
    fn the_base_refuses_negative_or_fractional_limits() {
        let (store, id) = store_with_profile();
        for wrong in ["-1", "1.5", "'six'", "4294967296", "NULL"] {
            let sql = format!("INSERT INTO weekly_limits VALUES (?, 1, {wrong})");
            assert!(store.0.execute(&sql, [id.as_str()]).is_err(), "{wrong}");
        }
    }

    #[test]
    fn the_base_refuses_unknown_weekdays_and_dates() {
        let (store, id) = store_with_profile();
        for sql in [
            "INSERT INTO weekly_limits VALUES (?, 0, 1)",
            "INSERT INTO weekly_limits VALUES (?, 8, 1)",
            "INSERT INTO leave_days VALUES (?, '2027-02-30')",
            "INSERT INTO leave_days VALUES (?, '4 janvier')",
        ] {
            assert!(store.0.execute(sql, [id.as_str()]).is_err(), "{sql}");
        }
    }

    #[test]
    fn failed_save_writes_nothing() {
        let (store, id) = store_with_profile();
        let mut capacity = Capacity::default();
        capacity.set_weekly(Weekday::Mon, Some(Limit::new(6)));
        let saved = store.save_capacity(&id, 0, &capacity).unwrap();
        store
            .0
            .execute_batch(
                "CREATE TRIGGER panne BEFORE INSERT ON leave_days
                 BEGIN SELECT RAISE(ABORT, 'panne'); END",
            )
            .unwrap();
        let mut changed = capacity.clone();
        changed.set_weekly(Weekday::Mon, Some(Limit::new(1)));
        let day = "2027-01-04".parse().unwrap();
        changed.add_leave(day, day).unwrap();
        assert!(store.save_capacity(&id, 1, &changed).is_err());
        let read = store.load_capacity(&id).unwrap().unwrap();
        assert_eq!(CapacityUpdate::Done(read), saved);
    }
}
