//! La mascotte (#34) : où elle paraît, ce qu'elle dit, et l'écran sans elle.
use super::*;
use crate::ui::mascot::MOVE;
use std::time::Duration;

const ANY: &str = "La mascotte de Memora";
const SMILE: &str = "La mascotte de Memora sourit.";
const HELP: &str = "La mascotte de Memora tend une étoile pour t’éclairer.";
const JOY: &str = "La mascotte de Memora saute de joie, les bras levés.";
const REST: &str = "dessin-mascotte-victoire-nuit";
const JUMP: &str = "dessin-mascotte-victoire-nuit-mouvement";

/// Le cours de `with_course`, `failures` échecs de suite après son J0, un J1 à faire.
pub(super) fn failing(folder: &Folder, failures: usize) {
    with_course(folder, "2026-12-23", "Somme");
    let session = folder.session();
    pass_bubble(&session, 100);
    for _ in 0..failures {
        pass_days(1);
        pass_bubble(&session, 20);
    }
    pass_days(1);
}

fn finish(w: &mut VisualTestContext) {
    choose(w, "Commencer");
    w.simulate_keystrokes("end");
    choose(w, "Confirmer 100 %");
    choose(w, "J terminé");
    choose(w, "Revenir à Aujourd’hui");
}

fn wait(w: &mut VisualTestContext, time: Duration) {
    w.executor().advance_clock(time);
    w.run_until_parked();
}

/// Sans J à faire, l'accueil a la mascotte ; dès qu'un J attend, elle laisse la place.
#[gpui::test]
async fn it_welcomes_then_makes_room_for_reviews(cx: &mut TestAppContext) {
    let folder = Folder::new();
    folder.session().create(details("Alix")).unwrap();
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    sees(w, &[SMILE, "Bienvenue !"]);
    add_course(&folder.session(), "Maths", "Fractions", "2026-12-23", "");
    come_back(w, 0);
    sees(w, &["Commencer"]);
    misses(w, ANY);
}

/// Un J en retard n'attire aucune remarque, un jour vide n'est pas une victoire.
#[gpui::test]
async fn lateness_and_empty_days_are_not_judged(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-20", "");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    sees(w, &["en retard"]);
    misses(w, ANY);

    pass_bubble(&folder.session(), 100);
    pass_days(-1);
    let later = Folder::new();
    with_course(&later, "2026-12-24", "");
    let (_, mut window) = launch(&later, cx).await;
    sees(&mut window, &["Rien à faire aujourd’hui.", SMILE]);
}

#[gpui::test]
async fn one_failure_says_nothing_and_the_third_offers_help(cx: &mut TestAppContext) {
    for (before, offered) in [(0, false), (1, false), (2, true), (3, false)] {
        NOW.set(NOON);
        let folder = Folder::new();
        failing(&folder, before);
        let (_, mut window) = launch(&folder, cx).await;
        let w = &mut window;
        choose(w, "Commencer");
        sees(w, &["La mascotte de Memora se concentre", "De quoi te"]);
        w.simulate_keystrokes("shift-right");
        choose(w, "Confirmer 10 %");
        if offered {
            sees(w, &[HELP, "Trois essais sous le seuil"]);
            // L'aide fermée l'emporte avec elle.
            choose(w, "Fermer l’aide");
        }
        misses(w, ANY);
        choose(w, "J terminé");
        sees(w, &["Score : 10 %."]);
        misses(w, ANY);
    }
}

#[gpui::test]
async fn it_moves_once_when_the_day_ends_then_rests(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    w.update(|window, _| window.activate_window());
    finish(w);
    misses(w, JOY);
    land(w);
    sees(w, &[JOY, "Bravo"]);
    wait(w, MOVE / 2);
    assert!(w.debug_bounds(JUMP).is_some());
    let place = w.debug_bounds(JUMP).unwrap().size;
    wait(w, MOVE);
    assert!(w.debug_bounds(JUMP).is_none());
    assert_eq!(w.debug_bounds(REST).unwrap().size, place);
    // Revue plus tard, la même journée ne la fait plus sauter.
    command(w, "2");
    command(w, "1");
    sees(w, &[JOY]);
    wait(w, MOVE / 2);
    assert!(w.debug_bounds(JUMP).is_none() && w.debug_bounds(REST).is_some());
}

/// Fenêtre inactive : le mouvement s'arrête net, et ne reprend pas au retour.
#[gpui::test]
async fn an_inactive_window_stops_it(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    w.update(|window, _| window.activate_window());
    finish(w);
    land(w);
    wait(w, MOVE / 2);
    assert!(w.debug_bounds(JUMP).is_some());
    w.deactivate_window();
    assert!(w.debug_bounds(JUMP).is_none() && w.debug_bounds(REST).is_some());
    w.update(|window, _| window.activate_window());
    wait(w, MOVE / 2);
    assert!(w.debug_bounds(JUMP).is_none() && w.debug_bounds(REST).is_some());
}

#[gpui::test]
async fn reduced_motion_keeps_it_still(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    w.update(|_, cx| cx.set_reduce_motion(true));
    finish(w);
    sees(w, &[JOY]);
    for _ in 0..4 {
        wait(w, MOVE / 4);
        assert!(w.debug_bounds(JUMP).is_none() && w.debug_bounds(REST).is_some());
    }
}

