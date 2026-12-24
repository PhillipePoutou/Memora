# Recette automatique (#55)

Matrice des scénarios de [`tests/scenarios.md`](../tests/scenarios.md), des tickets et des tests. Elle est vérifiée par `tests/recette.rs` : un test cité mais absent ou ignoré, un scénario T ou Q sans ligne ou un bilan faux font échouer la CI. Les scénarios L de la liaison et les recettes R à l'écran restent dans `scenarios.md`.

**Bilan** : 29 scénarios automatisés, 4 partiels, 1 en attente.

Un scénario « partiel » a au moins une ligne en attente. Ni lui ni un scénario en attente ne sont comptés comme réussis.

## Lancer

Le noyau n'a besoin ni de réseau ni d'interface. La CI le lance sous Linux sans aucune interface réseau.

```sh
cargo test -p memora --locked --offline
cargo test -p memora-mobile --features bindgen,provoked-panic --locked --offline
```

Les parcours de `mobile/tests/recette.rs` sont joués par les cas d'usage du cœur, puis par l'API Rust de la liaison mobile. Les deux récits doivent être identiques. Swift et Kotlin rejoignent ce contrat par [les vecteurs communs](liaison-mobile.md) : ils ne rejouent pas ces parcours. Les tests à l'écran (`desktop/`) tournent dans le job `client`, avec un affichage simulé.

L'horloge est un instant donné à chaque appel et le fuseau celui du profil fictif. Les notes des parcours restent au seuil, sauf T06 et T10, pour que la fenêtre d'adaptation ne change pas les dates.

## Matrice

