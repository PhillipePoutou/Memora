-- Texte à trous : `front` garde le texte entier tel qu'il a été saisi, `back` les
-- solutions, et `gaps` les octets masqués de `front` (« début-fin,début-fin »).
-- NULL pour une carte recto/verso et pour une fiche.
ALTER TABLE support_versions ADD COLUMN gaps TEXT CHECK(length(gaps) > 0);
