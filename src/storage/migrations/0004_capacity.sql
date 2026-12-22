-- Une ligne dès le premier enregistrement des plafonds d'un profil.
CREATE TABLE capacity_versions (
    profile_id TEXT PRIMARY KEY NOT NULL REFERENCES profiles(id),
    version INTEGER NOT NULL CHECK(version > 0)
) WITHOUT ROWID;

-- Du lundi (1) au dimanche (7). Un jour sans ligne n'a pas de plafond.
CREATE TABLE weekly_limits (
    profile_id TEXT NOT NULL REFERENCES profiles(id),
    weekday INTEGER NOT NULL CHECK(weekday BETWEEN 1 AND 7),
    revisions INTEGER NOT NULL
        CHECK(typeof(revisions) = 'integer' AND revisions BETWEEN 0 AND 4294967295),
    PRIMARY KEY (profile_id, weekday)
) WITHOUT ROWID;

-- Congés et indisponibilités, au format AAAA-MM-JJ.
CREATE TABLE leave_days (
    profile_id TEXT NOT NULL REFERENCES profiles(id),
    day TEXT NOT NULL CHECK(date(day) IS day),
    PRIMARY KEY (profile_id, day)
) WITHOUT ROWID;
