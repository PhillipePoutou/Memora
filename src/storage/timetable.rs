use super::{
    Result, Store, StoreError,
    courses::{day, exists},
    exams, subjects,
};
use crate::{
    domain::{
        profile::{Invalid, ProfileId},
        subject::SubjectId,
        timetable::{
            Change, ClockTime, Hours, Rhythm, Slot, SlotDetails, SlotId, SlotSource, Timetable,
            WeekCalendar, WeekLetter, WeekReference,
        },
    },
    usecases::{courses::Write, timetable::Timetables},
};
use chrono::{NaiveDate, Weekday};
use rusqlite::{Connection, Row, params};
use std::collections::BTreeMap;

const COLUMNS: &str = "id, version, created_utc, source, subject_id, weekday, start_minute, \
     end_minute, week, first_day, last_day, place";

impl Timetables for Store {
    type Error = StoreError;

    fn insert_slot(&self, owner: &ProfileId, details: &SlotDetails) -> Result<Write<Slot>> {
        self.committed(|db| {
            if let Some(refused) = refused(db, owner, details)? {
                return Ok(refused);
            }
            let id: String = db.query_row(
                "INSERT INTO timetable_slots(profile_id, source, subject_id, weekday,
                     start_minute, end_minute, week, first_day, last_day, place)
                 VALUES (?, 'manual', ?, ?, ?, ?, ?, ?, ?, ?) RETURNING id",
                params![
                    owner.as_str(),
                    details.subject.as_str(),
                    details.weekday.number_from_monday(),
                    details.hours.start().minutes(),
                    details.hours.end().minutes(),
                    week_column(details.rhythm),
                    details.first.to_string(),
                    details.last.map(|d| d.to_string()),
                    details.place,
                ],
                |r| r.get(0),
            )?;
            Ok(Write::Done(require(db, owner, &id)?))
        })
    }

    fn load_slot(&self, owner: &ProfileId, id: &SlotId) -> Result<Option<Slot>> {
        read(&*self.reading()?, owner, id.as_str())
    }

    fn list_slots(&self, owner: &ProfileId) -> Result<Option<Vec<Slot>>> {
        let tx = self.reading()?;
        if !known(&tx, owner)? {
            return Ok(None);
        }
        Ok(Some(all(&tx, owner)?))
    }

    fn update_slot(
        &self,
        owner: &ProfileId,
        id: &SlotId,
        version: i64,
        details: &SlotDetails,
    ) -> Result<Write<Slot>> {
        self.committed(|db| {
            let Some(current) = read(db, owner, id.as_str())? else {
                return Ok(Write::Missing);
            };
            if current.version != version {
                return Ok(Write::Stale);
            }
            if current.details == *details {
                return Ok(Write::Done(current));
            }
            if let Some(refused) = refused(db, owner, details)? {
                return Ok(refused);
            }
            if !current.keeps_exceptions(details, &calendar(db, owner)?) {
                return Ok(Write::Refused(Invalid::OrphanedException));
            }
            db.execute(
                "UPDATE timetable_slots SET subject_id = ?, weekday = ?, start_minute = ?,
                     end_minute = ?, week = ?, first_day = ?, last_day = ?, place = ?,
                     version = version + 1
                 WHERE profile_id = ? AND id = ?",
                params![
                    details.subject.as_str(),
                    details.weekday.number_from_monday(),
                    details.hours.start().minutes(),
                    details.hours.end().minutes(),
                    week_column(details.rhythm),
                    details.first.to_string(),
                    details.last.map(|d| d.to_string()),
                    details.place,
                    owner.as_str(),
                    id.as_str(),
                ],
            )?;
            Ok(Write::Done(require(db, owner, id.as_str())?))
        })
    }

    fn delete_slot(&self, owner: &ProfileId, id: &SlotId, version: i64) -> Result<Write<()>> {
        self.committed(|db| {
            let Some(current) = read(db, owner, id.as_str())? else {
                return Ok(Write::Missing);
            };
            if current.version != version {
                return Ok(Write::Stale);
            }
            // Les exceptions partent avec lui, par la clé étrangère.
            db.execute(
                "DELETE FROM timetable_slots WHERE profile_id = ? AND id = ?",
                [owner.as_str(), id.as_str()],
            )?;
            Ok(Write::Done(()))
        })
    }

    fn save_exception(
        &self,
        owner: &ProfileId,
        id: &SlotId,
        version: i64,
        occurrence: NaiveDate,
        change: Option<&Change>,
    ) -> Result<Write<Slot>> {
        self.committed(|db| {
            let Some(current) = read(db, owner, id.as_str())? else {
                return Ok(Write::Missing);
            };
            if current.version != version {
                return Ok(Write::Stale);
            }
            if change.is_some() && !current.details.occurs_on(occurrence, &calendar(db, owner)?) {
                return Ok(Write::Refused(Invalid::NoOccurrence));
            }
            if current.exceptions.get(&occurrence) == change {
                return Ok(Write::Done(current));
            }
            let key = [owner.as_str(), id.as_str(), &occurrence.to_string()];
            db.execute(
                "DELETE FROM timetable_exceptions
                 WHERE profile_id = ? AND slot_id = ? AND day = ?",
                key,
            )?;
            if let Some(change) = change {
                let (kind, moved, hours, place) = match change {
                    Change::Cancelled => ("cancelled", None, None, None),
                    Change::Moved { date, hours, place } => (
                        "moved",
                        Some(date.to_string()),
                        Some(*hours),
                        place.as_ref(),
                    ),
                };
                db.execute(
                    "INSERT INTO timetable_exceptions(profile_id, slot_id, day, kind, moved_day,
                         start_minute, end_minute, place)
                     VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
                    params![
                        key[0],
                        key[1],
                        key[2],
                        kind,
                        moved,
                        hours.map(|h| h.start().minutes()),
                        hours.map(|h| h.end().minutes()),
                        place,
                    ],
                )?;
            }
            db.execute(
                "UPDATE timetable_slots SET version = version + 1
                 WHERE profile_id = ? AND id = ?",
                [owner.as_str(), id.as_str()],
            )?;
            Ok(Write::Done(require(db, owner, id.as_str())?))
        })
    }

    fn load_weeks(&self, owner: &ProfileId) -> Result<Option<WeekCalendar>> {
        let tx = self.reading()?;
        if !known(&tx, owner)? {
            return Ok(None);
        }
        Ok(Some(calendar(&tx, owner)?))
    }

    fn save_week(
        &self,
        owner: &ProfileId,
        date: NaiveDate,
        letter: Option<WeekLetter>,
    ) -> Result<Write<WeekCalendar>> {
        self.committed(|db| {
            if !known(db, owner)? {
                return Ok(Write::Missing);
            }
            let mut weeks = calendar(db, owner)?;
            weeks.set(date, letter);
            let empty = weeks.references().next().is_none();
            for slot in all(db, owner)? {
                if empty && slot.details.rhythm != Rhythm::Weekly {
                    return Ok(Write::Refused(Invalid::MissingWeekReference));
                }
                if !slot.keeps_exceptions(&slot.details, &weeks) {
                    return Ok(Write::Refused(Invalid::OrphanedException));
                }
            }
            let monday = crate::domain::timetable::monday_of(date).to_string();
            db.execute(
                "DELETE FROM week_references WHERE profile_id = ? AND monday = ?",
                [owner.as_str(), &monday],
            )?;
            if let Some(letter) = letter {
                db.execute(
                    "INSERT INTO week_references(profile_id, monday, letter) VALUES (?, ?, ?)",
                    [owner.as_str(), &monday, letter_name(letter)],
                )?;
            }
            Ok(Write::Done(weeks))
        })
    }

    fn load_timetable(
        &self,
        owner: &ProfileId,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Option<Timetable>> {
        let tx = self.reading()?;
        if !known(&tx, owner)? {
            return Ok(None);
        }
        Ok(Some(Timetable {
            weeks: calendar(&tx, owner)?,
            slots: all(&tx, owner)?,
            subjects: subjects::all(&tx, owner)?,
            exams: exams::between(&tx, owner, from, to)?,
        }))
    }
}

