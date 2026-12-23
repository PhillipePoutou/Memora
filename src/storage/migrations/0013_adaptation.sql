-- Pourquoi l'intervalle qui suit un palier validé a cette longueur. Écrit avec le
-- résultat, jamais modifié : le profil et la charge d'alors ne se recalculent pas.
-- La version des règles est celle du résultat. Aucune ligne pour les règles 1.
CREATE TABLE interval_adjustments (
    profile_id TEXT NOT NULL,
    cycle_id TEXT NOT NULL,
    cycle_version INTEGER NOT NULL,
    -- Essais antérieurs retenus.
    observed INTEGER NOT NULL CHECK(typeof(observed) = 'integer' AND observed >= 0),
    -- Coefficient appliqué au délai nominal, en pour cent.
    percent INTEGER NOT NULL CHECK(typeof(percent) = 'integer' AND percent > 0),
    -- Jours possibles après l'intervalle ajusté, zéro sans très bon score.
    window_days INTEGER NOT NULL CHECK(typeof(window_days) = 'integer' AND window_days >= 0),
    -- Jours retenus entre la séance et la suite.
    days INTEGER NOT NULL CHECK(typeof(days) = 'integer' AND days > 0),
    PRIMARY KEY (profile_id, cycle_id, cycle_version),
    FOREIGN KEY (profile_id, cycle_id, cycle_version)
        REFERENCES cycle_results(profile_id, cycle_id, cycle_version)
);
