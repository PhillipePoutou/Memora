-- Synchronisation facultative d'un profil rattaché (#44). Ni jeton, ni adresse, ni nom
-- de fichier. Oublier le rattachement efface tout ceci.
CREATE TABLE sync_profiles (
    profile_id TEXT PRIMARY KEY NOT NULL REFERENCES account_links(profile_id) ON DELETE CASCADE,
    -- Accords donnés sur cet appareil : les J, et à part les copies.
    reviews INTEGER NOT NULL DEFAULT 0 CHECK(reviews IN (0, 1)),
    documents INTEGER NOT NULL DEFAULT 0 CHECK(documents IN (0, 1)),
    -- Version du texte accepté, puis 1 quand le service a reçu l'accord.
    reviews_text TEXT,
    documents_text TEXT,
    reviews_told INTEGER NOT NULL DEFAULT 0 CHECK(reviews_told IN (0, 1)),
    documents_told INTEGER NOT NULL DEFAULT 0 CHECK(documents_told IN (0, 1)),
    -- Retraits que le service n'a pas encore reçus.
    reviews_stop TEXT CHECK(reviews_stop IN ('keep', 'erase')),
    documents_stop INTEGER NOT NULL DEFAULT 0 CHECK(documents_stop IN (0, 1)),
    -- Où reprendre la lecture du service.
    epoch TEXT,
    cursor INTEGER NOT NULL DEFAULT 0 CHECK(cursor >= 0),
    -- 1 : lecture entière en cours. 2 : elle suit une trop longue absence.
    relisting INTEGER NOT NULL DEFAULT 1 CHECK(relisting IN (0, 1, 2)),
    -- 1 seulement dans la transaction qui range des données reçues : elles ne sont pas
    -- des changements de cet appareil.
    applying INTEGER NOT NULL DEFAULT 0 CHECK(applying IN (0, 1))
) WITHOUT ROWID;

