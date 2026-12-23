-- Préférences de rappel. Une ligne absente vaut un rappel désactivé.
CREATE TABLE reminder_settings (
    profile_id TEXT NOT NULL REFERENCES profiles(id),
    kind TEXT NOT NULL CHECK(kind IN ('reviews', 'exams', 'reorganisation')),
    enabled INTEGER NOT NULL CHECK(enabled IN (0, 1)),
    -- Heure choisie, en minutes depuis minuit dans le fuseau du profil.
    minute INTEGER NOT NULL CHECK(minute BETWEEN 0 AND 1439),
    PRIMARY KEY (profile_id, kind)
) WITHOUT ROWID;