| ID | Scénario | Tickets | Niveau | Statut | Tests ou raison |
|---|---|---|---|---|---|
| T01 | J0 à 0 % | #7 | moteur | automatisé | `tests/engine.rs::t01_j0_leads_to_tomorrow_whatever_the_score` |
| T01 | J0 à 0 % | #7, #39 | cœur et liaison | automatisé | `mobile/tests/recette.rs::t01_j0_at_zero_leads_to_tomorrow_without_a_failure` |
| T02 | J3 retenté chaque jour | #7 | moteur | automatisé | `tests/engine.rs::t02_j3_is_retried_daily_then_leaves_for_its_interval` |
| T02 | J3 retenté chaque jour | #7, #39 | cœur et liaison | automatisé | `mobile/tests/recette.rs::t02_j3_is_retried_daily_until_its_threshold` |
| T03 | J3 réussi au jour 6 | #7 | moteur | automatisé | `tests/engine.rs::t03_a_late_success_counts_from_the_real_day` |
| T03 | J3 réussi au jour 6 | #7, #39 | cœur et liaison | automatisé | `mobile/tests/recette.rs::t03_j3_passed_on_day_6_leads_to_day_10` |
| T04 | Zéro au J15 puis reprise | #7 | moteur | automatisé | `tests/engine.rs::t04_zero_at_j15_is_climbed_again_day_by_day` |
| T04 | Zéro au J15 puis reprise | #7, #39 | cœur et liaison | automatisé | `mobile/tests/recette.rs::t04_zero_at_j15_is_climbed_again_day_by_day` |
| T05 | Fin au J100 | #7, #10 | moteur et stockage | automatisé | `tests/engine.rs::t05_j100_waits_for_its_threshold_then_finishes`, `tests/archive.rs::t05_the_final_threshold_archives_without_a_j160_and_keeps_the_history` |
| T05 | Fin au J100 | #7, #39 | cœur et liaison | automatisé | `mobile/tests/recette.rs::t05_j100_waits_for_its_threshold_then_finishes` |
| T06 | J3 à 100 % selon la charge | #12 | moteur et stockage | automatisé | `tests/adaptation.rs::t06_a_very_good_j3_goes_to_j8_unless_it_is_busier`, `tests/adaptation.rs::t06_the_planned_reviews_of_other_cycles_choose_the_day` |
| T06 | J3 à 100 % selon la charge | #12, #39 | cœur et liaison | automatisé | `mobile/tests/recette.rs::t06_a_perfect_j3_goes_to_j8_unless_that_day_is_busier` |
| T07 | Surcharge et redistribution | #17 | stockage | automatisé | `tests/redistribution.rs::ten_three_four_becomes_six_five_six_and_keeps_the_urgent_ones` |
| T08 | Plafonds nuls et contrôle demain | #17 | stockage | automatisé | `tests/redistribution.rs::no_capacity_and_an_exam_tomorrow_is_a_conflict_without_any_move` |
| T08 | Plafonds nuls et contrôle demain | #17, #38 | interface | automatisé | `desktop/src/tests.rs::without_room_every_review_is_left_to_the_student` |
| T09 | J7 déplacé puis réussi | #18 | stockage | automatisé | `tests/reschedule.rs::a_j7_postponed_to_day_10_and_passed_gives_day_18` |
| T10 | Deux cours d'un chapitre | #16 | stockage | automatisé | `tests/group.rs::a_partial_validation_leaves_the_others_open_and_two_j3_go_their_own_way` |
| T10 | Deux cours d'un chapitre | #16, #39 | cœur et liaison | automatisé | `mobile/tests/recette.rs::t10_two_courses_of_a_chapter_share_a_bubble_and_go_their_own_way` |
| T10 | Deux cours d'un chapitre | #16, #38 | interface | automatisé | `desktop/src/tests.rs::two_reviews_of_a_chapter_share_a_session_and_go_their_own_way` |
| T11 | 2 cases sur 5, 80 % | #8 | stockage | automatisé | `tests/review.rs::t11_the_checklist_never_changes_the_score_and_starts_blank_again` |
| T11 | 2 cases sur 5, 80 % | #8, #39 | cœur et liaison | automatisé | `mobile/tests/recette.rs::t11_two_boxes_of_five_leave_the_score_alone_and_start_blank_again` |
| T12 | Simulation puis fermeture | #9 | stockage | automatisé | `tests/planning.rs::a_zero_simulation_shows_the_catch_up_and_writes_nothing` |
| T12 | Simulation puis fermeture | #9, #39 | cœur et liaison | automatisé | `mobile/tests/recette.rs::t12_a_simulation_at_zero_then_a_closing_leaves_everything_as_before` |
| T13 | Double validation sur l'appareil | #8 | stockage | automatisé | `tests/review.rs::t13_double_validation_two_tabs_and_replay_leave_one_session`, `mobile/tests/api.rs::two_simultaneous_validations_record_one_session` |
| T13 | Double validation sur l'appareil | #8, #39 | cœur et liaison | automatisé | `mobile/tests/recette.rs::t13_a_validation_sent_twice_leaves_one_session_and_one_review_ahead` |
| T13 | Reprise après une coupure réseau avec le serveur | #43, #44 | intégration | automatisé | `tests/sync.rs::a_cut_at_any_moment_loses_and_duplicates_nothing`, `sync/tests/service.rs::a_lost_answer_at_any_moment_duplicates_nothing` |
| T14 | Quatre bulles en taille standard | #20 | moteur | automatisé | `src/domain/today.rs::size_changes_the_announced_number` |
| T14 | Six J dus, un terminé | #20, #38 | interface | automatisé | `desktop/src/tests.rs::a_finished_review_leaves_its_place_to_the_next_one` |
| T15 | Préparation avant un contrôle | #19, #33 | stockage | automatisé | `tests/preparation.rs::a_preparation_on_day_9_leaves_the_j15_untouched`, `tests/reminder.rs::preparations_are_reminded_until_done_and_never_after_the_exam` |
| T16 | Isolation entre profils de l'appareil | #3 | stockage | automatisé | `tests/privacy.rs::a_forged_identifier_reaches_no_profile`, `tests/support.rs::another_profile_reaches_nothing`, `tests/sheet.rs::another_profile_reaches_no_sheet` |
| T16 | Document d'un autre profil de l'appareil, et sa suppression | #28 | stockage | automatisé | `tests/document.rs::t16_another_profile_reaches_no_document_and_the_owner_can_delete_it`, `tests/extraction.rs::t16_another_profile_reaches_no_extraction`, `tests/document.rs::a_deleted_document_leaves_nothing_in_the_file` |
| T16 | Copie corrigée d'un autre profil de l'appareil | #30 | stockage | automatisé | `tests/marked_copy.rs::t16_another_profile_reaches_no_copy` |
| T16 | Brouillon de supports d'un autre profil de l'appareil | #32 | stockage | automatisé | `tests/support_draft.rs::t16_another_profile_reaches_no_draft` |
| T16 | Document d'un autre compte | #43, #44 | intégration | en attente | Aucun document n’est envoyé au service. L’isolation des comptes et des profils est vérifiée par le job « serveur » |
| T16 | Sujet blanc d'un autre profil de l'appareil | #31 | stockage | automatisé | `tests/mock_exam.rs::t16_another_profile_reaches_no_subject` |
| T16 | Profil d'enseignant et copies d'un autre élève, même matière et même enseignant | #49 | stockage | automatisé | `tests/mock_exam.rs::another_student_of_the_same_teacher_sees_nothing` |
| T17 | Note très basse après une auto-évaluation élevée, avec un fournisseur fictif | #30 | stockage | automatisé | `tests/marked_copy.rs::t17_a_low_copy_after_a_high_self_assessment_is_explained_and_can_be_refused` |
| T17 | Même situation, avec un vrai fournisseur et un écran | #30 | IA | en attente | Aucun fournisseur choisi, aucun écran |
| T18 | Import Pronote répété, puis cours annulé | #27 | stockage | automatisé | `tests/school_import.rs::t18_a_repeated_import_adds_nothing_and_shows_a_cancellation`, `tests/school_import.rs::a_correction_by_the_student_survives_the_next_imports` |
| T18 | Import Pronote répété, puis cours annulé | #27 | serveur fictif | automatisé | `pronote/src/tests/import.rs::t18_two_sessions_give_one_lesson_one_grade_then_a_visible_cancellation` |
| T18 | Import depuis un vrai serveur Pronote | #27 | intégration | en attente | Aucun essai avec un vrai compte |
| T19 | J fait au changement d'heure | #7 | stockage | automatisé | `tests/engine.rs::t19_tomorrow_is_the_next_civil_date_of_the_profile` |
| T19 | J fait au changement d'heure | #7, #39 | cœur et liaison | automatisé | `mobile/tests/recette.rs::t19_tomorrow_stays_the_next_civil_date_across_clock_changes` |
| T20 | Copie peu lisible, avec un fournisseur fictif | #28 | stockage | automatisé | `tests/extraction.rs::t20_an_unreadable_copy_stays_to_verify` |
| T20 | Note incertaine, avec un fournisseur fictif | #30 | stockage | automatisé | `tests/marked_copy.rs::t20_an_unreadable_copy_asks_for_a_check_and_gives_no_mark` |
| T20 | Correction incertaine d'un sujet blanc, avec un fournisseur fictif | #31 | stockage | automatisé | `tests/mock_exam.rs::t20_a_doubtful_mark_gives_no_total_until_the_student_confirms` |
| T20 | Note incertaine lue par un vrai fournisseur | #28, #30 | IA | en attente | Aucun fournisseur choisi |
| T21 | Aucun J prévu | #20, #39 | cœur et liaison | automatisé | `mobile/tests/recette.rs::t21_without_any_review_the_day_rests` |
| T21 | Aucun J prévu | #20, #38 | interface | automatisé | `desktop/src/tests.rs::an_empty_day_rests` |
| T22 | Historique d'une autre matière | #11, #12 | stockage | automatisé | `tests/adaptation.rs::t22_other_subjects_profiles_and_simulations_have_no_effect`, `tests/history.rs::t22_renaming_subjects_never_mixes_them` |
| T22 | Historique d'une autre matière | #12, #39 | cœur et liaison | automatisé | `mobile/tests/recette.rs::t22_only_the_history_of_the_same_subject_shortens_an_interval` |
| T23 | Entretien d'un J fini | #45 | stockage | automatisé | `tests/maintenance.rs::at_the_maintenance_j1_79_percent_retries_tomorrow_and_80_moves_on`, `tests/maintenance.rs::a_reactivation_opens_a_distinct_cycle_and_keeps_the_acquisition` |
| T24 | Ancien cours ignoré, réactivation répétée | #45 | stockage | automatisé | `tests/maintenance.rs::a_refusal_writes_nothing_and_leaves_the_archive_intact`, `tests/maintenance.rs::a_repeated_request_never_opens_a_second_running_cycle`, `tests/maintenance.rs::a_finished_maintenance_is_archived_and_nothing_comes_back_at_j160` |
| Q01 | Seuil moins un, seuil exact, 100 % | #7 | moteur | automatisé | `tests/engine.rs::each_threshold_is_inclusive_and_no_step_is_skipped`, `tests/engine.rs::t05_j100_waits_for_its_threshold_then_finishes` |
| Q01 | Seuil moins un, seuil exact, 100 % | #7, #39 | cœur et liaison | automatisé | `mobile/tests/recette.rs::q01_one_point_under_each_threshold_retries_and_the_threshold_passes`, `mobile/tests/recette.rs::t06_a_perfect_j3_goes_to_j8_unless_that_day_is_busier` |
| Q02 | Double zéro | #7 | moteur | automatisé | `tests/engine.rs::a_second_zero_keeps_the_first_target` |
| Q02 | Double zéro | #7, #39 | cœur et liaison | automatisé | `mobile/tests/recette.rs::q02_a_second_zero_keeps_the_lost_step` |
| Q03 | Année bissextile | #7, #39 | cœur et liaison | automatisé | `mobile/tests/recette.rs::q03_leap_years_keep_their_29_february` |
| Q04 | Score hors bornes | #7, #39 | cœur et liaison | automatisé | `mobile/tests/recette.rs::q04_a_score_out_of_bounds_writes_nothing` |
| Q05 | Historique absent | #11, #12 | stockage | automatisé | `tests/history.rs::t22_a_missing_score_is_never_counted_as_zero`, `tests/adaptation.rs::a_cold_start_keeps_every_nominal_interval` |
| Q06 | Changement d'heure, rappels et emploi du temps | #22, #33 | stockage | automatisé | `tests/reminder.rs::a_time_change_loses_and_repeats_no_day`, `tests/timetable.rs::weeks_alternate_across_the_new_year_and_hours_ignore_clock_changes` |
| Q07 | Restauration locale | #42 | stockage | automatisé | `tests/backup.rs::another_computer_gets_the_same_dates_scores_texts_and_links`, `tests/backup.rs::a_failure_in_the_middle_of_a_restore_writes_nothing`, `tests/maintenance.rs::a_backup_restores_maintenance_cycles` |
| Q08 | Mouvement réduit | #20, #38 | interface | automatisé | `desktop/src/tests.rs::reduced_motion_updates_the_day_at_once` |
| Q09 | Conflit entre appareils | #44 | intégration | automatisé | `tests/sync.rs::different_results_wait_for_a_choice_then_give_one_score_and_one_date`, `sync/tests/service.rs::two_devices_disagree_then_one_choice_gives_the_same_score_and_date` |
| Q10 | Recette à l'écran, à l'œil et à l'oreille (R38, R51, R37) | #37, #38, #51 | interface | en attente | Se fait à la main sur un ordinateur |
