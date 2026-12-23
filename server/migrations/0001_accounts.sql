-- Comptes facultatifs et sessions. Instants en secondes Unix UTC, fournis par le
-- service. Aucun jeton ni mot de passe en clair.
CREATE TABLE accounts (
    id UUID PRIMARY KEY,
    email TEXT NOT NULL UNIQUE,
    password_hash TEXT NOT NULL,
    age_band TEXT NOT NULL CHECK (age_band IN ('under_15', '15_or_over')),
    created_utc BIGINT NOT NULL,
    -- Dernière connexion ou dernier renouvellement de session.
    last_seen_utc BIGINT NOT NULL,
    -- Avertissement d'inactivité envoyé. Effacé par toute connexion.
    warned_utc BIGINT
);
CREATE INDEX accounts_last_seen ON accounts (last_seen_utc);

-- Inscriptions en attente de confirmation. Plusieurs peuvent viser la même adresse :
-- aucune ne remplace celle d'une autre personne.
CREATE TABLE signups (
    token_hash BYTEA PRIMARY KEY,
    email TEXT NOT NULL,
    password_hash TEXT NOT NULL,
    age_band TEXT NOT NULL CHECK (age_band IN ('under_15', '15_or_over')),
    consent_version TEXT NOT NULL,
    created_utc BIGINT NOT NULL
);
CREATE INDEX signups_email ON signups (email);
CREATE INDEX signups_created ON signups (created_utc);

-- Preuve des accords. Survit au compte pour une durée limitée, donc sans clé étrangère.
CREATE TABLE consents (
    account_id UUID NOT NULL,
    purpose TEXT NOT NULL,
    version TEXT NOT NULL,
    given_utc BIGINT NOT NULL,
    withdrawn_utc BIGINT,
    PRIMARY KEY (account_id, purpose, given_utc)
);

CREATE TABLE sessions (
    id UUID PRIMARY KEY,
    account_id UUID NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    label TEXT,
    access_hash BYTEA NOT NULL UNIQUE,
    access_expires_utc BIGINT NOT NULL,
    created_utc BIGINT NOT NULL,
    last_used_utc BIGINT NOT NULL
);
CREATE INDEX sessions_account ON sessions (account_id);
CREATE INDEX sessions_last_used ON sessions (last_used_utc);

-- Un jeton déjà utilisé reste connu : sa réutilisation révèle une copie.
CREATE TABLE refresh_tokens (
    token_hash BYTEA PRIMARY KEY,
    session_id UUID NOT NULL REFERENCES sessions (id) ON DELETE CASCADE,
    spent_utc BIGINT
);
CREATE INDEX refresh_tokens_session ON refresh_tokens (session_id);
CREATE INDEX refresh_tokens_spent ON refresh_tokens (spent_utc);

-- Limitation des essais. La clé est une empreinte à clé secrète de l'adresse visée ou
-- de l'adresse réseau.
CREATE TABLE attempts (
    key BYTEA PRIMARY KEY,
    started_utc BIGINT NOT NULL,
    count INTEGER NOT NULL
);
CREATE INDEX attempts_started ON attempts (started_utc);

-- Marques de suppression, sans contenu, rejouées après la restauration d'une sauvegarde.
-- « request » est l'empreinte du compte et de la clé d'envoi d'un profil effacé, qu'un
-- envoi tardif recréerait.
CREATE TABLE deletions (
    kind TEXT NOT NULL,
    object_id UUID NOT NULL,
    deleted_utc BIGINT NOT NULL,
    PRIMARY KEY (kind, object_id)
);
CREATE INDEX deletions_deleted ON deletions (deleted_utc);

-- Journal technique : modèle de route, jamais l'adresse demandée. Compté par heure :
-- une rafale de requêtes ne le fait pas grandir.
CREATE TABLE journal (
    hour_utc BIGINT NOT NULL,
    method TEXT NOT NULL,
    route TEXT NOT NULL,
    status SMALLINT NOT NULL,
    account_id UUID REFERENCES accounts (id) ON DELETE CASCADE,
    count BIGINT NOT NULL,
    UNIQUE NULLS NOT DISTINCT (hour_utc, method, route, status, account_id)
);
CREATE INDEX journal_account ON journal (account_id);