/// Masquée, tout le parcours se fait pareil, de l'accueil à la fin de journée.
#[gpui::test]
async fn hidden_it_blocks_nothing_and_leaves_no_gap(cx: &mut TestAppContext) {
    let folder = Folder::new();
    folder.session().create(details("Alix")).unwrap();
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    sees(w, &[SMILE]);
    open_in(w, "Réglages", "Affichage");
    sees(w, &["Affichée = True", "Masquée = False"]);
    choose(w, "Masquée");
    sees(w, &["Masquée = True"]);
    assert!(!folder.session().mascot_shown().unwrap());
    command(w, "1");
    sees(w, &["Bienvenue !"]);
    misses(w, ANY);
    // L'icône de la rubrique reprend sa place.
    assert!(w.debug_bounds("dessin-mes-cours").is_some());

    failing_again(&folder);
    come_back(w, 0);
    choose(w, "Commencer");
    misses(w, ANY);
    w.simulate_keystrokes("shift-right");
    choose(w, "Confirmer 10 %");
    sees(w, &["Trois essais sous le seuil"]);
    misses(w, ANY);
    choose(w, "J terminé");
    choose(w, "Revenir à Aujourd’hui");
    land(w);
    sees(w, &["Bravo"]);
    misses(w, ANY);

    // Chaque profil a son choix.
    folder.session().create(details("Noé")).unwrap();
    let (_, mut other) = launch(&folder, cx).await;
    sees(&mut other, &[SMILE]);
}

/// Deux échecs de suite dans le profil ouvert, un troisième J1 à faire.
fn failing_again(folder: &Folder) {
    let session = folder.session();
    add_course(&session, "Maths", "Fractions", "2026-12-23", "Somme");
    pass_bubble(&session, 100);
    for _ in 0..2 {
        pass_days(1);
        pass_bubble(&session, 20);
    }
    pass_days(1);
}

/// Sa contrariété va aux données illisibles, et « Réessayer » reste là.
#[gpui::test]
async fn it_only_worries_about_memora_itself(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let db = rusqlite::Connection::open(folder.0.join(FILE)).unwrap();
    db.execute_batch("ALTER TABLE cycle_results RENAME TO ailleurs")
        .unwrap();
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    sees(w, &["La mascotte de Memora réfléchit", "Réessayer"]);
}

/// Au plus grand zoom, dans la plus petite fenêtre, elle ne sort pas de l'écran.
#[gpui::test]
async fn it_fits_the_smallest_window(cx: &mut TestAppContext) {
    let folder = Folder::new();
    failing(&folder, 2);
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    w.update(|_, cx| cx.set_reduce_motion(true));
    w.simulate_resize(size(px(420.), px(2400.)));
    for _ in 0..8 {
        command(w, "=");
    }
    choose(w, "Commencer");
    w.simulate_keystrokes("shift-right");
    choose(w, "Confirmer 10 %");
    sees(w, &[HELP]);
    let place = w.debug_bounds("dessin-mascotte-aide-nuit").unwrap();
    assert!(
        place.left() >= px(0.) && place.right() <= px(420.),
        "{place:?}"
    );
    assert_eq!(place.size.width, place.size.height);
}

/// Au centre d'Aujourd'hui, elle ne pousse rien sur l'anneau : la mascotte et le texte tiennent
/// dans le cercle, coins compris, à toutes les tailles.
#[gpui::test]
async fn it_never_overflows_the_centre(cx: &mut TestAppContext) {
    for (prepared, sizes) in [(false, [64, 112]), (true, [64, 64])] {
        let folder = Folder::new();
        with_course(&folder, "2026-12-23", "");
        if prepared {
            prepare_exam(&folder, &folder.session(), "2026-12-24");
        }
        let (_, mut window) = launch(&folder, cx).await;
        let w = &mut window;
        finish(w);
        land(w);
        sees(w, &["Bravo"]);
        let (drawing, spare) = if prepared {
            sees(w, &["1 préparation reste à faire."]);
            // Une ligne de réserve : à plusieurs, le texte s'allonge un peu.
            ("dessin-mascotte-neutre-nuit", 20.)
        } else {
            (REST, 0.)
        };
        let mut seen = std::collections::BTreeSet::new();
        for step in 0..140 {
            // Menu à côté ou au-dessus : les diamètres ne se suivent pas pareil.
            let width = if step % 2 == 0 { 1180. } else { 820. };
            w.simulate_resize(size(px(width), px(560. + 3. * step as f32)));
            tree(w);
            let (Some(content), Some(mascot)) =
                (w.debug_bounds("centre-contenu"), w.debug_bounds(drawing))
            else {
                continue; // en liste, ou sans elle
            };
            let disc = w.debug_bounds("centre").unwrap();
            let height = f32::from(content.size.height) + spare;
            let corner = f32::from(content.size.width).hypot(height) / 2.;
            // L'anneau fait 9 px.
            let radius = f32::from(disc.size.width) / 2. - 9.;
            assert!(
                corner <= radius,
                "{prepared} {:?} {:?}",
                disc.size,
                content.size
            );
            seen.insert(f32::from(mascot.size.width) as i32);
        }
        assert!(
            seen.iter().eq(&std::collections::BTreeSet::from(sizes)),
            "{seen:?}"
        );
    }
}

/// Déjà jouée, la fête ne recommence pas quand la fenêtre passe du centre à la liste.
#[gpui::test]
async fn resizing_does_not_replay_the_end(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    w.update(|window, _| window.activate_window());
    finish(w);
    land(w);
    wait(w, MOVE / 2);
    assert!(w.debug_bounds(JUMP).is_some());
    wait(w, MOVE);
    for (width, height) in [(420., 420.), (1180., 760.)] {
        w.simulate_resize(size(px(width), px(height)));
        wait(w, MOVE / 2);
        assert!(w.debug_bounds(JUMP).is_none() && w.debug_bounds(REST).is_some());
    }
}
