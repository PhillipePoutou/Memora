-- Suppression d'un profil (#130). Ces deux tables décrivent l'appareil, pas un profil : elles
-- survivent à celui qui part, donc sans clé étrangère. Jamais exportées ni synchronisées.
-- Ce qui reste à effacer hors de la base, écrit avec la suppression pour reprendre après une
-- coupure. La ligne disparaît quand tout est fait. L'identifiant, tiré au hasard, retrouve le
-- secret dans le stockage du système.
CREATE TABLE profile_removals (
    profile_id TEXT PRIMARY KEY NOT NULL,
    files INTEGER NOT NULL DEFAULT 1 CHECK(files IN (0, 1)),
    secrets INTEGER NOT NULL DEFAULT 1 CHECK(secrets IN (0, 1)),
    -- Le fichier de la base est à réécrire.
    content INTEGER NOT NULL DEFAULT 1 CHECK(content IN (0, 1))
) WITHOUT ROWID;
-- Effacements encore dus à un fournisseur d'analyse. Rien n'y désigne le profil.
CREATE TABLE orphan_erasures (
    analyst TEXT NOT NULL,
    request_key TEXT NOT NULL,
    reference TEXT,
    since_utc INTEGER NOT NULL,
    next_utc INTEGER NOT NULL,
    PRIMARY KEY (analyst, request_key)
) WITHOUT ROWID;
