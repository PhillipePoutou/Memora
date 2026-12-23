-- Synchronisation d'un profil rattaché (#44). Aucun accord sans geste propre à cet
-- usage : la création du compte ne suffit pas. Une ligne sans accord vient d'un retrait,
-- ou d'une restauration, pour ne pas redonner d'anciennes révisions.
CREATE TABLE sync_profiles (
    profile_id UUID PRIMARY KEY REFERENCES profiles (id) ON DELETE CASCADE,
    -- Deux accords séparés. Les copies ne partent que si les deux sont actifs.
    reviews BOOLEAN NOT NULL DEFAULT FALSE,
    documents BOOLEAN NOT NULL DEFAULT FALSE,
    -- Change quand la suite des révisions est rompue : effacement ou restauration. Un
    -- appareil qui en connaît une autre relit tout.
    epoch UUID NOT NULL,
    -- Dernière révision donnée, puis la plus grande dont la marque a été purgée.
    head BIGINT NOT NULL DEFAULT 0 CHECK (head >= 0),
    purged BIGINT NOT NULL DEFAULT 0 CHECK (purged >= 0),
    bytes BIGINT NOT NULL DEFAULT 0 CHECK (bytes >= 0)
);

-- Dernier état de chaque objet. Le service ne lit pas `content`.
CREATE TABLE sync_objects (
    profile_id UUID NOT NULL REFERENCES sync_profiles (profile_id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    object_id TEXT NOT NULL,
    revision BIGINT NOT NULL CHECK (revision > 0),
    -- Absent : objet supprimé, seule sa marque reste.
    content TEXT,
    -- Empreinte du profil, du genre et de l'identifiant, pour rejouer la suppression.
    mark UUID NOT NULL,
    changed_utc BIGINT NOT NULL,
    PRIMARY KEY (profile_id, kind, object_id),
    UNIQUE (profile_id, revision)
);
CREATE INDEX sync_objects_mark ON sync_objects (mark);
CREATE INDEX sync_objects_deleted ON sync_objects (changed_utc) WHERE content IS NULL;

-- Opérations abouties : la même clé répétée rend la même révision, sans rien écrire.
CREATE TABLE sync_operations (
    profile_id UUID NOT NULL REFERENCES sync_profiles (profile_id) ON DELETE CASCADE,
    key UUID NOT NULL,
    -- Objet écrit, sous la même empreinte : une clé ne sert que pour lui.
    mark UUID NOT NULL,
    revision BIGINT NOT NULL,
    done_utc BIGINT NOT NULL,
    PRIMARY KEY (profile_id, key)
);
CREATE INDEX sync_operations_done ON sync_operations (done_utc);
CREATE INDEX sync_operations_revision ON sync_operations (profile_id, revision);

-- Un accord de synchronisation porte sur un profil.
ALTER TABLE consents ADD COLUMN profile_id UUID;
ALTER TABLE consents DROP CONSTRAINT consents_pkey;
CREATE UNIQUE INDEX consents_once ON consents (account_id, purpose, profile_id, given_utc)
    NULLS NOT DISTINCT;
