//! Menu par rubriques, onglets, bascule du thème et boutons indisponibles (#51).
use super::*;
use crate::screens::{self, TOPICS};

fn one_profile() -> Folder {
    let folder = Folder::new();
    folder.session().create(details("Alix")).unwrap();
    folder
}

#[track_caller]
fn focus_inside(w: &mut VisualTestContext, width: f32, height: f32) {
    w.run_until_parked();
    let at = w.debug_bounds("focus").expect("contrôle atteint");
    let inside = at.top() >= px(0.) && at.left() >= px(0.);
    assert!(
        inside && at.bottom() <= px(height) && at.right() <= px(width),
        "{:?} {at:?}",
        focused(w)
    );
}

#[gpui::test]
async fn every_screen_opens_from_its_topic_and_tab(cx: &mut TestAppContext) {
    let folder = one_profile();
    let (state, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    let all = screens::sections();
    for topic in TOPICS.iter().flat_map(|(_, topics)| topics.iter()) {
        for id in topic.sections {
            choose(w, topic.title);
            if topic.sections.len() > 1 {
                let section = all.iter().find(|section| section.id == *id).unwrap();
                choose(w, section.title);
            }
            w.run_until_parked();
            assert_eq!(state.read_with(w, |s, _| s.on_screen()), *id);
        }
    }
}

#[gpui::test]
async fn the_shown_topic_and_tab_are_told_to_screen_readers(cx: &mut TestAppContext) {
    let folder = one_profile();
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    open_in(w, "Réglages", "Plafonds");
    let tree = tree(w);
    let nodes = tree["nodes"].as_object().unwrap().values();
    let tabs: Vec<_> = nodes
        .filter(|node| node["aria"]["selected"].as_bool() == Some(true))
        .map(|node| node["aria"]["label"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(tabs.len(), 2, "{tabs:?}");
    for name in ["Réglages", "Plafonds"] {
        assert!(tabs.iter().any(|tab| tab == name), "{tabs:?}");
    }
    // Sans écran derrière, aucune entrée.
    let shown = shown(w);
    for absent in ["Agenda", "Écho"] {
        assert!(!shown.iter().any(|s| s == absent), "{absent}");
    }
}

#[gpui::test]
async fn the_sun_and_moon_switch_is_remembered(cx: &mut TestAppContext) {
    let folder = one_profile();
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    let saved = || {
        let session = folder.session();
        session.current().unwrap().details.preferences.theme
    };
    assert_eq!(saved(), Theme::Dark);
    choose(w, "Passer au thème clair");
    assert_eq!(saved(), Theme::Light);
    // Le clavier reste sur la bascule, qui annonce l'autre sens.
    assert_eq!(focused(w).as_deref(), Some("Passer au thème sombre"));
    // L'écran Affichage dit la même chose.
    open_in(w, "Réglages", "Affichage");
    sees(w, &["Clair = True"]);
    let (state, mut again) = launch(&folder, cx).await;
    assert_eq!(state.read_with(&again, |s, _| s.theme()), Theme::Light);
    choose(&mut again, "Passer au thème sombre");
    assert_eq!(saved(), Theme::Dark);
}

#[gpui::test]
async fn an_unavailable_button_keeps_its_place_and_does_nothing(cx: &mut TestAppContext) {
    let folder = one_profile();
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    choose(w, "Statistiques");
    let period = |w: &mut VisualTestContext| {
        let shown = shown(w);
        shown.into_iter().find(|s| s.starts_with("Du ")).unwrap()
    };
    let before = period(w);
    choose(w, "Période suivante");
    assert_eq!(focused(w).as_deref(), Some("Période suivante"));
    assert_eq!(period(w), before);
    let tree = tree(w);
    let node = &tree["nodes"][tree["gpui_focus"].as_str().unwrap()];
    assert_eq!(node["aria"]["description"].as_str(), Some("Indisponible"));
}

/// Tout le menu et les onglets se parcourent, dans la plus petite fenêtre et au double.
#[gpui::test]
async fn the_menu_and_tabs_stay_on_screen_when_small_and_zoomed(cx: &mut TestAppContext) {
    let folder = one_profile();
    let (state, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    open_in(w, "Réglages", "Affichage");
    for (width, height, zoom) in [(420., 420., 200), (1180., 760., 200), (420., 620., 100)] {
        command(w, "0");
        w.simulate_resize(size(px(width), px(height)));
        while state.read_with(w, |s, _| s.zoom_percent()) < zoom {
            command(w, "=");
        }
        for name in ["Passer au thème", "Évaluations", "Réglages", "Sauvegarde"] {
            reach(w, name);
            focus_inside(w, width, height);
        }
    }
}

/// Une ligne montre le chapitre, sa précision et son étape, et dit tout d'un seul tenant.
#[gpui::test]
async fn a_structured_line_is_read_as_one_sentence(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-20", "");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    choose(w, "Planning");
    let shown = shown(w);
    let lines = shown.iter().filter(|s| s.contains("cours du 20/12/2026"));
    let lines: Vec<_> = lines.filter(|s| s.starts_with('J')).collect();
    assert_eq!(lines.len(), 1, "{shown:#?}");
    assert!(lines[0].contains(" · ") && lines[0].contains("en retard de"));
}

/// Seule dans une carte, une ligne ne s'étire pas en hauteur.
#[gpui::test]
async fn a_structured_line_stays_compact(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-24", "");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    sees(w, &["Prochaines échéances"]);
    let line = w.debug_bounds("ligne-prochain-0").expect("ligne affichée");
    assert!(line.size.height <= px(60.), "{line:?}");
    assert!(line.size.width >= px(600.), "{line:?}");
}
