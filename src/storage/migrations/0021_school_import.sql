-- Import scolaire (#27). Aucun secret, aucune adresse : `schools.id` est une
-- référence locale. Les correspondances restent après une déconnexion, pour qu'une
-- reconnexion ne crée pas de doublon.
CREATE TABLE schools (
    id TEXT PRIMARY KEY NOT NULL DEFAULT (lower(hex(randomblob(16)))),
    profile_id TEXT NOT NULL REFERENCES profiles(id),
    created_utc INTEGER NOT NULL DEFAULT (unixepoch()),
    source TEXT NOT NULL CHECK(source IN ('pronote')),
    last_success_utc INTEGER,
    -- État de cet appareil, hors de la sauvegarde.
    consent_utc INTEGER,
    connected INTEGER NOT NULL DEFAULT 0 CHECK(connected IN (0, 1)),
    -- Aucun essai avant cet instant.
    retry_utc INTEGER,
    CHECK(connected = 0 OR consent_utc IS NOT NULL),
    UNIQUE (profile_id, id)
);
CREATE UNIQUE INDEX schools_connected ON schools(profile_id) WHERE connected = 1;

-- `remote` est l'identifiant distant. Matière absente : l'élève l'a écartée.
CREATE TABLE school_subjects (
    profile_id TEXT NOT NULL,
    school_id TEXT NOT NULL,
    remote TEXT NOT NULL,
    subject_id TEXT,
    PRIMARY KEY (profile_id, school_id, remote),
    FOREIGN KEY (profile_id, school_id) REFERENCES schools(profile_id, id),
    FOREIGN KEY (profile_id, subject_id) REFERENCES subjects(profile_id, id)
);

-- Dernières valeurs reçues : une valeur locale différente est une correction de
-- l'élève. Créneau absent : l'élève l'a retiré.
CREATE TABLE school_lessons (
    profile_id TEXT NOT NULL,
    school_id TEXT NOT NULL,
    remote TEXT NOT NULL,
    subject_id TEXT NOT NULL,
    slot_id TEXT,
    day TEXT NOT NULL CHECK(date(day) IS day),
    start_minute INTEGER NOT NULL CHECK(start_minute BETWEEN 0 AND 1439),
    end_minute INTEGER NOT NULL CHECK(end_minute BETWEEN 0 AND 1439),
    place TEXT,
    cancelled INTEGER NOT NULL CHECK(cancelled IN (0, 1)),
    -- Cours annulé : 1 si l'import a posé l'annulation sur le créneau, 0 si l'élève
    -- avait déjà changé ce jour. L'import ne lève que la sienne.
    imposed INTEGER CHECK(imposed IN (0, 1)),
    CHECK(start_minute < end_minute),
    PRIMARY KEY (profile_id, school_id, remote),
    FOREIGN KEY (profile_id, school_id) REFERENCES schools(profile_id, id),
    FOREIGN KEY (profile_id, subject_id) REFERENCES subjects(profile_id, id),
    FOREIGN KEY (profile_id, slot_id) REFERENCES timetable_slots(profile_id, id)
);
CREATE INDEX school_lessons_slot ON school_lessons(profile_id, slot_id, day);
CREATE INDEX school_lessons_day ON school_lessons(profile_id, school_id, day);

-- Réponse de l'élève pour un créneau saisi que des cours lus chevauchent.
CREATE TABLE school_slots (
    profile_id TEXT NOT NULL,
    school_id TEXT NOT NULL,
    slot_id TEXT NOT NULL,
    followed INTEGER NOT NULL CHECK(followed IN (0, 1)),
    PRIMARY KEY (profile_id, school_id, slot_id),
    FOREIGN KEY (profile_id, school_id) REFERENCES schools(profile_id, id),
    FOREIGN KEY (profile_id, slot_id) REFERENCES timetable_slots(profile_id, id)
        ON DELETE CASCADE
);

-- Dernières valeurs reçues. Évaluation absente : l'élève l'a retirée ou écartée.
-- `remote` est absent quand une autre note du même jour a pris cet identifiant.
CREATE TABLE school_grades (
    profile_id TEXT NOT NULL,
    school_id TEXT NOT NULL,
    remote TEXT,
    subject_id TEXT NOT NULL,
    exam_id TEXT,
    day TEXT NOT NULL CHECK(date(day) IS day),
    out_of INTEGER CHECK(out_of BETWEEN 1 AND 100000),
    coefficient INTEGER CHECK(coefficient BETWEEN 1 AND 10000),
    outcome TEXT NOT NULL CHECK(outcome IN ('score', 'absent', 'not_graded')),
    score INTEGER,
    CHECK((outcome IS 'score') = (score IS NOT NULL)),
    CHECK(score IS NULL OR (out_of IS NOT NULL AND score BETWEEN 0 AND out_of)),
    UNIQUE (profile_id, school_id, remote),
    UNIQUE (profile_id, school_id, exam_id),
    FOREIGN KEY (profile_id, school_id) REFERENCES schools(profile_id, id),
    FOREIGN KEY (profile_id, subject_id) REFERENCES subjects(profile_id, id),
    FOREIGN KEY (profile_id, exam_id) REFERENCES exams(profile_id, id)
);
CREATE INDEX school_grades_day ON school_grades(profile_id, school_id, subject_id, day);
CREATE INDEX school_grades_exam ON school_grades(profile_id, exam_id);

-- Un objet retiré par l'élève ne revient pas au prochain import : sa correspondance
-- reste, sans lui.
CREATE TRIGGER school_exam_removed BEFORE DELETE ON exams BEGIN
    UPDATE school_grades SET exam_id = NULL
    WHERE profile_id = OLD.profile_id AND exam_id = OLD.id;
END;
CREATE TRIGGER school_slot_removed BEFORE DELETE ON timetable_slots BEGIN
    UPDATE school_lessons SET slot_id = NULL
    WHERE profile_id = OLD.profile_id AND slot_id = OLD.id;
END;
