//! Mascotte : une préférence de profil, sans table à elle (ADR-001).
use super::{Result, Store, profiles::MASCOT_KEY};
use crate::{domain::profile::ProfileId, usecases::mascot::Mascot};
use rusqlite::OptionalExtension;

const HIDDEN: &str = "hidden";
const SHOWN: &str = "shown";

impl Mascot for Store {
    type Error = super::StoreError;

    /// Comme les autres préférences, absente ou illisible vaut son défaut : montrée.
    fn load_mascot(&self, owner: &ProfileId) -> Result<Option<bool>> {
        let stored = self.0.query_row(
            "SELECT p.value FROM profiles
             LEFT JOIN profile_preferences p ON p.profile_id = profiles.id AND p.key = ?2
             WHERE profiles.id = ?1",
            [owner.as_str(), MASCOT_KEY],
            |r| r.get::<_, Option<String>>(0),
        );
        let stored = stored.optional()?;
        Ok(stored.map(|value| value.as_deref() != Some(HIDDEN)))
    }

    fn save_mascot(&self, owner: &ProfileId, shown: bool) -> Result<bool> {
        let tx = self.writing()?;
        let written = tx.execute(
            "INSERT INTO profile_preferences(profile_id, key, value)
             SELECT id, ?2, ?3 FROM profiles WHERE id = ?1
             ON CONFLICT(profile_id, key) DO UPDATE SET value = excluded.value",
            [
                owner.as_str(),
                MASCOT_KEY,
                if shown { SHOWN } else { HIDDEN },
            ],
        )?;
        tx.commit()?;
        Ok(written > 0)
    }
}
