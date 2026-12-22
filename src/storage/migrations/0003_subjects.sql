-- L'identifiant ne dépend ni du nom ni de la couleur : les futurs cours et cycles
-- s'y rattachent par (profile_id, id).
CREATE TABLE subjects (
    id TEXT PRIMARY KEY NOT NULL DEFAULT (lower(hex(randomblob(16)))),
    profile_id TEXT NOT NULL REFERENCES profiles(id),
    version INTEGER NOT NULL DEFAULT 1 CHECK(version > 0),
    created_utc INTEGER NOT NULL DEFAULT (unixepoch()),
    name TEXT NOT NULL CHECK(length(trim(name)) > 0),
    color TEXT NOT NULL CHECK(
        color GLOB '#[0-9A-F][0-9A-F][0-9A-F][0-9A-F][0-9A-F][0-9A-F]'
    ),
    icon TEXT NOT NULL CHECK(length(icon) > 0),
    teacher TEXT,
    -- En centièmes : 150 vaut 1,5.
    coefficient INTEGER NOT NULL CHECK(coefficient BETWEEN 1 AND 10000),
    -- Difficulté ressentie, absente tant que l'élève ne l'a pas donnée.
    difficulty INTEGER CHECK(difficulty BETWEEN 1 AND 5),
    UNIQUE (profile_id, id)
);
