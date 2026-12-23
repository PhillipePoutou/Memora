-- Profil de format par matière, enseignant et année scolaire (#49). Tout reste sur
-- l'appareil, hors de toute sauvegarde.

-- Enseignant et année au moment du choix. Une copie corrigée suit d'abord son évaluation.
-- Ce qui existe déjà prend l'enseignant de la matière et l'année en cours, qui commence le
-- 1er août : sept mois plus tôt, c'est l'année civile de la rentrée.
ALTER TABLE format_examples ADD COLUMN teacher TEXT;
ALTER TABLE format_examples ADD COLUMN school_year INTEGER NOT NULL DEFAULT 0;
UPDATE format_examples SET
    teacher = (SELECT s.teacher FROM subjects s
        WHERE s.profile_id = format_examples.profile_id AND s.id = format_examples.subject_id),
    school_year = CAST(strftime('%Y', 'now', '-7 months') AS INTEGER);

-- Les indications décrivent les contrôles d'un enseignant, une année. Vide : enseignant non
-- renseigné.
CREATE TABLE format_hints_next (
    profile_id TEXT NOT NULL,
    subject_id TEXT NOT NULL,
    teacher TEXT NOT NULL,
    school_year INTEGER NOT NULL,
    -- En JSON.
    content TEXT NOT NULL,
    PRIMARY KEY (profile_id, subject_id, teacher, school_year),
    FOREIGN KEY (profile_id, subject_id) REFERENCES subjects(profile_id, id) ON DELETE CASCADE
);
INSERT INTO format_hints_next(profile_id, subject_id, teacher, school_year, content)
SELECT h.profile_id, h.subject_id, coalesce(s.teacher, ''),
    CAST(strftime('%Y', 'now', '-7 months') AS INTEGER), h.content
FROM format_hints h JOIN subjects s ON s.profile_id = h.profile_id AND s.id = h.subject_id;
DROP TABLE format_hints;
ALTER TABLE format_hints_next RENAME TO format_hints;

-- Documents reconnus comme un sujet de Memora. Ils le restent une fois détachés, ou leur
-- sujet supprimé : jamais un exemple.
CREATE TABLE mock_papers (
    profile_id TEXT NOT NULL,
    document_id TEXT NOT NULL,
    PRIMARY KEY (profile_id, document_id),
    FOREIGN KEY (profile_id, document_id) REFERENCES documents(profile_id, id) ON DELETE CASCADE
);
INSERT INTO mock_papers(profile_id, document_id)
SELECT profile_id, document_id FROM mock_copies;
