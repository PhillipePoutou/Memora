-- Préparations acceptées avant un contrôle. Sans palier ni score : aucune n'écrit
-- dans `cycles` ni dans `cycle_results`.
CREATE TABLE preparations (
    id TEXT PRIMARY KEY NOT NULL DEFAULT (lower(hex(randomblob(16)))),
    profile_id TEXT NOT NULL,
    exam_id TEXT NOT NULL,
    chapter_id TEXT NOT NULL,
    created_utc INTEGER NOT NULL DEFAULT (unixepoch()),
    -- Jour accepté, au format AAAA-MM-JJ, puis jour où elle a été faite.
    day TEXT NOT NULL CHECK(date(day) IS day),
    done_day TEXT CHECK(done_day IS NULL OR date(done_day) IS done_day),
    UNIQUE (profile_id, id),
    -- Retirer un contrôle retire ses préparations, jamais les chapitres.
    FOREIGN KEY (profile_id, exam_id) REFERENCES exams(profile_id, id) ON DELETE CASCADE,
    FOREIGN KEY (profile_id, chapter_id) REFERENCES chapters(profile_id, id)
);
CREATE INDEX preparations_exam ON preparations(profile_id, exam_id);
