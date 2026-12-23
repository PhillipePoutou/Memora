-- Rattachement facultatif d'un profil à un compte (#43). Aucun jeton ni adresse.
CREATE TABLE account_links (
    profile_id TEXT PRIMARY KEY NOT NULL REFERENCES profiles(id),
    account_id TEXT NOT NULL,
    -- Clé de l'envoi : la répéter ne crée pas un second profil sur le service.
    -- UUID sous sa forme usuelle, celle que le service rend.
    request_key TEXT NOT NULL UNIQUE DEFAULT (lower(
        hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' || substr(hex(randomblob(2)), 2)
        || '-8' || substr(hex(randomblob(2)), 2) || '-' || hex(randomblob(6)))),
    -- Absent tant que le service n'a pas répondu.
    remote_id TEXT,
    UNIQUE (account_id, remote_id)
) WITHOUT ROWID;
