//! Menu par rubriques, onglets, bascule du thème et boutons indisponibles (#51).
use super::*;
use crate::{
    labels,
    screens::{self, TOPICS},
    ui::controls::PLACES,
};
use memora::domain::support::{Filter, Kind};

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
    sees(w, &["Agenda"]);
    assert!(
        !TOPICS
            .iter()
            .flat_map(|(_, topics)| topics.iter())
            .any(|t| t.title == "Écho")
    );
    choose(w, "Agenda");
    sees(w, &["Cette semaine", "Aucun cours ni évaluation."]);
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

/// Aucun texte ne sort de la fenêtre ni ne se réduit à une colonne de lettres, sur aucun
/// écran, à la plus petite largeur et au plus grand zoom.
#[gpui::test]
async fn every_text_fits_when_small_and_zoomed(cx: &mut TestAppContext) {
    let folder = Folder::new();
    super::gallery::fill(&folder);
    let (state, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    // Très haute : ce qui est hors de la vue n'est pas mesuré.
    w.simulate_resize(size(px(420.), px(12_000.)));
    while state.read_with(w, |s, _| s.zoom_percent()) < 200 {
        command(w, "=");
    }
    let mut seen = 0;
    for section in screens::sections() {
        w.update(|_, cx| state.update(cx, |s, cx| s.visit(section.id, cx)));
        w.run_until_parked();
        PLACES.take();
        w.update(|window, _| window.refresh());
        w.run_until_parked();
        let texts = PLACES.take();
        assert!(texts.iter().any(|(text, _)| text == section.title));
        seen += texts.len();
        for (text, at) in texts {
            assert!(
                at.left() >= px(0.) && at.right() <= px(420.),
                "{} : « {text} » {at:?}",
                section.title
            );
            // Un texte court peut être étroit, pas un texte sur plus de dix lignes.
            let column = at.size.height > at.size.width * 4.;
            assert!(!column, "{} : « {text} » {at:?}", section.title);
        }
    }
    assert!(seen > 100, "{seen}");
}

/// Ce que l'élève voit est contenu dans ce que dit le lecteur d'écran.
#[gpui::test]
async fn what_a_line_shows_is_also_said(_: &mut TestAppContext) {
    let folder = Folder::new();
    super::gallery::fill(&folder);
    let session = folder.session();
    let check = |shown: &[&str], said: &str| {
        for part in shown.iter().flat_map(|text| text.split(" · ")) {
            // « terminé, 77 % » et « faite » se disent autrement.
            let part = part.trim_start_matches("terminé, ").trim_end_matches('.');
            let said = said.to_lowercase();
            assert!(said.contains(&part.to_lowercase()), "« {part} » : {said}");
        }
    };
    let agenda = session.agenda().unwrap();
    let days = agenda.upcoming.iter().flat_map(|day| &day.entries);
    let mut lines = 0;
    for entry in days.chain(&agenda.done) {
        let title = &entry.card.chapter_title;
        let step = labels::step(entry.step);
        let detail = labels::entry_detail(entry);
        check(&[title, &step, &detail], &labels::entry(entry));
        lines += 1;
    }
    for group in &agenda.groups {
        let (title, detail) = labels::group_lines(group);
        check(&[&title, &detail], &labels::group(group));
        lines += 1;
    }
    assert!(lines > 6 && !agenda.done.is_empty() && !agenda.groups.is_empty());
    for kind in [Kind::Card, Kind::Sheet] {
        let found = session.library(kind, &Filter::default()).unwrap().supports;
        assert!(!found.is_empty());
        for support in found {
            let (title, sort) = labels::support_lines(&support.face);
            check(&[&title, sort], &labels::support(&support.face));
        }
    }
}

#[gpui::test]
async fn a_preparation_shows_what_it_says(_: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let session = folder.session();
    prepare_exam(&folder, &session, "2026-12-24");
    let agenda = session.agenda().unwrap();
    let found = &agenda.preparations[0];
    let (shown, said) = (
        labels::preparation_detail(found),
        labels::preparation(found),
    );
    assert!(
        shown.starts_with("Maths · contrôle du 24/12/2026."),
        "{shown}"
    );
    assert!(
        shown.contains("reste à faire : lui seul fait avancer"),
        "{shown}"
    );
    assert!(
        said.ends_with(shown.trim_start_matches("Maths · ")),
        "{said}"
    );
}

#[gpui::test]
async fn the_groups_of_the_menu_are_named(cx: &mut TestAppContext) {
    let folder = one_profile();
    let (_, mut window) = launch(&folder, cx).await;
    let shown = shown(&mut window);
    for (name, _) in &TOPICS {
        assert!(shown.iter().any(|s| s == name), "{name}");
    }
}

/// Le filtre suit l'élève d'une bibliothèque à l'autre, et s'oublie ailleurs.
#[gpui::test]
async fn cards_and_sheets_share_their_filter(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    choose(w, "Flashcards");
    sees(w, &["Toutes les matières = True"]);
    choose(w, "Maths");
    for library in ["Fiches mémo", "Flashcards"] {
        choose(w, library);
        sees(w, &["Maths = True"]);
    }
    choose(w, "Planning");
    choose(w, "Flashcards");
    sees(w, &["Toutes les matières = True"]);
}

/// Le filtre d'un profil ne passe pas au suivant, même sans quitter la bibliothèque.
#[gpui::test]
async fn the_shared_filter_does_not_follow_to_another_profile(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let mut session = folder.session();
    let alix = session.current().unwrap().id.clone();
    session.create(details("Noé")).unwrap();
    let noe = session.current().unwrap().id.clone();
    session.switch(&alix).unwrap();
    drop(session);

    let (state, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    choose(w, "Flashcards");
    choose(w, "Maths");
    let chosen = |w: &mut VisualTestContext| state.read_with(w, |s, _| s.shelf.clone());
    assert_ne!(chosen(w), Filter::default());
    w.update(|_, cx| state.update(cx, |s, cx| s.switch(&noe, cx)));
    w.run_until_parked();
    assert_eq!(chosen(w), Filter::default());
    // Revenir au premier profil ne le retrouve pas non plus.
    w.update(|_, cx| state.update(cx, |s, cx| s.switch(&alix, cx)));
    w.run_until_parked();
    choose(w, "Flashcards");
    sees(w, &["Toutes les matières = True"]);
}

/// Les deux saisies commencées sont retrouvées.
#[gpui::test]
async fn a_card_and_a_sheet_can_be_started_together(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    choose(w, "Flashcards");
    choose(w, "Nouvelle carte");
    write(w, "Recto", "Capitale");
    choose(w, "Fiches mémo");
    choose(w, "Nouvelle fiche");
    write(w, "Titre", "Résumé");
    choose(w, "Flashcards");
    sees(w, &["Recto = Capitale"]);
    // La bascule du thème ne touche pas à la saisie (R51-4).
    choose(w, "Passer au thème clair");
    sees(w, &["Recto = Capitale"]);
    choose(w, "Fiches mémo");
    sees(w, &["= Résumé"]);
}

/// Chaque J se lit en une seule phrase, avec son retard.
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
