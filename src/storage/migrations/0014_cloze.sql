-- Texte à trous : `front` garde le texte entier tel qu'il a été saisi et `gaps` les
-- octets masqués de `front` (« début-fin,début-fin »). `back` n'y est pas lu.
-- `gaps` est NULL pour une carte recto/verso et pour une fiche.
ALTER TABLE support_versions ADD COLUMN gaps TEXT CHECK(length(gaps) > 0);
