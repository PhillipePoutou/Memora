//! Sons : deux préférences de profil, sans table à elles (ADR-001).
use super::{
    Result, Store,
    profiles::{SOUND_VOLUME_KEY, SOUNDS_KEY},
};
use crate::{
    domain::{
        profile::ProfileId,
        sound::{SoundSettings, Volume},
    },
    usecases::sounds::Sounds,
};

impl Sounds for Store {
    type Error = super::StoreError;

    /// Comme les autres préférences, absente ou illisible vaut son défaut.
    fn load_sounds(&self, owner: &ProfileId) -> Result<Option<SoundSettings>> {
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
            tx.prepare("SELECT key, value FROM profile_preferences WHERE profile_id = ?")?;
        let mut rows = statement.query([owner.as_str()])?;
        let mut settings = SoundSettings::default();
        while let Some(row) = rows.next()? {
            let value: String = row.get(1)?;
            match row.get::<_, String>(0)?.as_str() {
                SOUNDS_KEY => settings.enabled = value == "on",
                SOUND_VOLUME_KEY => {
                    let volume = value.parse().ok().and_then(Volume::new);
                    settings.volume = volume.unwrap_or_default();
                }
                _ => (),
            }
        }
        Ok(Some(settings))
    }

    fn save_sounds(&self, owner: &ProfileId, settings: SoundSettings) -> Result<bool> {
        let tx = self.writing()?;
        let enabled = if settings.enabled { "on" } else { "off" };
        let volume = settings.volume.percent().to_string();
        let mut written = 0;
        for (key, value) in [(SOUNDS_KEY, enabled), (SOUND_VOLUME_KEY, &volume)] {
            written += tx.execute(
                "INSERT INTO profile_preferences(profile_id, key, value)
                 SELECT id, ?2, ?3 FROM profiles WHERE id = ?1
                 ON CONFLICT(profile_id, key) DO UPDATE SET value = excluded.value",
                [owner.as_str(), key, value],
            )?;
        }
        tx.commit()?;
        Ok(written > 0)
    }
}
