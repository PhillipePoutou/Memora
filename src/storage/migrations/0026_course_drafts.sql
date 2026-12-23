-- Brouillons de cours tirés d'un document (#29) : un par document au plus. Ils restent
-- sur l'appareil, hors de toute sauvegarde, et partent avec le document.
CREATE TABLE course_drafts (
    profile_id TEXT NOT NULL,
    document_id TEXT NOT NULL,
    -- Clé « Nouveau J » : présente dans course_requests, le cours est créé.
    request_key TEXT NOT NULL CHECK(length(request_key) > 0),
    version INTEGER NOT NULL DEFAULT 1 CHECK(version > 0),
    updated_utc INTEGER NOT NULL,
    -- `content_version` du document lu.
    document_version INTEGER NOT NULL CHECK(document_version > 0),
    -- Champs corrigés par l'élève, et passages douteux, en JSON.
    content TEXT NOT NULL,
    PRIMARY KEY (profile_id, document_id),
    FOREIGN KEY (profile_id, document_id) REFERENCES documents(profile_id, id) ON DELETE CASCADE
);
