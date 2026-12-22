ALTER TABLE profiles ADD COLUMN establishment TEXT;
-- Le défaut ne sert qu'aux profils antérieurs à cette migration.
ALTER TABLE profiles ADD COLUMN time_zone TEXT NOT NULL DEFAULT 'Europe/Paris';

-- Une ligne par programme suivi, la plus grande révision étant l'actuelle.
CREATE TABLE profile_programs (
    profile_id TEXT NOT NULL REFERENCES profiles(id),
    revision INTEGER NOT NULL CHECK(revision > 0),
    kind TEXT NOT NULL,
    level TEXT,
    track TEXT,
    course TEXT,
    since_utc INTEGER NOT NULL DEFAULT (unixepoch()),
    PRIMARY KEY (profile_id, revision)
) WITHOUT ROWID;

-- Spécialités ou modules, dans l'ordre saisi.
CREATE TABLE profile_program_items (
    profile_id TEXT NOT NULL,
    revision INTEGER NOT NULL,
    position INTEGER NOT NULL,
    label TEXT NOT NULL,
    PRIMARY KEY (profile_id, revision, position),
    FOREIGN KEY (profile_id, revision) REFERENCES profile_programs(profile_id, revision)
) WITHOUT ROWID;

-- Une clé absente vaut la valeur par défaut, une clé inconnue est ignorée.
CREATE TABLE profile_preferences (
    profile_id TEXT NOT NULL REFERENCES profiles(id),
    key TEXT NOT NULL,
    value TEXT NOT NULL,
    PRIMARY KEY (profile_id, key)
) WITHOUT ROWID;

-- Une seule ligne : le profil ouvert sur cet appareil.
CREATE TABLE active_profile (
    singleton INTEGER PRIMARY KEY CHECK(singleton = 1),
    profile_id TEXT NOT NULL REFERENCES profiles(id)
);