fn known(db: &Connection, owner: &ProfileId) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM profiles WHERE id = ?)",
        [owner.as_str()],
        |r| r.get(0),
    )?)
}

/// Matière absente de ce profil, ou alternance sans repère.
fn refused<T>(
    db: &Connection,
    owner: &ProfileId,
    details: &SlotDetails,
) -> Result<Option<Write<T>>> {
    if !exists(db, "subjects", owner, details.subject.as_str())? {
        return Ok(Some(Write::Missing));
    }
    if details.rhythm != Rhythm::Weekly && calendar(db, owner)?.references().next().is_none() {
        return Ok(Some(Write::Refused(Invalid::MissingWeekReference)));
    }
    Ok(None)
}

fn calendar(db: &Connection, owner: &ProfileId) -> Result<WeekCalendar> {
    let mut statement =
        db.prepare("SELECT monday, letter FROM week_references WHERE profile_id = ?")?;
    let mut rows = statement.query([owner.as_str()])?;
    let mut references = Vec::new();
    while let Some(row) = rows.next()? {
        references.push(WeekReference {
            monday: day(row.get(0)?)?,
            letter: letter(&row.get::<_, String>(1)?)?,
        });
    }
    Ok(WeekCalendar::new(references))
}

fn all(db: &Connection, owner: &ProfileId) -> Result<Vec<Slot>> {
    let mut statement = db.prepare(
        "SELECT id FROM timetable_slots WHERE profile_id = ? ORDER BY created_utc, rowid",
    )?;
    let mut rows = statement.query([owner.as_str()])?;
    let mut slots = Vec::new();
    while let Some(row) = rows.next()? {
        slots.push(require(db, owner, &row.get::<_, String>(0)?)?);
    }
    Ok(slots)
}

