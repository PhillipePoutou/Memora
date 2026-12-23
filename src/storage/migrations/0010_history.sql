-- Date à laquelle chaque résultat était prévu, pour mesurer les retards.
ALTER TABLE cycle_results ADD COLUMN due_day TEXT
    CHECK(due_day IS NULL OR date(due_day) IS due_day);
-- J0 était prévu à la date initiale, les autres à la suite décidée par la séance
-- précédente. Sans elle, la date reste inconnue.
UPDATE cycle_results SET due_day = CASE
    WHEN step = 0 THEN (
        SELECT c.start_day FROM cycles c
        WHERE c.profile_id = cycle_results.profile_id AND c.id = cycle_results.cycle_id
    )
    ELSE (
        SELECT r.next_due FROM reviews r
        WHERE r.profile_id = cycle_results.profile_id AND r.cycle_id = cycle_results.cycle_id
            AND r.cycle_version = cycle_results.cycle_version - 1
    )
END;
CREATE INDEX cycle_results_history ON cycle_results(profile_id, cycle_id, step, day);
