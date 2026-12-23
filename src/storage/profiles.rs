use super::{Result, Store, StoreError};
use crate::{
    domain::{
        preferences::{CardSize, Preferences, Theme},
        profile::{Profile, ProfileDetails, ProfileId, ProfileSummary, ProgramPeriod},
        program::{CollegeGrade, LyceeGrade, LyceeTrack, MedicineStage, Program},
    },
    usecases::profiles::{Profiles, Update},
};
use rusqlite::{Connection, OptionalExtension, params};

impl Profiles for Store {
    type Error = StoreError;

    fn insert(&self, details: &ProfileDetails) -> Result<Profile> {
        let tx = self.writing()?;
        let id = tx.query_row(
            "INSERT INTO profiles(name, establishment, time_zone) VALUES (?, ?, ?) RETURNING id",
            params![
                details.name,
                details.establishment,
                details.time_zone.name()
            ],
            |r| r.get(0).map(|id: String| ProfileId::new(id)),
        )?;
        if let Some(program) = &details.program {
            append_program(&tx, &id, program)?;
        }
        write_preferences(&tx, &id, &Preferences::default(), &details.preferences)?;
        let profile = require(&tx, &id)?;
        tx.commit()?;
        Ok(profile)
    }

    fn load(&self, id: &ProfileId) -> Result<Option<Profile>> {
        read(&*self.reading()?, id)
    }

    fn list(&self) -> Result<Vec<ProfileSummary>> {
        let mut statement = self
            .0
            .prepare("SELECT id, name FROM profiles ORDER BY created_utc, rowid")?;
        let rows = statement.query_map([], |r| {
            Ok(ProfileSummary {
                id: ProfileId::new(r.get::<_, String>(0)?),
                name: r.get(1)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn update(&self, id: &ProfileId, version: i64, details: &ProfileDetails) -> Result<Update> {
        let tx = self.writing()?;
        let Some(current) = read(&tx, id)? else {
            return Ok(Update::Missing);
        };
        if current.version != version {
            return Ok(Update::Stale);
        }
        if current.details == *details {
            return Ok(Update::Done(current));
        }
        tx.execute(
            "UPDATE profiles SET name = ?, establishment = ?, time_zone = ?, version = version + 1
             WHERE id = ?",
            params![
                details.name,
                details.establishment,
                details.time_zone.name(),
                id.as_str()
            ],
        )?;
        if let Some(program) = &details.program
            && current.details.program.as_ref() != Some(program)
        {
            append_program(&tx, id, program)?;
        }
        write_preferences(&tx, id, &current.details.preferences, &details.preferences)?;
        let profile = require(&tx, id)?;
        tx.commit()?;
        Ok(Update::Done(profile))
    }

    fn program_history(&self, id: &ProfileId) -> Result<Option<Vec<ProgramPeriod>>> {
        let tx = self.reading()?;
        let known: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM profiles WHERE id = ?)",
            [id.as_str()],
            |r| r.get(0),
        )?;
        known.then(|| read_programs(&tx, id, i64::MAX)).transpose()
    }

    fn active(&self) -> Result<Option<ProfileId>> {
        Ok(self
            .0
            .query_row("SELECT profile_id FROM active_profile", [], |r| {
                r.get(0).map(|id: String| ProfileId::new(id))
            })
            .optional()?)
    }

    fn activate(&self, id: &ProfileId) -> Result<Option<Profile>> {
        let tx = self.writing()?;
        let Some(profile) = read(&tx, id)? else {
            return Ok(None);
        };
        tx.execute(
            "INSERT INTO active_profile(singleton, profile_id) VALUES (1, ?)
             ON CONFLICT(singleton) DO UPDATE SET profile_id = excluded.profile_id",
            [id.as_str()],
        )?;
        tx.commit()?;
        Ok(Some(profile))
    }
}

fn require(db: &Connection, id: &ProfileId) -> Result<Profile> {
    read(db, id)?.ok_or(StoreError::Unreadable("profil"))
}

pub(super) fn read(db: &Connection, id: &ProfileId) -> Result<Option<Profile>> {
    let row = db
        .query_row(
            "SELECT version, created_utc, name, establishment, time_zone
             FROM profiles WHERE id = ?",
            [id.as_str()],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get::<_, String>(4)?,
                ))
            },
        )
        .optional()?;
    let Some((version, created_utc, name, establishment, time_zone)) = row else {
        return Ok(None);
    };
    Ok(Some(Profile {
        id: id.clone(),
        version,
        created_utc,
        details: ProfileDetails {
            name,
            program: read_programs(db, id, 1)?.pop().map(|p| p.program),
            establishment,
            time_zone: time_zone
                .parse()
                .map_err(|_| StoreError::Unreadable("fuseau horaire"))?,
            preferences: read_preferences(db, id)?,
        },
    }))
}

