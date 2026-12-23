-- Déplacements acceptés ou choisis par l'élève, jamais modifiés. La date en vigueur
-- reste `cycles.due_day` : cette table garde celle qu'elle remplace.
CREATE TABLE review_moves (
    profile_id TEXT NOT NULL,
    cycle_id TEXT NOT NULL,
    -- Version du cycle avant le déplacement, qui en ouvre une nouvelle.
    cycle_version INTEGER NOT NULL CHECK(cycle_version > 0),
    created_utc INTEGER NOT NULL DEFAULT (unixepoch()),
    -- 'manual' : date choisie par l'élève (#18), qu'aucune redistribution ne déplace.
    origin TEXT NOT NULL CHECK(origin IN ('redistribution', 'manual')),
    from_day TEXT NOT NULL CHECK(date(from_day) IS from_day),
    to_day TEXT NOT NULL CHECK(date(to_day) IS to_day),
    CHECK(from_day <> to_day),
    PRIMARY KEY (profile_id, cycle_id, cycle_version),
    FOREIGN KEY (profile_id, cycle_id) REFERENCES cycles(profile_id, id)
);