fn require(db: &Connection, owner: &ProfileId, id: &str) -> Result<Slot> {
    read(db, owner, id)?.ok_or(StoreError::Unreadable("créneau"))
}

fn read(db: &Connection, owner: &ProfileId, id: &str) -> Result<Option<Slot>> {
    let mut statement = db.prepare(&format!(
        "SELECT {COLUMNS} FROM timetable_slots WHERE profile_id = ? AND id = ?"
    ))?;
    let mut rows = statement.query([owner.as_str(), id])?;
    let Some(row) = rows.next()? else {
        return Ok(None);
    };
    let mut slot = decode(row)?;
    slot.exceptions = exceptions(db, owner, id)?;
    Ok(Some(slot))
}

fn exceptions(
    db: &Connection,
    owner: &ProfileId,
    slot: &str,
) -> Result<BTreeMap<NaiveDate, Change>> {
    let mut statement = db.prepare(
        "SELECT day, kind, moved_day, start_minute, end_minute, place
         FROM timetable_exceptions WHERE profile_id = ? AND slot_id = ?",
    )?;
    let mut rows = statement.query([owner.as_str(), slot])?;
    let mut exceptions = BTreeMap::new();
    while let Some(row) = rows.next()? {
        let change = match row.get::<_, String>(1)?.as_str() {
            "cancelled" => Change::Cancelled,
            "moved" => Change::Moved {
                date: day(row.get(2)?)?,
                hours: hours(row.get(3)?, row.get(4)?)?,
                place: row.get(5)?,
            },
            _ => return Err(StoreError::Unreadable("exception")),
        };
        exceptions.insert(day(row.get(0)?)?, change);
    }
    Ok(exceptions)
}

/// Lit une ligne dans l'ordre de `COLUMNS`, sans les exceptions.
fn decode(row: &Row<'_>) -> Result<Slot> {
    let source = match row.get::<_, String>(3)?.as_str() {
        "manual" => SlotSource::Manual,
        "school" => SlotSource::School,
        _ => return Err(StoreError::Unreadable("source du créneau")),
    };
    let weekday = row
        .get::<_, u8>(5)?
        .checked_sub(1)
        .and_then(|n| Weekday::try_from(n).ok())
        .ok_or(StoreError::Unreadable("jour du créneau"))?;
    let rhythm = match row.get::<_, Option<String>>(8)? {
        None => Rhythm::Weekly,
        Some(name) => Rhythm::Alternate(letter(&name)?),
    };
    Ok(Slot {
        id: SlotId::new(row.get::<_, String>(0)?),
        version: row.get(1)?,
        created_utc: row.get(2)?,
        source,
        details: SlotDetails {
            subject: SubjectId::new(row.get::<_, String>(4)?),
            weekday,
            hours: hours(row.get(6)?, row.get(7)?)?,
            rhythm,
            first: day(row.get(9)?)?,
            last: row.get::<_, Option<String>>(10)?.map(day).transpose()?,
            place: row.get(11)?,
        },
        exceptions: BTreeMap::new(),
    })
}

fn hours(start: u16, end: u16) -> Result<Hours> {
    ClockTime::from_minutes(start)
        .and_then(|start| Hours::new(start, ClockTime::from_minutes(end)?))
        .map_err(|_| StoreError::Unreadable("horaire"))
}

fn letter(name: &str) -> Result<WeekLetter> {
    match name {
        "a" => Ok(WeekLetter::A),
        "b" => Ok(WeekLetter::B),
        _ => Err(StoreError::Unreadable("semaine")),
    }
}

fn letter_name(letter: WeekLetter) -> &'static str {
    match letter {
        WeekLetter::A => "a",
        WeekLetter::B => "b",
    }
}

