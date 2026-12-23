-- Documents privés (#28). Les pages sont des images de fiche ordinaires (#48), en
-- base64 dans la base : aucun fichier ni chemin à protéger à part.
CREATE TABLE documents (
    id TEXT PRIMARY KEY NOT NULL DEFAULT (lower(hex(randomblob(16)))),
    profile_id TEXT NOT NULL REFERENCES profiles(id),
    version INTEGER NOT NULL DEFAULT 1 CHECK(version > 0),
    -- Version du dernier changement des pages, de leur ordre ou de leurs zones.
    content_version INTEGER NOT NULL DEFAULT 1 CHECK(content_version > 0),
    created_utc INTEGER NOT NULL DEFAULT (unixepoch()),
    title TEXT CHECK(length(trim(title)) > 0),
    CHECK(content_version <= version),
    UNIQUE (profile_id, id)
);

CREATE TABLE document_pages (
    id TEXT PRIMARY KEY NOT NULL DEFAULT (lower(hex(randomblob(16)))),
    profile_id TEXT NOT NULL,
    document_id TEXT NOT NULL,
    position INTEGER NOT NULL CHECK(position >= 0),
    -- Page redressée, en pixels.
    width INTEGER NOT NULL CHECK(width > 0),
    height INTEGER NOT NULL CHECK(height > 0),
    -- Recadrage et masques, en JSON. La copie masquée se recalcule, elle n'est pas gardée.
    edit TEXT NOT NULL,
    data TEXT NOT NULL CHECK(length(data) > 0),
    UNIQUE (profile_id, document_id, id),
    FOREIGN KEY (profile_id, document_id) REFERENCES documents(profile_id, id) ON DELETE CASCADE
);

-- Texte lu par une analyse, et texte de l'élève : un de chaque au plus.
CREATE TABLE document_texts (
    profile_id TEXT NOT NULL,
    document_id TEXT NOT NULL,
    origin TEXT NOT NULL CHECK(origin IN ('analysis', 'student')),
    version INTEGER NOT NULL CHECK(version > 0),
    -- `content_version` du document lu.
    document_version INTEGER NOT NULL CHECK(document_version > 0),
    created_utc INTEGER NOT NULL DEFAULT (unixepoch()),
    PRIMARY KEY (profile_id, document_id, origin),
    FOREIGN KEY (profile_id, document_id) REFERENCES documents(profile_id, id) ON DELETE CASCADE
);

CREATE TABLE document_passages (
    profile_id TEXT NOT NULL,
    document_id TEXT NOT NULL,
    origin TEXT NOT NULL,
    position INTEGER NOT NULL CHECK(position >= 0),
    page_id TEXT NOT NULL,
    certainty TEXT NOT NULL CHECK(certainty IN ('sure', 'uncertain', 'illegible')),
    text TEXT NOT NULL,
    PRIMARY KEY (profile_id, document_id, origin, position),
    FOREIGN KEY (profile_id, document_id, origin)
        REFERENCES document_texts(profile_id, document_id, origin) ON DELETE CASCADE,
    FOREIGN KEY (profile_id, document_id, page_id)
        REFERENCES document_pages(profile_id, document_id, id) ON DELETE CASCADE
);
CREATE INDEX document_passages_page ON document_passages(profile_id, document_id, page_id);

-- Les trois tables suivantes restent sur l'appareil, hors de toute sauvegarde.

-- Analyse activée pour ce profil. Sans ligne, elle est coupée.
CREATE TABLE extraction_access (
    profile_id TEXT PRIMARY KEY NOT NULL REFERENCES profiles(id),
    -- Propre à chaque activation : couper puis réactiver périme les accords inutilisés.
    grant_key TEXT NOT NULL DEFAULT (lower(hex(randomblob(16)))),
    since_utc INTEGER NOT NULL,
    -- Version du texte d'information accepté.
    notice INTEGER NOT NULL
);

-- Une ligne par accord : la clé est celle de l'aperçu accepté.
CREATE TABLE extractions (
    profile_id TEXT NOT NULL,
    request_key TEXT NOT NULL,
    document_id TEXT NOT NULL,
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
    PRIMARY KEY (profile_id, request_key),
    FOREIGN KEY (profile_id, document_id) REFERENCES documents(profile_id, id) ON DELETE CASCADE
);
CREATE UNIQUE INDEX extractions_running ON extractions(profile_id, document_id, purpose)
    WHERE state IN ('queued', 'sending', 'waiting');

-- Demandes à faire effacer chez le fournisseur. Rien n'y désigne le document.
CREATE TABLE extraction_erasures (
    profile_id TEXT NOT NULL REFERENCES profiles(id),
    request_key TEXT NOT NULL,
    analyst TEXT NOT NULL,
    reference TEXT,
    since_utc INTEGER NOT NULL,
    next_utc INTEGER NOT NULL,
    PRIMARY KEY (profile_id, request_key)
);
