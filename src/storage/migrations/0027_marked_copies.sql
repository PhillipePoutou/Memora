-- Copies corrigées (#30). Tout reste sur l'appareil, hors de toute sauvegarde.

-- Document rattaché à une évaluation, une seule à la fois.
CREATE TABLE copies (
    profile_id TEXT NOT NULL,
    document_id TEXT NOT NULL,
    exam_id TEXT NOT NULL,
    -- Propre à chaque rattachement : un ancien écran ne corrige pas le suivant.
    copy_key TEXT NOT NULL DEFAULT (lower(hex(randomblob(16)))),
    PRIMARY KEY (profile_id, document_id),
    FOREIGN KEY (profile_id, document_id) REFERENCES documents(profile_id, id) ON DELETE CASCADE,
    FOREIGN KEY (profile_id, exam_id) REFERENCES exams(profile_id, id) ON DELETE CASCADE
);
CREATE INDEX copies_exam ON copies(profile_id, exam_id);

-- Questions lues par une analyse, et questions de l'élève : une liste de chaque au plus.
CREATE TABLE copy_questions (
    profile_id TEXT NOT NULL,
    document_id TEXT NOT NULL,
    origin TEXT NOT NULL CHECK(origin IN ('analysis', 'student')),
    version INTEGER NOT NULL CHECK(version > 0),
    -- `content_version` du document, et version du texte de l'élève s'il était à jour.
    document_version INTEGER NOT NULL CHECK(document_version > 0),
    text_version INTEGER CHECK(text_version > 0),
    -- Pour l'élève : version des questions de l'analyse qu'il avait sous les yeux.
    analysis_version INTEGER NOT NULL DEFAULT 0 CHECK(analysis_version >= 0),
    -- En JSON.
    content TEXT NOT NULL,
    PRIMARY KEY (profile_id, document_id, origin),
    FOREIGN KEY (profile_id, document_id) REFERENCES copies(profile_id, document_id)
        ON DELETE CASCADE
);

-- Réponse de l'élève à une proposition. Elle survit au détachement de la copie : la même
-- copie, ou la même évaluation, n'avance jamais deux fois le même cycle. `exam_id` est
-- une simple trace, sans clé étrangère : l'évaluation peut être supprimée. Un cycle
-- supprimé emporte la réponse ; réuni à un autre par la synchronisation, il la lui laisse.
CREATE TABLE copy_decisions (
    profile_id TEXT NOT NULL,
    document_id TEXT NOT NULL,
    cycle_id TEXT NOT NULL,
    exam_id TEXT NOT NULL,
    -- Dates quittée et choisie. Absentes : refus.
    from_day TEXT CHECK(date(from_day) IS from_day),
    to_day TEXT CHECK(date(to_day) IS to_day),
    CHECK((from_day IS NULL) = (to_day IS NULL)),
    PRIMARY KEY (profile_id, document_id, cycle_id),
    FOREIGN KEY (profile_id, document_id) REFERENCES documents(profile_id, id) ON DELETE CASCADE,
    FOREIGN KEY (profile_id, cycle_id) REFERENCES cycles(profile_id, id) ON DELETE CASCADE
);
CREATE INDEX copy_decisions_cycle ON copy_decisions(profile_id, cycle_id);

-- Ce que désigne la réponse attendue d'une analyse de copie.
CREATE TABLE extraction_copies (
    profile_id TEXT NOT NULL,
    request_key TEXT NOT NULL,
    copy_key TEXT NOT NULL,
    document_version INTEGER NOT NULL,
    text_version INTEGER NOT NULL,
    -- Identifiants des notions envoyées, dans l'ordre, en JSON.
    notions TEXT NOT NULL,
    PRIMARY KEY (profile_id, request_key),
    FOREIGN KEY (profile_id, request_key) REFERENCES extractions(profile_id, request_key)
        ON DELETE CASCADE
);

-- Texte dont vient un brouillon de cours (#29), pour signaler qu'il a été réécrit.
-- Absent : brouillon d'avant cette colonne.
ALTER TABLE course_drafts ADD COLUMN text_stamp TEXT;
