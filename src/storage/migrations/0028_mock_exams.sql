-- Sujets blancs (#31). Tout reste sur l'appareil, hors de toute sauvegarde.

-- Exemples choisis par l'élève : un document sert à une seule matière. Le format se relit
-- d'eux à chaque fois, chaque observation gardant son document (#49).
CREATE TABLE format_examples (
    profile_id TEXT NOT NULL,
    document_id TEXT NOT NULL,
    subject_id TEXT NOT NULL,
    PRIMARY KEY (profile_id, document_id),
    FOREIGN KEY (profile_id, document_id) REFERENCES documents(profile_id, id) ON DELETE CASCADE,
    FOREIGN KEY (profile_id, subject_id) REFERENCES subjects(profile_id, id) ON DELETE CASCADE
);
CREATE INDEX format_examples_subject ON format_examples(profile_id, subject_id);

-- Ce que l'élève dit des contrôles de son professeur : des choix et des nombres, en JSON.
CREATE TABLE format_hints (
    profile_id TEXT NOT NULL,
    subject_id TEXT NOT NULL,
    content TEXT NOT NULL,
    PRIMARY KEY (profile_id, subject_id),
    FOREIGN KEY (profile_id, subject_id) REFERENCES subjects(profile_id, id) ON DELETE CASCADE
);

CREATE TABLE mock_exams (
    id TEXT PRIMARY KEY NOT NULL DEFAULT (lower(hex(randomblob(16)))),
    profile_id TEXT NOT NULL REFERENCES profiles(id),
    subject_id TEXT NOT NULL,
    created_utc INTEGER NOT NULL,
    -- Commande figée, en JSON.
    plan TEXT NOT NULL,
    -- Questions en JSON. Absentes tant que rien n'est composé, puis jamais changées.
    questions TEXT,
    UNIQUE (profile_id, id),
    FOREIGN KEY (profile_id, subject_id) REFERENCES subjects(profile_id, id) ON DELETE CASCADE
);
CREATE INDEX mock_exams_subject ON mock_exams(profile_id, subject_id);

-- Exemples à joindre à la demande.
CREATE TABLE mock_sources (
    profile_id TEXT NOT NULL,
    mock_id TEXT NOT NULL,
    document_id TEXT NOT NULL,
    PRIMARY KEY (profile_id, mock_id, document_id),
    FOREIGN KEY (profile_id, mock_id) REFERENCES mock_exams(profile_id, id) ON DELETE CASCADE,
    FOREIGN KEY (profile_id, document_id) REFERENCES documents(profile_id, id) ON DELETE CASCADE
);
CREATE INDEX mock_sources_document ON mock_sources(profile_id, document_id);

-- Photo d'un sujet rempli. Rien ne la relie à une évaluation ni à une note.
CREATE TABLE mock_copies (
    profile_id TEXT NOT NULL,
    document_id TEXT NOT NULL,
    mock_id TEXT NOT NULL,
    -- Propre à chaque rattachement : un ancien écran ne corrige pas le suivant.
    copy_key TEXT NOT NULL DEFAULT (lower(hex(randomblob(16)))),
    PRIMARY KEY (profile_id, document_id),
    FOREIGN KEY (profile_id, document_id) REFERENCES documents(profile_id, id) ON DELETE CASCADE,
    FOREIGN KEY (profile_id, mock_id) REFERENCES mock_exams(profile_id, id) ON DELETE CASCADE
);
CREATE INDEX mock_copies_mock ON mock_copies(profile_id, mock_id);

-- Correction par une analyse, et correction de l'élève : une de chaque au plus.
CREATE TABLE mock_gradings (
    profile_id TEXT NOT NULL,
    document_id TEXT NOT NULL,
    origin TEXT NOT NULL CHECK(origin IN ('analysis', 'student')),
    version INTEGER NOT NULL CHECK(version > 0),
    -- `content_version` du document, et version du texte de l'élève s'il était à jour.
    document_version INTEGER NOT NULL CHECK(document_version > 0),
    text_version INTEGER CHECK(text_version > 0),
    -- En JSON.
    content TEXT NOT NULL,
    PRIMARY KEY (profile_id, document_id, origin),
    FOREIGN KEY (profile_id, document_id) REFERENCES mock_copies(profile_id, document_id)
        ON DELETE CASCADE
);

-- Une tâche porte maintenant sur un document ou sur un sujet blanc. SQLite ne sait pas
-- rendre une colonne facultative : la table est refaite, avec ses lignes et leur ordre.
CREATE TABLE extractions_next (
    profile_id TEXT NOT NULL,
    request_key TEXT NOT NULL,
    document_id TEXT,
    mock_id TEXT,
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
    CHECK((state = 'failed') = (cause IS NOT NULL)),
    CHECK((document_id IS NULL) <> (mock_id IS NULL)),
    PRIMARY KEY (profile_id, request_key),
    FOREIGN KEY (profile_id, document_id) REFERENCES documents(profile_id, id) ON DELETE CASCADE,
    FOREIGN KEY (profile_id, mock_id) REFERENCES mock_exams(profile_id, id) ON DELETE CASCADE
);
INSERT INTO extractions_next(rowid, profile_id, request_key, document_id, purpose, analyst,
    notice, digest, consented_utc, state, cause, reference, attempts, next_utc)
SELECT rowid, profile_id, request_key, document_id, purpose, analyst, notice, digest,
    consented_utc, state, cause, reference, attempts, next_utc FROM extractions;
-- Retirer l'ancienne table emporte par cascade ce qui la cite.
CREATE TABLE extraction_copies_kept AS SELECT * FROM extraction_copies;
DROP TABLE extractions;
ALTER TABLE extractions_next RENAME TO extractions;
INSERT INTO extraction_copies(profile_id, request_key, copy_key, document_version, text_version,
    notions)
SELECT profile_id, request_key, copy_key, document_version, text_version, notions
FROM extraction_copies_kept;
DROP TABLE extraction_copies_kept;

CREATE UNIQUE INDEX extractions_running ON extractions(profile_id, document_id, purpose)
    WHERE state IN ('queued', 'sending', 'waiting') AND document_id IS NOT NULL;
CREATE UNIQUE INDEX extractions_composing ON extractions(profile_id, mock_id, purpose)
    WHERE state IN ('queued', 'sending', 'waiting') AND mock_id IS NOT NULL;

-- Une tâche emportée par cascade, avec sa matière par exemple, laisse à effacer ce que le
-- fournisseur a peut-être reçu. Un envoi commencé peut encore arriver : son effacement
-- attend la fin de son délai, 5 minutes au plus.
CREATE TRIGGER extraction_lost BEFORE DELETE ON extractions
WHEN old.state IN ('sending', 'waiting')
BEGIN
    INSERT INTO extraction_erasures(profile_id, request_key, analyst, reference, since_utc,
        next_utc)
    VALUES (old.profile_id, old.request_key, old.analyst, old.reference, unixepoch(),
        iif(old.state = 'sending', min(max(unixepoch(), old.next_utc), unixepoch() + 300), 0))
    ON CONFLICT DO NOTHING;
END;
