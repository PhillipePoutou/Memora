-- Position d'un cycle dans les paliers. `step` et `lost_step` sont des jours
-- nominaux (3 pour J3) de la version `rule_version` des règles.
ALTER TABLE cycles ADD COLUMN rule_version INTEGER NOT NULL DEFAULT 1 CHECK(rule_version > 0);
ALTER TABLE cycles ADD COLUMN step INTEGER NOT NULL DEFAULT 0 CHECK(step >= 0);
-- Palier perdu après un zéro, à reconquérir.
ALTER TABLE cycles ADD COLUMN lost_step INTEGER CHECK(lost_step IS NULL OR lost_step >= step);
-- Prochaine révision, date civile du profil. Absente d'un cycle archivé.
ALTER TABLE cycles ADD COLUMN due_day TEXT CHECK(due_day IS NULL OR date(due_day) IS due_day);
-- Rien n'a encore été révisé : les cycles ouverts attendent leur J0.
UPDATE cycles SET due_day = start_day WHERE state = 'active';

-- Un résultat par séance, jamais modifié. Le seuil est celui appliqué ce jour-là.
CREATE TABLE cycle_results (
    id TEXT PRIMARY KEY NOT NULL DEFAULT (lower(hex(randomblob(16)))),
    profile_id TEXT NOT NULL,
    cycle_id TEXT NOT NULL,
    -- Version du cycle au moment de la séance : une seule séance par version.
    cycle_version INTEGER NOT NULL CHECK(cycle_version > 0),
    created_utc INTEGER NOT NULL DEFAULT (unixepoch()),
    day TEXT NOT NULL CHECK(date(day) IS day),
    rule_version INTEGER NOT NULL CHECK(rule_version > 0),
    step INTEGER NOT NULL CHECK(step >= 0),
    threshold INTEGER NOT NULL CHECK(typeof(threshold) = 'integer' AND threshold BETWEEN 0 AND 100),
    score INTEGER NOT NULL CHECK(typeof(score) = 'integer' AND score BETWEEN 0 AND 100),
    UNIQUE (profile_id, id),
    UNIQUE (profile_id, cycle_id, cycle_version),
    FOREIGN KEY (profile_id, cycle_id) REFERENCES cycles(profile_id, id)
);
