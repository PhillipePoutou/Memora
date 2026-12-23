-- Évaluation prévue, et la note reçue quand il y en a une. Notes, barèmes et
-- coefficients sont en centièmes : 1550 vaut 15,5.
CREATE TABLE exams (
    id TEXT PRIMARY KEY NOT NULL DEFAULT (lower(hex(randomblob(16)))),
    profile_id TEXT NOT NULL,
    subject_id TEXT NOT NULL,
    version INTEGER NOT NULL DEFAULT 1 CHECK(version > 0),
    created_utc INTEGER NOT NULL DEFAULT (unixepoch()),
    source TEXT NOT NULL CHECK(source IN ('manual', 'school')),
    kind TEXT NOT NULL CHECK(
        kind IN ('test', 'quiz', 'oral', 'homework', 'mock', 'exam', 'other')
    ),
    -- Date civile AAAA-MM-JJ prévue, qui ne dit pas qu'une note est arrivée.
    day TEXT NOT NULL CHECK(date(day) IS day),
    state TEXT NOT NULL CHECK(state IN ('planned', 'cancelled')),
    teacher TEXT,
    out_of INTEGER CHECK(out_of BETWEEN 1 AND 100000),
    coefficient INTEGER CHECK(coefficient BETWEEN 1 AND 10000),
    -- Absent : rien reçu. Une mention ne porte aucun nombre, pas même zéro.
    outcome TEXT CHECK(outcome IN ('score', 'absent', 'not_graded')),
    score INTEGER,
    CHECK((outcome IS 'score') = (score IS NOT NULL)),
    CHECK(score IS NULL OR (out_of IS NOT NULL AND score BETWEEN 0 AND out_of)),
    CHECK(state = 'planned' OR outcome IS NULL),
    UNIQUE (profile_id, id),
    FOREIGN KEY (profile_id, subject_id) REFERENCES subjects(profile_id, id)
);
CREATE INDEX exams_day ON exams(profile_id, day);

-- Retirer une évaluation retire ses liaisons, jamais les chapitres ni leurs cours.
CREATE TABLE exam_chapters (
    profile_id TEXT NOT NULL,
    exam_id TEXT NOT NULL,
    chapter_id TEXT NOT NULL,
    PRIMARY KEY (profile_id, exam_id, chapter_id),
    FOREIGN KEY (profile_id, exam_id) REFERENCES exams(profile_id, id) ON DELETE CASCADE,
    FOREIGN KEY (profile_id, chapter_id) REFERENCES chapters(profile_id, id)
);
CREATE INDEX exam_chapters_chapter ON exam_chapters(profile_id, chapter_id);