/// Les `latest` derniers programmes, du plus ancien au plus récent.
fn read_programs(db: &Connection, id: &ProfileId, latest: i64) -> Result<Vec<ProgramPeriod>> {
    let mut items = db.prepare(
        "SELECT label FROM profile_program_items
         WHERE profile_id = ? AND revision = ? ORDER BY position",
    )?;
    let mut programs = db.prepare(
        "SELECT revision, kind, level, track, course, since_utc FROM profile_programs
         WHERE profile_id = ? ORDER BY revision DESC LIMIT ?",
    )?;
    let mut rows = programs.query(params![id.as_str(), latest])?;
    let mut periods = Vec::new();
    while let Some(row) = rows.next()? {
        let revision: i64 = row.get(0)?;
        let stored = StoredProgram {
            kind: row.get(1)?,
            level: row.get(2)?,
            track: row.get(3)?,
            course: row.get(4)?,
            items: items
                .query_map(params![id.as_str(), revision], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?,
        };
        periods.push(ProgramPeriod {
            program: stored
                .decode()
                .ok_or(StoreError::Unreadable("niveau ou filière"))?,
            since_utc: row.get(5)?,
        });
    }
    periods.reverse();
    Ok(periods)
}

fn append_program(db: &Connection, id: &ProfileId, program: &Program) -> Result<()> {
    let stored = StoredProgram::encode(program);
    let revision: i64 = db.query_row(
        "INSERT INTO profile_programs(profile_id, revision, kind, level, track, course)
         SELECT ?1, coalesce(max(revision), 0) + 1, ?2, ?3, ?4, ?5
         FROM profile_programs WHERE profile_id = ?1
         RETURNING revision",
        params![
            id.as_str(),
            stored.kind,
            stored.level,
            stored.track,
            stored.course
        ],
        |r| r.get(0),
    )?;
    let mut insert = db.prepare(
        "INSERT INTO profile_program_items(profile_id, revision, position, label)
         VALUES (?, ?, ?, ?)",
    )?;
    for (position, label) in stored.items.iter().enumerate() {
        insert.execute(params![id.as_str(), revision, position as i64, label])?;
    }
    Ok(())
}

/// Forme enregistrée d'un programme. Les codes font partie du format de la base :
/// ne pas les renommer.
struct StoredProgram {
    kind: String,
    level: Option<String>,
    track: Option<String>,
    course: Option<String>,
    items: Vec<String>,
}

const COLLEGE: [(CollegeGrade, &str); 4] = [
    (CollegeGrade::Sixieme, "6e"),
    (CollegeGrade::Cinquieme, "5e"),
    (CollegeGrade::Quatrieme, "4e"),
    (CollegeGrade::Troisieme, "3e"),
];
const LYCEE: [(LyceeGrade, &str); 3] = [
    (LyceeGrade::Seconde, "seconde"),
    (LyceeGrade::Premiere, "premiere"),
    (LyceeGrade::Terminale, "terminale"),
];
const TRACKS: [(LyceeTrack, &str); 3] = [
    (LyceeTrack::Generale, "generale"),
    (LyceeTrack::Technologique, "technologique"),
    (LyceeTrack::Professionnelle, "professionnelle"),
];
const CARD_SIZES: [(CardSize, &str); 3] = [
    (CardSize::Compact, "compact"),
    (CardSize::Standard, "standard"),
    (CardSize::Large, "large"),
];
const THEMES: [(Theme, &str); 2] = [(Theme::Dark, "dark"), (Theme::Light, "light")];

fn code<T: PartialEq>(codes: &[(T, &'static str)], value: &T) -> &'static str {
    codes
        .iter()
        .find(|(known, _)| known == value)
        .map(|(_, code)| *code)
        .expect("chaque valeur a un code")
}

fn value<T: Copy>(codes: &[(T, &str)], code: &str) -> Option<T> {
    codes.iter().find(|(_, c)| *c == code).map(|(v, _)| *v)
}

impl StoredProgram {
    fn encode(program: &Program) -> Self {
        let (kind, level, track, course, items) = match program {
            Program::College(grade) => (
                "college",
                Some(code(&COLLEGE, grade).to_owned()),
                None,
                None,
                &[][..],
            ),
            Program::Lycee {
                grade,
                track,
                specialties,
            } => (
                "lycee",
                Some(code(&LYCEE, grade).to_owned()),
                track.map(|t| code(&TRACKS, &t).to_owned()),
                None,
                &specialties[..],
            ),
            Program::Medicine(stage) => {
                let level = match stage {
                    MedicineStage::Pass => "pass".to_owned(),
                    MedicineStage::Las => "las".to_owned(),
                    MedicineStage::Year(year) => year.to_string(),
                };
                ("medicine", Some(level), None, None, &[][..])
            }
            Program::Other {
                course,
                year,
                modules,
            } => (
                "other",
                year.clone(),
                None,
                Some(course.clone()),
                &modules[..],
            ),
        };
        Self {
            kind: kind.to_owned(),
            level,
            track,
            course,
            items: items.to_vec(),
        }
    }

    fn decode(self) -> Option<Program> {
        Some(match self.kind.as_str() {
            "college" => Program::College(value(&COLLEGE, &self.level?)?),
            "lycee" => Program::Lycee {
                grade: value(&LYCEE, &self.level?)?,
                track: match self.track {
                    Some(track) => Some(value(&TRACKS, &track)?),
                    None => None,
                },
                specialties: self.items,
            },
            "medicine" => Program::Medicine(match self.level?.as_str() {
                "pass" => MedicineStage::Pass,
                "las" => MedicineStage::Las,
                year => MedicineStage::Year(year.parse().ok()?),
            }),
            "other" => Program::Other {
                course: self.course?,
                year: self.level,
                modules: self.items,
            },
            _ => return None,
        })
    }
}

const CARD_SIZE_KEY: &str = "j_card_size";
const THEME_KEY: &str = "theme";
/// Sons (#37), lus et écrits par `sounds`.
pub(super) const SOUNDS_KEY: &str = "sounds";
pub(super) const SOUND_VOLUME_KEY: &str = "sound_volume";
/// Mascotte (#34), lue et écrite par `mascot`.
pub(super) const MASCOT_KEY: &str = "mascot";
/// Toutes les clés écrites : la sauvegarde n'emporte qu'elles.
pub(super) const PREFERENCE_KEYS: [&str; 5] = [
    CARD_SIZE_KEY,
    THEME_KEY,
    SOUNDS_KEY,
    SOUND_VOLUME_KEY,
    MASCOT_KEY,
];

/// Une préférence absente ou illisible vaut sa valeur par défaut : un réglage
/// d'affichage ne doit pas empêcher d'ouvrir un profil. Les clés inconnues, dont
/// l'ancienne `today_animation`, sont ignorées.
fn read_preferences(db: &Connection, id: &ProfileId) -> Result<Preferences> {
    let mut preferences = Preferences::default();
    let mut statement =
        db.prepare("SELECT key, value FROM profile_preferences WHERE profile_id = ?")?;
    let mut rows = statement.query([id.as_str()])?;
    while let Some(row) = rows.next()? {
        let stored: String = row.get(1)?;
        match row.get::<_, String>(0)?.as_str() {
            CARD_SIZE_KEY => {
                preferences.card_size = value(&CARD_SIZES, &stored).unwrap_or_default();
            }
            THEME_KEY => preferences.theme = value(&THEMES, &stored).unwrap_or_default(),
            _ => (),
        }
    }
    Ok(preferences)
}

/// N'écrit que ce qui change, pour ne pas écraser une valeur ignorée à la lecture.
fn write_preferences(
    db: &Connection,
    id: &ProfileId,
    before: &Preferences,
    after: &Preferences,
) -> Result<()> {
    let set = |key: &str, value: &str| {
        db.execute(
            "INSERT INTO profile_preferences(profile_id, key, value) VALUES (?, ?, ?)
             ON CONFLICT(profile_id, key) DO UPDATE SET value = excluded.value",
            [id.as_str(), key, value],
        )
    };
    if before.card_size != after.card_size {
        set(CARD_SIZE_KEY, code(&CARD_SIZES, &after.card_size))?;
    }
    if before.theme != after.theme {
        set(THEME_KEY, code(&THEMES, &after.theme))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{super::migrations, *};
    use crate::usecases::profiles as usecases;

    fn store() -> Store {
        Store::prepare(Connection::open_in_memory().unwrap()).unwrap()
    }

    fn troisieme(name: &str) -> ProfileDetails {
        ProfileDetails {
            name: name.into(),
            program: Some(Program::College(CollegeGrade::Troisieme)),
            establishment: None,
            time_zone: "Europe/Paris".parse().unwrap(),
            preferences: Preferences::default(),
        }
    }

    #[test]
    fn every_program_is_read_back_identically() {
        let store = store();
        let mut programs = CollegeGrade::ALL.map(Program::College).to_vec();
        for grade in LyceeGrade::ALL {
            for track in LyceeTrack::ALL.map(Some).into_iter().chain([None]) {
                programs.push(Program::Lycee {
                    grade,
                    track,
                    specialties: vec!["SVT".into(), "Mathématiques".into()],
                });
            }
        }
        programs.extend(
            [
                MedicineStage::Pass,
                MedicineStage::Las,
                MedicineStage::Year(4),
            ]
            .map(Program::Medicine),
        );
        programs.push(Program::Other {
            course: "Licence de droit".into(),
            year: Some("L2".into()),
            modules: vec!["Droit civil".into()],
        });
        for program in programs {
            let details = ProfileDetails {
                program: Some(program),
                ..troisieme("Élève")
            };
            assert_eq!(store.insert(&details).unwrap().details, details);
        }
    }

    /// Les notes n'existent pas encore : une table fictive tient lieu d'objet
    /// rattaché au profil.
    #[test]
    fn owned_rows_survive_a_level_change() {
        let store = store();
        let a = store.insert(&troisieme("A")).unwrap();
        let b = store.insert(&troisieme("B")).unwrap();
        store
            .0
            .execute_batch(
                "CREATE TABLE grades(profile_id TEXT NOT NULL REFERENCES profiles(id), grade)",
            )
            .unwrap();
        for (id, grade) in [(&a.id, 14), (&a.id, 9), (&b.id, 17)] {
            store
                .0
                .execute(
                    "INSERT INTO grades VALUES (?, ?)",
                    params![id.as_str(), grade],
                )
                .unwrap();
        }
        let grades = |id: &ProfileId| -> Vec<i64> {
            store
                .0
                .prepare("SELECT grade FROM grades WHERE profile_id = ? ORDER BY rowid")
                .unwrap()
                .query_map([id.as_str()], |r| r.get(0))
                .unwrap()
                .map(|grade| grade.unwrap())
                .collect()
        };
        let seconde = ProfileDetails {
            program: Some(Program::Lycee {
                grade: LyceeGrade::Seconde,
                track: None,
                specialties: vec![],
            }),
            ..a.details.clone()
        };
        let moved = usecases::update(&store, &a.id, a.version, seconde).unwrap();
        assert_eq!(moved.id, a.id);
        assert_eq!(grades(&a.id), [14, 9]);
        assert_eq!(grades(&b.id), [17]);
        assert!(
            store
                .0
                .execute("DELETE FROM profiles WHERE id = ?", [a.id.as_str()])
                .is_err(),
            "un profil qui possède des données ne s'efface pas en silence"
        );
    }

    #[test]
    fn unknown_preferences_are_ignored_and_kept() {
        let store = store();
        let profile = store.insert(&troisieme("Élève")).unwrap();
        for (key, value) in [("today_animation", "galaxie"), ("j_card_size", "geante")] {
            store
                .0
                .execute(
                    "INSERT INTO profile_preferences VALUES (?, ?, ?)",
                    [profile.id.as_str(), key, value],
                )
                .unwrap();
        }
        let read = store.load(&profile.id).unwrap().unwrap();
        assert_eq!(read, profile);
        usecases::update(&store, &read.id, read.version, troisieme("Autre nom")).unwrap();
        let kept: i64 = store
            .0
            .query_row(
                "SELECT count(*) FROM profile_preferences WHERE value IN ('galaxie', 'geante')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(kept, 2);
    }

    #[test]
    fn failed_update_writes_nothing() {
        let store = store();
        let profile = store.insert(&troisieme("Élève")).unwrap();
        store
            .0
            .execute_batch("DROP TABLE profile_program_items")
            .unwrap();
        store
            .0
            .execute_batch(
                "CREATE TABLE profile_program_items(profile_id, revision, position,
                 label CHECK(label <> 'Panne'))",
            )
            .unwrap();
        let details = ProfileDetails {
            program: Some(Program::Other {
                course: "BTS".into(),
                year: None,
                modules: vec!["Panne".into()],
            }),
            ..troisieme("Nouveau nom")
        };
        assert!(
            store
                .update(&profile.id, profile.version, &details)
                .is_err()
        );
        assert_eq!(store.load(&profile.id).unwrap(), Some(profile));
    }

    #[test]
    fn profile_from_the_first_schema_stays_usable() {
        let mut db = Connection::open_in_memory().unwrap();
        migrations::run_first(&mut db, 1).unwrap();
        db.execute_batch(
            "INSERT INTO profiles(id, name, version, created_utc) VALUES ('ancien', 'Ancien', 3, 42)",
        )
        .unwrap();
        let store = Store::prepare(db).unwrap();
        let id = ProfileId::new("ancien");
        let old = store.load(&id).unwrap().unwrap();
        let expected = Profile {
            id: id.clone(),
            version: 3,
            created_utc: 42,
            details: ProfileDetails {
                program: None,
                ..troisieme("Ancien")
            },
        };
        assert_eq!(old, expected);
        assert_eq!(usecases::program_history(&store, &id), Ok(vec![]));

        let renamed = ProfileDetails {
            name: "Renommé".into(),
            ..old.details
        };
        let renamed = usecases::update(&store, &id, old.version, renamed).unwrap();
        let completed = usecases::update(&store, &id, renamed.version, troisieme("Renommé"));
        assert!(completed.unwrap().details.program.is_some());
    }

    #[test]
    fn unreadable_profile_does_not_block_the_others() {
        let store = store();
        let a = store.insert(&troisieme("A")).unwrap();
        for damage in [
            "UPDATE profiles SET time_zone = 'Mars/Olympus' WHERE id = ?",
            "UPDATE profile_programs SET kind = 'futur' WHERE profile_id = ?",
        ] {
            let b = store.insert(&troisieme("B")).unwrap();
            usecases::switch(&store, &b.id).unwrap();
            store.0.execute(damage, [b.id.as_str()]).unwrap();

            assert_eq!(store.active().unwrap(), Some(b.id.clone()));
            assert!(matches!(store.load(&b.id), Err(StoreError::Unreadable(_))));
            let listed: Vec<ProfileId> = store.list().unwrap().into_iter().map(|p| p.id).collect();
            assert!(listed.contains(&a.id) && listed.contains(&b.id));
            assert_eq!(usecases::switch(&store, &a.id).unwrap(), a);
            // Un profil illisible ne remplace pas le profil actif.
            assert!(usecases::switch(&store, &b.id).is_err());
            assert_eq!(store.active().unwrap(), Some(a.id.clone()));
        }
    }
}
