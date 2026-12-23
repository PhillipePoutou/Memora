-- Paquet de cartes, dans une matière.
CREATE TABLE decks (
    id TEXT PRIMARY KEY NOT NULL DEFAULT (lower(hex(randomblob(16)))),
    profile_id TEXT NOT NULL,
    subject_id TEXT NOT NULL,
    version INTEGER NOT NULL DEFAULT 1 CHECK(version > 0),
    created_utc INTEGER NOT NULL DEFAULT (unixepoch()),
    name TEXT NOT NULL CHECK(length(trim(name)) > 0),
    UNIQUE (profile_id, id),
    UNIQUE (profile_id, subject_id, id),
    FOREIGN KEY (profile_id, subject_id) REFERENCES subjects(profile_id, id)
);

-- Carte ou fiche. Elle appartient à une matière, pas à un cours : sans aucune
-- liaison, elle reste dans sa bibliothèque.
CREATE TABLE supports (
    id TEXT PRIMARY KEY NOT NULL DEFAULT (lower(hex(randomblob(16)))),
    profile_id TEXT NOT NULL,
    subject_id TEXT NOT NULL,
    deck_id TEXT,
    kind TEXT NOT NULL CHECK(kind IN ('card', 'sheet')),
    -- Numéro de la rédaction courante dans `support_versions`.
    version INTEGER NOT NULL DEFAULT 1 CHECK(version > 0),
    created_utc INTEGER NOT NULL DEFAULT (unixepoch()),
    CHECK(deck_id IS NULL OR kind = 'card'),
    UNIQUE (profile_id, id),
    FOREIGN KEY (profile_id, subject_id) REFERENCES subjects(profile_id, id),
    -- La matière est dans la clé : un paquet ne reçoit que des cartes de la sienne.
    FOREIGN KEY (profile_id, subject_id, deck_id) REFERENCES decks(profile_id, subject_id, id)
);
CREATE INDEX supports_subject ON supports(profile_id, subject_id);
CREATE INDEX supports_deck ON supports(profile_id, subject_id, deck_id);

-- Une rédaction par modification, jamais réécrite. `front` est le recto ou le
-- titre, `back` le verso ou le texte de la fiche.
CREATE TABLE support_versions (
    profile_id TEXT NOT NULL,
    support_id TEXT NOT NULL,
    version INTEGER NOT NULL CHECK(version > 0),
    created_utc INTEGER NOT NULL DEFAULT (unixepoch()),
    front TEXT NOT NULL CHECK(length(trim(front)) > 0),
    back TEXT NOT NULL CHECK(length(trim(back)) > 0),
    PRIMARY KEY (profile_id, support_id, version),
    FOREIGN KEY (profile_id, support_id) REFERENCES supports(profile_id, id) ON DELETE CASCADE
);

-- Liaisons d'un support, chacune avec une seule cible.
CREATE TABLE support_links (
    profile_id TEXT NOT NULL,
    support_id TEXT NOT NULL,
    chapter_id TEXT,
    course_id TEXT,
    notion_id TEXT,
    CHECK((chapter_id IS NOT NULL) + (course_id IS NOT NULL) + (notion_id IS NOT NULL) = 1),
    FOREIGN KEY (profile_id, support_id) REFERENCES supports(profile_id, id) ON DELETE CASCADE,
    FOREIGN KEY (profile_id, chapter_id) REFERENCES chapters(profile_id, id),
    FOREIGN KEY (profile_id, course_id) REFERENCES courses(profile_id, id),
    FOREIGN KEY (profile_id, notion_id) REFERENCES notions(profile_id, id)
);
CREATE INDEX support_links_support ON support_links(profile_id, support_id);
CREATE UNIQUE INDEX support_links_chapter ON support_links(profile_id, chapter_id, support_id)
    WHERE chapter_id IS NOT NULL;
CREATE UNIQUE INDEX support_links_course ON support_links(profile_id, course_id, support_id)
    WHERE course_id IS NOT NULL;
CREATE UNIQUE INDEX support_links_notion ON support_links(profile_id, notion_id, support_id)
    WHERE notion_id IS NOT NULL;