-- Dernier état commun avec le service : sa révision, et le contenu pour fusionner.
CREATE TABLE sync_objects (
    profile_id TEXT NOT NULL REFERENCES sync_profiles(profile_id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    object_id TEXT NOT NULL,
    revision INTEGER NOT NULL CHECK(revision >= 0),
    -- Révision connue avant une relecture entière, 0 une fois l'objet relu.
    prior INTEGER NOT NULL DEFAULT 0 CHECK(prior >= 0),
    -- Absent d'une image, qui ne change jamais, et d'un objet supprimé.
    base TEXT,
    deleted INTEGER NOT NULL DEFAULT 0 CHECK(deleted IN (0, 1)),
    seen INTEGER NOT NULL DEFAULT 1 CHECK(seen IN (0, 1)),
    PRIMARY KEY (profile_id, kind, object_id)
);

-- Journal : objets changés ici depuis, notés dans la transaction qui les change.
CREATE TABLE sync_changes (
    profile_id TEXT NOT NULL REFERENCES sync_profiles(profile_id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    object_id TEXT NOT NULL,
    -- 1 : disparu du service pendant une longue absence, l'élève doit choisir.
    held INTEGER NOT NULL DEFAULT 0 CHECK(held IN (0, 1)),
    PRIMARY KEY (profile_id, kind, object_id)
);

-- Journal : opérations prêtes, gardées à l'identique jusqu'à la réponse du service.
CREATE TABLE sync_operations (
    number INTEGER PRIMARY KEY,
    profile_id TEXT NOT NULL REFERENCES sync_profiles(profile_id) ON DELETE CASCADE,
    op_key TEXT NOT NULL UNIQUE,
    kind TEXT NOT NULL,
    object_id TEXT NOT NULL,
    base_revision INTEGER NOT NULL CHECK(base_revision >= 0),
    -- Absent : suppression.
    content TEXT,
    UNIQUE (profile_id, kind, object_id)
);

-- Objets reçus, pas encore rangés.
CREATE TABLE sync_inbox (
    profile_id TEXT NOT NULL REFERENCES sync_profiles(profile_id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    object_id TEXT NOT NULL,
    revision INTEGER NOT NULL CHECK(revision >= 0),
    content TEXT,
    PRIMARY KEY (profile_id, kind, object_id)
);

-- Autres suites d'un cycle terminé différemment sur deux appareils, gardées en entier
-- jusqu'au choix de l'élève. La suite en vigueur est dans les tables habituelles.
CREATE TABLE cycle_disputes (
    -- Identifiant du dernier résultat de cette suite.
    id TEXT NOT NULL,
    profile_id TEXT NOT NULL,
    cycle_id TEXT NOT NULL,
    content TEXT NOT NULL CHECK(length(content) > 0),
    PRIMARY KEY (profile_id, cycle_id, id),
    FOREIGN KEY (profile_id, cycle_id) REFERENCES cycles(profile_id, id) ON DELETE CASCADE
);

-- Suites écartées par un choix, sous la forme « jour règles palier score » de chaque
-- résultat : un appareil en retard ne les fait pas revenir.
CREATE TABLE settled_lines (
    profile_id TEXT NOT NULL,
    cycle_id TEXT NOT NULL,
    line TEXT NOT NULL CHECK(length(line) > 0),
    PRIMARY KEY (profile_id, cycle_id, line),
    FOREIGN KEY (profile_id, cycle_id) REFERENCES cycles(profile_id, id) ON DELETE CASCADE
);

-- Cycles finis ou arrêtés que l'élève a repris dans celui-ci. Deux cycles ouverts hors
-- ligne pour la même cible sont réunis ; un cycle et celui qui le reprend, jamais.
CREATE TABLE cycle_resumes (
    profile_id TEXT NOT NULL,
    cycle_id TEXT NOT NULL,
    previous_id TEXT NOT NULL CHECK(previous_id <> cycle_id),
    PRIMARY KEY (profile_id, cycle_id, previous_id),
    FOREIGN KEY (profile_id, cycle_id) REFERENCES cycles(profile_id, id) ON DELETE CASCADE
);
INSERT INTO cycle_resumes(profile_id, cycle_id, previous_id)
SELECT c.profile_id, c.id, p.id FROM cycles c JOIN cycles p ON p.profile_id = c.profile_id
    AND p.chapter_id IS c.chapter_id AND p.course_id IS c.course_id
    AND p.notion_id IS c.notion_id AND p.rowid < c.rowid;
-- Un cycle reçu est créé fini, puis complété : seul un cycle ouvert ici passe par là.
CREATE TRIGGER cycle_resumes_record AFTER INSERT ON cycles WHEN NEW.state = 'active'
BEGIN
    INSERT INTO cycle_resumes(profile_id, cycle_id, previous_id)
    SELECT NEW.profile_id, NEW.id, p.id FROM cycles p
    WHERE p.profile_id = NEW.profile_id AND p.id <> NEW.id
        AND p.chapter_id IS NEW.chapter_id AND p.course_id IS NEW.course_id
        AND p.notion_id IS NEW.notion_id;
END;

-- Chaque écriture d'un objet synchronisable le note dans le journal, dans la même
-- transaction. Sans ligne dans `sync_profiles`, rien n'est noté.
CREATE TRIGGER sync_profiles_insert AFTER INSERT ON profiles
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.id, 'profile', found.id FROM (SELECT 'profile' AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.id AND c.kind = 'profile' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_profiles_update AFTER UPDATE ON profiles
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.id, 'profile', found.id FROM (SELECT 'profile' AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.id AND c.kind = 'profile' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_profiles_delete AFTER DELETE ON profiles
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = OLD.id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT OLD.id, 'profile', found.id FROM (SELECT 'profile' AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = OLD.id AND c.kind = 'profile' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_profile_programs_insert AFTER INSERT ON profile_programs
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'profile', found.id FROM (SELECT 'profile' AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'profile' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_profile_programs_update AFTER UPDATE ON profile_programs
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'profile', found.id FROM (SELECT 'profile' AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'profile' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_profile_programs_delete AFTER DELETE ON profile_programs
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = OLD.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT OLD.profile_id, 'profile', found.id FROM (SELECT 'profile' AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = OLD.profile_id AND c.kind = 'profile' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_profile_program_items_insert AFTER INSERT ON profile_program_items
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'profile', found.id FROM (SELECT 'profile' AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'profile' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_profile_program_items_update AFTER UPDATE ON profile_program_items
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'profile', found.id FROM (SELECT 'profile' AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'profile' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_profile_program_items_delete AFTER DELETE ON profile_program_items
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = OLD.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT OLD.profile_id, 'profile', found.id FROM (SELECT 'profile' AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = OLD.profile_id AND c.kind = 'profile' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_profile_preferences_insert AFTER INSERT ON profile_preferences
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'profile', found.id FROM (SELECT 'profile' AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'profile' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_profile_preferences_update AFTER UPDATE ON profile_preferences
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'profile', found.id FROM (SELECT 'profile' AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'profile' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_profile_preferences_delete AFTER DELETE ON profile_preferences
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = OLD.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT OLD.profile_id, 'profile', found.id FROM (SELECT 'profile' AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = OLD.profile_id AND c.kind = 'profile' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_weekly_limits_insert AFTER INSERT ON weekly_limits
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'capacity', found.id FROM (SELECT 'capacity' AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'capacity' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_weekly_limits_update AFTER UPDATE ON weekly_limits
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'capacity', found.id FROM (SELECT 'capacity' AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'capacity' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_weekly_limits_delete AFTER DELETE ON weekly_limits
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = OLD.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT OLD.profile_id, 'capacity', found.id FROM (SELECT 'capacity' AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = OLD.profile_id AND c.kind = 'capacity' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_leave_days_insert AFTER INSERT ON leave_days
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'capacity', found.id FROM (SELECT 'capacity' AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'capacity' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_leave_days_update AFTER UPDATE ON leave_days
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'capacity', found.id FROM (SELECT 'capacity' AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'capacity' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_leave_days_delete AFTER DELETE ON leave_days
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = OLD.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT OLD.profile_id, 'capacity', found.id FROM (SELECT 'capacity' AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = OLD.profile_id AND c.kind = 'capacity' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_subjects_insert AFTER INSERT ON subjects
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'subject', found.id FROM (SELECT NEW.id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'subject' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_subjects_update AFTER UPDATE ON subjects
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'subject', found.id FROM (SELECT NEW.id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'subject' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_subjects_delete AFTER DELETE ON subjects
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = OLD.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT OLD.profile_id, 'subject', found.id FROM (SELECT OLD.id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = OLD.profile_id AND c.kind = 'subject' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_chapters_insert AFTER INSERT ON chapters
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'chapter', found.id FROM (SELECT NEW.id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'chapter' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_chapters_update AFTER UPDATE ON chapters
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'chapter', found.id FROM (SELECT NEW.id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'chapter' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_chapters_delete AFTER DELETE ON chapters
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = OLD.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT OLD.profile_id, 'chapter', found.id FROM (SELECT OLD.id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = OLD.profile_id AND c.kind = 'chapter' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_courses_insert AFTER INSERT ON courses
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'course', found.id FROM (SELECT NEW.id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'course' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_courses_update AFTER UPDATE ON courses
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'course', found.id FROM (SELECT NEW.id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'course' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_courses_delete AFTER DELETE ON courses
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = OLD.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT OLD.profile_id, 'course', found.id FROM (SELECT OLD.id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = OLD.profile_id AND c.kind = 'course' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_notions_insert AFTER INSERT ON notions
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'notion', found.id FROM (SELECT NEW.id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'notion' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_notions_update AFTER UPDATE ON notions
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'notion', found.id FROM (SELECT NEW.id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'notion' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_notions_delete AFTER DELETE ON notions
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = OLD.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT OLD.profile_id, 'notion', found.id FROM (SELECT OLD.id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = OLD.profile_id AND c.kind = 'notion' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_decks_insert AFTER INSERT ON decks
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'deck', found.id FROM (SELECT NEW.id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'deck' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_decks_update AFTER UPDATE ON decks
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'deck', found.id FROM (SELECT NEW.id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'deck' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_decks_delete AFTER DELETE ON decks
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = OLD.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT OLD.profile_id, 'deck', found.id FROM (SELECT OLD.id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = OLD.profile_id AND c.kind = 'deck' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_exams_insert AFTER INSERT ON exams
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'exam', found.id FROM (SELECT NEW.id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'exam' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_exams_update AFTER UPDATE ON exams
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'exam', found.id FROM (SELECT NEW.id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'exam' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_exams_delete AFTER DELETE ON exams
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = OLD.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT OLD.profile_id, 'exam', found.id FROM (SELECT OLD.id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = OLD.profile_id AND c.kind = 'exam' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_exam_chapters_insert AFTER INSERT ON exam_chapters
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'exam', found.id FROM (SELECT NEW.exam_id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'exam' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_exam_chapters_update AFTER UPDATE ON exam_chapters
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'exam', found.id FROM (SELECT NEW.exam_id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'exam' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_exam_chapters_delete AFTER DELETE ON exam_chapters
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = OLD.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT OLD.profile_id, 'exam', found.id FROM (SELECT OLD.exam_id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = OLD.profile_id AND c.kind = 'exam' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_preparations_insert AFTER INSERT ON preparations
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'exam', found.id FROM (SELECT NEW.exam_id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'exam' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_preparations_update AFTER UPDATE ON preparations
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'exam', found.id FROM (SELECT NEW.exam_id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'exam' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_preparations_delete AFTER DELETE ON preparations
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = OLD.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT OLD.profile_id, 'exam', found.id FROM (SELECT OLD.exam_id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = OLD.profile_id AND c.kind = 'exam' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_supports_insert AFTER INSERT ON supports
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'support', found.id FROM (SELECT NEW.id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'support' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_supports_update AFTER UPDATE ON supports
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'support', found.id FROM (SELECT NEW.id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'support' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_supports_delete AFTER DELETE ON supports
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = OLD.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT OLD.profile_id, 'support', found.id FROM (SELECT OLD.id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = OLD.profile_id AND c.kind = 'support' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_support_versions_insert AFTER INSERT ON support_versions
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'support', found.id FROM (SELECT NEW.support_id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'support' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_support_versions_update AFTER UPDATE ON support_versions
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'support', found.id FROM (SELECT NEW.support_id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'support' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_support_versions_delete AFTER DELETE ON support_versions
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = OLD.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT OLD.profile_id, 'support', found.id FROM (SELECT OLD.support_id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = OLD.profile_id AND c.kind = 'support' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_support_links_insert AFTER INSERT ON support_links
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'support', found.id FROM (SELECT NEW.support_id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'support' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_support_links_update AFTER UPDATE ON support_links
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'support', found.id FROM (SELECT NEW.support_id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'support' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_support_links_delete AFTER DELETE ON support_links
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = OLD.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT OLD.profile_id, 'support', found.id FROM (SELECT OLD.support_id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = OLD.profile_id AND c.kind = 'support' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_support_parts_insert AFTER INSERT ON support_parts
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'support', found.id FROM (SELECT NEW.support_id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'support' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_support_parts_update AFTER UPDATE ON support_parts
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'support', found.id FROM (SELECT NEW.support_id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'support' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_support_parts_delete AFTER DELETE ON support_parts
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = OLD.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT OLD.profile_id, 'support', found.id FROM (SELECT OLD.support_id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = OLD.profile_id AND c.kind = 'support' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_cycles_insert AFTER INSERT ON cycles
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'cycle', found.id FROM (SELECT NEW.id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'cycle' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_cycles_update AFTER UPDATE ON cycles
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'cycle', found.id FROM (SELECT NEW.id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'cycle' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_cycles_delete AFTER DELETE ON cycles
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = OLD.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT OLD.profile_id, 'cycle', found.id FROM (SELECT OLD.id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = OLD.profile_id AND c.kind = 'cycle' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_cycle_results_insert AFTER INSERT ON cycle_results
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'cycle', found.id FROM (SELECT NEW.cycle_id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'cycle' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_cycle_results_update AFTER UPDATE ON cycle_results
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'cycle', found.id FROM (SELECT NEW.cycle_id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'cycle' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_cycle_results_delete AFTER DELETE ON cycle_results
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = OLD.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT OLD.profile_id, 'cycle', found.id FROM (SELECT OLD.cycle_id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = OLD.profile_id AND c.kind = 'cycle' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_interval_adjustments_insert AFTER INSERT ON interval_adjustments
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'cycle', found.id FROM (SELECT NEW.cycle_id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'cycle' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_interval_adjustments_update AFTER UPDATE ON interval_adjustments
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'cycle', found.id FROM (SELECT NEW.cycle_id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'cycle' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_interval_adjustments_delete AFTER DELETE ON interval_adjustments
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = OLD.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT OLD.profile_id, 'cycle', found.id FROM (SELECT OLD.cycle_id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = OLD.profile_id AND c.kind = 'cycle' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_review_moves_insert AFTER INSERT ON review_moves
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'cycle', found.id FROM (SELECT NEW.cycle_id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'cycle' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_review_moves_update AFTER UPDATE ON review_moves
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'cycle', found.id FROM (SELECT NEW.cycle_id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'cycle' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_review_moves_delete AFTER DELETE ON review_moves
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = OLD.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT OLD.profile_id, 'cycle', found.id FROM (SELECT OLD.cycle_id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = OLD.profile_id AND c.kind = 'cycle' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_reviews_insert AFTER INSERT ON reviews
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'cycle', found.id FROM (SELECT NEW.cycle_id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'cycle' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_reviews_update AFTER UPDATE ON reviews
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'cycle', found.id FROM (SELECT NEW.cycle_id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'cycle' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_reviews_delete AFTER DELETE ON reviews
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = OLD.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT OLD.profile_id, 'cycle', found.id FROM (SELECT OLD.cycle_id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = OLD.profile_id AND c.kind = 'cycle' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_review_items_insert AFTER INSERT ON review_items
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'cycle', found.id FROM (SELECT (SELECT cycle_id FROM reviews WHERE id = NEW.review_id) AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'cycle' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_review_items_update AFTER UPDATE ON review_items
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'cycle', found.id FROM (SELECT (SELECT cycle_id FROM reviews WHERE id = NEW.review_id) AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'cycle' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_review_items_delete AFTER DELETE ON review_items
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = OLD.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT OLD.profile_id, 'cycle', found.id FROM (SELECT (SELECT cycle_id FROM reviews WHERE id = OLD.review_id) AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = OLD.profile_id AND c.kind = 'cycle' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_cycle_disputes_insert AFTER INSERT ON cycle_disputes
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'cycle', found.id FROM (SELECT NEW.cycle_id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'cycle' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_cycle_disputes_update AFTER UPDATE ON cycle_disputes
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'cycle', found.id FROM (SELECT NEW.cycle_id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'cycle' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_cycle_disputes_delete AFTER DELETE ON cycle_disputes
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = OLD.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT OLD.profile_id, 'cycle', found.id FROM (SELECT OLD.cycle_id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = OLD.profile_id AND c.kind = 'cycle' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_settled_lines_insert AFTER INSERT ON settled_lines
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'cycle', found.id FROM (SELECT NEW.cycle_id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'cycle' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_settled_lines_update AFTER UPDATE ON settled_lines
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'cycle', found.id FROM (SELECT NEW.cycle_id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'cycle' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_settled_lines_delete AFTER DELETE ON settled_lines
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = OLD.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT OLD.profile_id, 'cycle', found.id FROM (SELECT OLD.cycle_id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = OLD.profile_id AND c.kind = 'cycle' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_cycle_resumes_insert AFTER INSERT ON cycle_resumes
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'cycle', found.id FROM (SELECT NEW.cycle_id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'cycle' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_cycle_resumes_update AFTER UPDATE ON cycle_resumes
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = NEW.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT NEW.profile_id, 'cycle', found.id FROM (SELECT NEW.cycle_id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = NEW.profile_id AND c.kind = 'cycle' AND c.object_id = found.id);
END;
CREATE TRIGGER sync_cycle_resumes_delete AFTER DELETE ON cycle_resumes
WHEN EXISTS(SELECT 1 FROM sync_profiles WHERE profile_id = OLD.profile_id AND applying = 0)
BEGIN
    INSERT INTO sync_changes(profile_id, kind, object_id)
    SELECT OLD.profile_id, 'cycle', found.id FROM (SELECT OLD.cycle_id AS id) found
    WHERE found.id IS NOT NULL AND NOT EXISTS(SELECT 1 FROM sync_changes c
        WHERE c.profile_id = OLD.profile_id AND c.kind = 'cycle' AND c.object_id = found.id);
END;
