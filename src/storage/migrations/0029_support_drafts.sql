-- Supports assistés (#32) : passages choisis par l'élève et suggestions à valider. Tout
-- reste sur l'appareil, hors de toute sauvegarde.
CREATE TABLE support_drafts (
    id TEXT PRIMARY KEY NOT NULL DEFAULT (lower(hex(randomblob(16)))),
    profile_id TEXT NOT NULL,
    course_id TEXT NOT NULL,
    version INTEGER NOT NULL DEFAULT 1 CHECK(version > 0),
    created_utc INTEGER NOT NULL,
    updated_utc INTEGER NOT NULL,
    -- Formats demandés, notions choisies, et ce que la dernière réponse a vu écarter.
    -- En JSON.
    formats TEXT NOT NULL,
    notions TEXT NOT NULL,
    dropped TEXT NOT NULL DEFAULT '[]',
    UNIQUE (profile_id, id),
    FOREIGN KEY (profile_id, course_id) REFERENCES courses(profile_id, id) ON DELETE CASCADE
);
CREATE INDEX support_drafts_course ON support_drafts(profile_id, course_id);

CREATE TABLE support_draft_excerpts (
    profile_id TEXT NOT NULL,
    draft_id TEXT NOT NULL,
    position INTEGER NOT NULL CHECK(position >= 0),
    -- Absent : le passage vient du résumé du cours.
    document_id TEXT,
    text TEXT NOT NULL,
    PRIMARY KEY (profile_id, draft_id, position),
    FOREIGN KEY (profile_id, draft_id) REFERENCES support_drafts(profile_id, id)
        ON DELETE CASCADE,
    FOREIGN KEY (profile_id, document_id) REFERENCES documents(profile_id, id) ON DELETE CASCADE
);
CREATE INDEX support_draft_excerpts_document
    ON support_draft_excerpts(profile_id, document_id);

CREATE TABLE support_draft_items (
    id TEXT PRIMARY KEY NOT NULL DEFAULT (lower(hex(randomblob(16)))),
    profile_id TEXT NOT NULL,
    draft_id TEXT NOT NULL,
    position INTEGER NOT NULL CHECK(position >= 0),
    -- Passage dont elle vient, et ce qu'elle en cite.
    excerpt INTEGER NOT NULL,
    quote TEXT NOT NULL,
    -- Simple trace : une notion disparue laisse la suggestion au cours.
    notion_id TEXT,
    -- En JSON.
    content TEXT NOT NULL,
    edited INTEGER NOT NULL DEFAULT 0 CHECK(edited IN (0, 1)),
    -- Support créé. Simple trace, qui survit à sa suppression : une seconde validation ne
    -- le recrée pas.
    support_id TEXT,
    UNIQUE (profile_id, draft_id, position),
    FOREIGN KEY (profile_id, draft_id, excerpt)
        REFERENCES support_draft_excerpts(profile_id, draft_id, position) ON DELETE CASCADE
);

-- Un document supprimé emporte tout brouillon qui en cite un passage.
CREATE TRIGGER support_draft_source_lost AFTER DELETE ON support_draft_excerpts
BEGIN
    DELETE FROM support_drafts WHERE profile_id = OLD.profile_id AND id = OLD.draft_id;
END;

-- Une analyse porte aussi sur un brouillon de supports. SQLite ne sait pas changer une
-- contrainte : la table de la 0028 est refaite, à l'identique pour le reste. Celle qui en
-- dépend l'est avec elle, sinon ses lignes partiraient aussi.
CREATE TABLE extractions_next (
    profile_id TEXT NOT NULL,
    request_key TEXT NOT NULL,
    document_id TEXT,
    mock_id TEXT,
    draft_id TEXT,
    purpose TEXT NOT NULL,
    analyst TEXT NOT NULL,
    notice INTEGER NOT NULL,
    -- SHA-256 de ce que l'élève a vu et accepté.
    digest TEXT NOT NULL,
    consented_utc INTEGER NOT NULL,
    state TEXT NOT NULL DEFAULT 'queued'
        CHECK(state IN ('queued', 'sending', 'waiting', 'done', 'failed', 'cancelled')),
    cause TEXT,
    reference TEXT,
    attempts INTEGER NOT NULL DEFAULT 0,
    next_utc INTEGER NOT NULL,
    CHECK((document_id IS NOT NULL) + (mock_id IS NOT NULL) + (draft_id IS NOT NULL) = 1),
    CHECK((state = 'failed') = (cause IS NOT NULL)),
    PRIMARY KEY (profile_id, request_key),
    FOREIGN KEY (profile_id, document_id) REFERENCES documents(profile_id, id) ON DELETE CASCADE,
    FOREIGN KEY (profile_id, mock_id) REFERENCES mock_exams(profile_id, id) ON DELETE CASCADE,
    FOREIGN KEY (profile_id, draft_id) REFERENCES support_drafts(profile_id, id)
        ON DELETE CASCADE
);
-- L'ordre des tâches est celui des rowid.
INSERT INTO extractions_next(rowid, profile_id, request_key, document_id, mock_id, purpose,
    analyst, notice, digest, consented_utc, state, cause, reference, attempts, next_utc)
SELECT rowid, profile_id, request_key, document_id, mock_id, purpose, analyst,
    notice, digest, consented_utc, state, cause, reference, attempts, next_utc
FROM extractions;

CREATE TABLE extraction_copies_next (
    profile_id TEXT NOT NULL,
    request_key TEXT NOT NULL,
    copy_key TEXT NOT NULL,
    document_version INTEGER NOT NULL,
    text_version INTEGER NOT NULL,
    -- Identifiants des notions envoyées, dans l'ordre, en JSON.
    notions TEXT NOT NULL,
    PRIMARY KEY (profile_id, request_key),
    FOREIGN KEY (profile_id, request_key) REFERENCES extractions_next(profile_id, request_key)
        ON DELETE CASCADE
);
INSERT INTO extraction_copies_next(profile_id, request_key, copy_key, document_version,
    text_version, notions)
SELECT profile_id, request_key, copy_key, document_version, text_version, notions
FROM extraction_copies;

DROP TABLE extraction_copies;
DROP TABLE extractions;
ALTER TABLE extractions_next RENAME TO extractions;
ALTER TABLE extraction_copies_next RENAME TO extraction_copies;

CREATE UNIQUE INDEX extractions_running ON extractions(profile_id, document_id, purpose)
    WHERE state IN ('queued', 'sending', 'waiting') AND document_id IS NOT NULL;
CREATE UNIQUE INDEX extractions_drafting ON extractions(profile_id, draft_id, purpose)
    WHERE state IN ('queued', 'sending', 'waiting') AND draft_id IS NOT NULL;
CREATE UNIQUE INDEX extractions_composing ON extractions(profile_id, mock_id, purpose)
    WHERE state IN ('queued', 'sending', 'waiting') AND mock_id IS NOT NULL;

-- Partis avec l'ancienne table. Une tâche emportée par cascade, avec sa matière, son
-- brouillon ou son document, laisse à effacer ce que le fournisseur a peut-être reçu. Un
-- envoi commencé peut encore arriver : son effacement attend la fin de son délai, 5 minutes
-- au plus.
CREATE TRIGGER extraction_lost BEFORE DELETE ON extractions
WHEN old.state IN ('sending', 'waiting')
BEGIN
    INSERT INTO extraction_erasures(profile_id, request_key, analyst, reference, since_utc,
        next_utc)
    VALUES (old.profile_id, old.request_key, old.analyst, old.reference, unixepoch(),
        iif(old.state = 'sending', min(max(unixepoch(), old.next_utc), unixepoch() + 300), 0))
    ON CONFLICT DO NOTHING;
END;
