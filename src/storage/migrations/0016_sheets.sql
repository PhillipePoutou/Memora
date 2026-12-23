-- Fiche en blocs (#48) : `blocks` garde la fiche encodée, ses images et blocs
-- inconnus remplacés par leur numéro dans `support_parts`. `front` reste son titre et `back` son texte
-- sans mise en forme. NULL pour une carte et pour une fiche en texte simple.
ALTER TABLE support_versions ADD COLUMN blocks TEXT CHECK(length(blocks) > 0);

-- Images en base64 et blocs inconnus d'une fiche, partagés par ses rédactions et
-- jamais réécrits.
CREATE TABLE support_parts (
    profile_id TEXT NOT NULL,
    support_id TEXT NOT NULL,
    number INTEGER NOT NULL CHECK(number > 0),
    data TEXT NOT NULL CHECK(length(data) > 0),
    PRIMARY KEY (profile_id, support_id, number),
    FOREIGN KEY (profile_id, support_id) REFERENCES supports(profile_id, id) ON DELETE CASCADE
);
