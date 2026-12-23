-- Emploi du temps scolaire, distinct des cours à réviser et des cycles.

-- « La semaine de ce lundi est une semaine A (ou B). » Chaque repère vaut jusqu'au
-- suivant.
CREATE TABLE week_references (
    profile_id TEXT NOT NULL REFERENCES profiles(id),
    monday TEXT NOT NULL CHECK(date(monday) IS monday AND strftime('%w', monday) = '1'),
    letter TEXT NOT NULL CHECK(letter IN ('a', 'b')),
    PRIMARY KEY (profile_id, monday)
);

-- Créneau hebdomadaire. Heures en minutes depuis minuit à l'horloge du profil.
CREATE TABLE timetable_slots (
    id TEXT PRIMARY KEY NOT NULL DEFAULT (lower(hex(randomblob(16)))),
    profile_id TEXT NOT NULL,
    subject_id TEXT NOT NULL,
    version INTEGER NOT NULL DEFAULT 1 CHECK(version > 0),
    created_utc INTEGER NOT NULL DEFAULT (unixepoch()),
    source TEXT NOT NULL CHECK(source IN ('manual', 'school')),
    -- De 1 (lundi) à 7 (dimanche).
    weekday INTEGER NOT NULL CHECK(weekday BETWEEN 1 AND 7),
    start_minute INTEGER NOT NULL CHECK(start_minute BETWEEN 0 AND 1439),
    end_minute INTEGER NOT NULL CHECK(end_minute BETWEEN 0 AND 1439),
    -- Absent : toutes les semaines.
    week TEXT CHECK(week IN ('a', 'b')),
    first_day TEXT NOT NULL CHECK(date(first_day) IS first_day),
    last_day TEXT CHECK(last_day IS NULL OR date(last_day) IS last_day),
    place TEXT,
    CHECK(start_minute < end_minute),
    CHECK(last_day IS NULL OR last_day >= first_day),
    UNIQUE (profile_id, id),
    FOREIGN KEY (profile_id, subject_id) REFERENCES subjects(profile_id, id)
);

-- Annulation ou déplacement d'une seule date de la récurrence.
CREATE TABLE timetable_exceptions (
    profile_id TEXT NOT NULL,
    slot_id TEXT NOT NULL,
    day TEXT NOT NULL CHECK(date(day) IS day),
    kind TEXT NOT NULL CHECK(kind IN ('cancelled', 'moved')),
    moved_day TEXT CHECK(moved_day IS NULL OR date(moved_day) IS moved_day),
    start_minute INTEGER CHECK(start_minute BETWEEN 0 AND 1439),
    end_minute INTEGER CHECK(end_minute BETWEEN 0 AND 1439),
    place TEXT,
    CHECK((kind = 'moved') = (moved_day IS NOT NULL)),
    CHECK((kind = 'moved') = (start_minute IS NOT NULL)),
    CHECK((kind = 'moved') = (end_minute IS NOT NULL)),
    CHECK(kind = 'moved' OR place IS NULL),
    CHECK(start_minute < end_minute),
    PRIMARY KEY (profile_id, slot_id, day),
    FOREIGN KEY (profile_id, slot_id) REFERENCES timetable_slots(profile_id, id) ON DELETE CASCADE
);