fn week_column(rhythm: Rhythm) -> Option<&'static str> {
    match rhythm {
        Rhythm::Weekly => None,
        Rhythm::Alternate(letter) => Some(letter_name(letter)),
    }
}

#[cfg(test)]
mod tests {
    use super::{super::migrations, *};
    use crate::usecases::{Error, timetable as usecases};

    fn date(day: &str) -> NaiveDate {
        day.parse().unwrap()
    }

    fn time(start: &str, end: &str) -> Hours {
        Hours::new(start.parse().unwrap(), end.parse().unwrap()).unwrap()
    }

    /// Base venue du schéma précédent, avec deux profils et leurs matières.
    fn open() -> Store {
        let mut db = Connection::open_in_memory().unwrap();
        migrations::run_first(&mut db, 9).unwrap();
        db.execute_batch(
            "INSERT INTO profiles(id, name) VALUES ('a', 'A'), ('b', 'B');
             INSERT INTO subjects(id, profile_id, name, color, icon, coefficient)
             VALUES ('m', 'a', 'Maths', '#000000', 'generic', 100),
                    ('n', 'b', 'Maths', '#000000', 'generic', 100)",
        )
        .unwrap();
        Store::prepare(db).unwrap()
    }

    fn mondays() -> SlotDetails {
        SlotDetails::new(
            SubjectId::new("m"),
            Weekday::Mon,
            time("08:00", "09:00"),
            date("2026-09-07"),
        )
    }

    /// Les contraintes tiennent sans passer par les cas d'usage.
    #[test]
    fn the_database_refuses_cross_profile_links_and_false_values() {
        let store = open();
        let a = ProfileId::new("a");
        let slot = usecases::create_slot(&store, &a, mondays()).unwrap();
        let slot = usecases::change(
            &store,
            &a,
            &slot.id,
            slot.version,
            date("2026-09-14"),
            Change::Cancelled,
        )
        .unwrap();
        let refused = |sql: &str, constraint: &str| {
            let error = store.0.execute(sql, []).expect_err(sql).to_string();
            assert!(error.contains(constraint), "{sql} : {error}");
        };
        for sql in [
            "INSERT INTO timetable_slots(profile_id, subject_id, source, weekday, start_minute,
                 end_minute, first_day)
             VALUES ('b', 'm', 'manual', 1, 480, 540, '2026-09-07')",
            "INSERT INTO timetable_exceptions(profile_id, slot_id, day, kind)
             SELECT 'b', id, '2026-09-21', 'cancelled' FROM timetable_slots",
        ] {
            refused(sql, "FOREIGN KEY");
        }
        for change in [
            "weekday = 0",
            "weekday = 8",
            "end_minute = start_minute",
            "end_minute = 1440",
            "week = 'c'",
            "first_day = '2026-02-30'",
            "last_day = '2026-01-01'",
        ] {
            refused(&format!("UPDATE timetable_slots SET {change}"), "CHECK");
        }
        for change in [
            "kind = 'moved'",
            "place = 'B12'",
            "moved_day = '2026-09-15'",
            "kind = 'moved', moved_day = '2026-09-15', start_minute = 540, end_minute = 480",
        ] {
            refused(
                &format!("UPDATE timetable_exceptions SET {change}"),
                "CHECK",
            );
        }
        // 2026-09-08 est un mardi.
        refused(
            "INSERT INTO week_references VALUES ('a', '2026-09-08', 'a')",
            "CHECK",
        );
        assert_eq!(usecases::slot(&store, &a, &slot.id), Ok(slot));
    }

    #[test]
    fn a_failed_exception_keeps_the_previous_one_and_the_version() {
        let store = open();
        let a = ProfileId::new("a");
        let slot = usecases::create_slot(&store, &a, mondays()).unwrap();
        let day = date("2026-09-14");
        let slot =
            usecases::change(&store, &a, &slot.id, slot.version, day, Change::Cancelled).unwrap();
        // La panne survient après le retrait de l'ancienne exception.
        store
            .0
            .execute_batch(
                "CREATE TRIGGER panne BEFORE INSERT ON timetable_exceptions
                 BEGIN SELECT RAISE(ABORT, 'panne'); END",
            )
            .unwrap();
        let moved = Change::Moved {
            date: date("2026-09-15"),
            hours: time("10:00", "11:00"),
            place: None,
        };
        let result = usecases::change(&store, &a, &slot.id, slot.version, day, moved);
        assert!(matches!(result, Err(Error::Storage(_))));
        assert_eq!(usecases::slot(&store, &a, &slot.id), Ok(slot));
    }
}
