-- Séance d'un palier. Ouverte, elle ne change rien au cycle : score confirmé et
-- cases sont gardés pour la reprendre. Terminée, elle porte sa clé de requête et
-- la suite décidée, et son résultat est dans `cycle_results`.
CREATE TABLE reviews (
    id TEXT PRIMARY KEY NOT NULL DEFAULT (lower(hex(randomblob(16)))),
    profile_id TEXT NOT NULL,
    cycle_id TEXT NOT NULL,
    -- Version du cycle à l'ouverture : une seule séance par version.
    cycle_version INTEGER NOT NULL CHECK(cycle_version > 0),
    version INTEGER NOT NULL DEFAULT 1 CHECK(version > 0),
    created_utc INTEGER NOT NULL DEFAULT (unixepoch()),
    -- Absent tant que l'élève ne s'est pas évalué.
    score INTEGER CHECK(score IS NULL
        OR (typeof(score) = 'integer' AND score BETWEEN 0 AND 100)),
    request_key TEXT CHECK(length(request_key) > 0),
    reason TEXT CHECK(reason IN (
        'learned', 'forgotten', 'below_threshold', 'recovering', 'passed', 'finished'
    )),
    -- Suite décidée, absente d'un cycle fini.
    next_step INTEGER CHECK(next_step >= 0),
    next_lost INTEGER CHECK(next_lost >= 0),
    next_due TEXT CHECK(next_due IS NULL OR date(next_due) IS next_due),
    CHECK((request_key IS NULL) = (reason IS NULL)),
    CHECK(request_key IS NULL OR score IS NOT NULL),
    CHECK((next_step IS NULL) = (next_due IS NULL)),
    UNIQUE (profile_id, id),
    UNIQUE (profile_id, cycle_id, cycle_version),
    UNIQUE (profile_id, request_key),
    FOREIGN KEY (profile_id, cycle_id) REFERENCES cycles(profile_id, id)
);

-- Instantané de la checklist, pris à la confirmation du score. La difficulté
-- reste portée par la notion.
CREATE TABLE review_items (
    profile_id TEXT NOT NULL,
    review_id TEXT NOT NULL,
    notion_id TEXT NOT NULL,
    position INTEGER NOT NULL CHECK(position >= 0),
    title TEXT NOT NULL CHECK(length(trim(title)) > 0),
    checked INTEGER NOT NULL DEFAULT 0 CHECK(checked IN (0, 1)),
    PRIMARY KEY (profile_id, review_id, notion_id),
    FOREIGN KEY (profile_id, review_id) REFERENCES reviews(profile_id, id) ON DELETE CASCADE,
    FOREIGN KEY (profile_id, notion_id) REFERENCES notions(profile_id, id)
);
CREATE INDEX review_items_notion ON review_items(profile_id, notion_id);
