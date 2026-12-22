-- Chaque relation porte le profil : aucune liaison entre profils n'est possible.
CREATE TABLE chapters (
    id TEXT PRIMARY KEY NOT NULL DEFAULT (lower(hex(randomblob(16)))),
    profile_id TEXT NOT NULL,
    subject_id TEXT NOT NULL,
    version INTEGER NOT NULL DEFAULT 1 CHECK(version > 0),
    created_utc INTEGER NOT NULL DEFAULT (unixepoch()),
    title TEXT NOT NULL CHECK(length(trim(title)) > 0),
    description TEXT,
    UNIQUE (profile_id, id),
    FOREIGN KEY (profile_id, subject_id) REFERENCES subjects(profile_id, id)
);
CREATE INDEX chapters_subject ON chapters(profile_id, subject_id);

CREATE TABLE courses (
    id TEXT PRIMARY KEY NOT NULL DEFAULT (lower(hex(randomblob(16)))),
    profile_id TEXT NOT NULL,
    chapter_id TEXT NOT NULL,
    version INTEGER NOT NULL DEFAULT 1 CHECK(version > 0),
    created_utc INTEGER NOT NULL DEFAULT (unixepoch()),
    -- Absent : le cours reprend le titre du chapitre.
    title TEXT CHECK(length(trim(title)) > 0),
    description TEXT,
    -- Date civile AAAA-MM-JJ du profil.
    day TEXT NOT NULL CHECK(date(day) IS day),
    UNIQUE (profile_id, id),
    FOREIGN KEY (profile_id, chapter_id) REFERENCES chapters(profile_id, id)
);
CREATE INDEX courses_chapter ON courses(profile_id, chapter_id, day);

CREATE TABLE notions (
    id TEXT PRIMARY KEY NOT NULL DEFAULT (lower(hex(randomblob(16)))),
    profile_id TEXT NOT NULL,
    course_id TEXT NOT NULL,
    version INTEGER NOT NULL DEFAULT 1 CHECK(version > 0),
    created_utc INTEGER NOT NULL DEFAULT (unixepoch()),
    position INTEGER NOT NULL CHECK(position >= 0),
    title TEXT NOT NULL CHECK(length(trim(title)) > 0),
    difficult INTEGER NOT NULL CHECK(difficult IN (0, 1)),
    UNIQUE (profile_id, id),
    FOREIGN KEY (profile_id, course_id) REFERENCES courses(profile_id, id)
);
CREATE INDEX notions_course ON notions(profile_id, course_id, position);

-- Exactement une cible par cycle.
CREATE TABLE cycles (
    id TEXT PRIMARY KEY NOT NULL DEFAULT (lower(hex(randomblob(16)))),
    profile_id TEXT NOT NULL,
    chapter_id TEXT,
    course_id TEXT,
    notion_id TEXT,
    start_day TEXT NOT NULL CHECK(date(start_day) IS start_day),
    state TEXT NOT NULL DEFAULT 'active' CHECK(state IN ('active', 'archived')),
    version INTEGER NOT NULL DEFAULT 1 CHECK(version > 0),
    created_utc INTEGER NOT NULL DEFAULT (unixepoch()),
    CHECK((chapter_id IS NOT NULL) + (course_id IS NOT NULL) + (notion_id IS NOT NULL) = 1),
    UNIQUE (profile_id, id),
    FOREIGN KEY (profile_id, chapter_id) REFERENCES chapters(profile_id, id),
    FOREIGN KEY (profile_id, course_id) REFERENCES courses(profile_id, id),
    FOREIGN KEY (profile_id, notion_id) REFERENCES notions(profile_id, id)
);
CREATE INDEX cycles_chapter ON cycles(profile_id, chapter_id);
CREATE INDEX cycles_course ON cycles(profile_id, course_id);
CREATE INDEX cycles_notion ON cycles(profile_id, notion_id);
-- Un seul cycle actif par cible et par profil.
CREATE UNIQUE INDEX cycles_active_chapter ON cycles(profile_id, chapter_id)
    WHERE state = 'active' AND chapter_id IS NOT NULL;
CREATE UNIQUE INDEX cycles_active_course ON cycles(profile_id, course_id)
    WHERE state = 'active' AND course_id IS NOT NULL;
CREATE UNIQUE INDEX cycles_active_notion ON cycles(profile_id, notion_id)
    WHERE state = 'active' AND notion_id IS NOT NULL;
