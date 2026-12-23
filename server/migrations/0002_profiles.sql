-- Profils rattachés à un compte. Les données de révision viendront avec #44.
CREATE TABLE profiles (
    id UUID PRIMARY KEY,
    account_id UUID NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    -- Clé tirée par l'appareil : un envoi répété retrouve le même profil.
    request_key UUID NOT NULL,
    name TEXT NOT NULL,
    version BIGINT NOT NULL DEFAULT 1 CHECK (version > 0),
    created_utc BIGINT NOT NULL,
    updated_utc BIGINT NOT NULL,
    UNIQUE (account_id, request_key),
    -- Cible des futures clés étrangères composées, comme dans le cœur.
    UNIQUE (account_id, id)
);
