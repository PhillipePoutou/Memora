//! Cartes, textes à trous et fiches : bibliothèques, accès depuis une séance, saisie.
use super::*;
use memora::domain::support::{Answer, Face, Filter, Kind, Support};

const WORD: &str = if cfg!(target_os = "macos") {
    "alt-shift-left"
} else {
    "ctrl-shift-left"
};

pub(super) fn course(session: &Session) -> (Target, Target, memora::domain::subject::SubjectId) {
    let catalog = session.catalog().unwrap();
    let (subject, chapters) = &catalog[0];
    let (chapter, courses) = &chapters[0];
    (
        Target::Chapter(chapter.id.clone()),
        Target::Course(courses[0].id.clone()),
        subject.id.clone(),
    )
}

pub(super) fn add(session: &Session, content: Content, links: Vec<Target>) -> Support {
    let (_, _, subject_id) = course(session);
    let draft = Draft {
        subject_id,
        deck_id: None,
        content,
        links,
    };
    session.create_support(draft).unwrap()
}

pub(super) fn card(front: &str, back: &str) -> Content {
    Content::Card {
        front: front.into(),
        back: back.into(),
    }
}

pub(super) fn library(session: &Session, kind: Kind) -> Vec<Support> {
    session.library(kind, &Filter::default()).unwrap().supports
}

pub(super) fn offset(window: &mut VisualTestContext) -> Pixels {
    window.run_until_parked();
    window.update(|_, cx| cx.global::<PageScroll>().handle.offset().y)
}

fn turning(window: &mut VisualTestContext) -> bool {
    window.debug_bounds("retournement").is_some()
}

#[gpui::test]
async fn a_back_is_hidden_until_the_card_is_turned(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    add(&folder.session(), card("Allemagne", "Berlin"), Vec::new());
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    choose(w, "Cartes et fiches");
    sees(w, &["Carte : Allemagne"]);
    misses(w, "Berlin");
    choose(w, "Carte : Allemagne");
    assert_eq!(focused(w).as_deref(), Some("Retourner la carte"));
    sees(w, &["Recto", "Allemagne"]);
    misses(w, "Berlin");

    press(w, "enter");
    sees(w, &["Verso", "Berlin"]);
    assert!(turning(w));
    assert_eq!(focused(w).as_deref(), Some("Revenir au recto"));
    press(w, "space");
    misses(w, "Berlin");

    // Quittée retournée, elle ne se retrouve pas ainsi.
    press(w, "enter");
    command(w, "1");
    choose(w, "Cartes et fiches");
    sees(w, &["Carte : Allemagne"]);
    misses(w, "Berlin");

    // Moins d'animations : le verso arrive d'un coup.
    w.update(|_, cx| cx.set_reduce_motion(true));
    choose(w, "Carte : Allemagne");
    press(w, "enter");
    sees(w, &["Berlin"]);
    assert!(!turning(w));
}

#[gpui::test]
async fn a_card_is_written_and_corrected_with_the_keyboard(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    choose(w, "Cartes et fiches");
    choose(w, "Nouvelle carte");
    // Le clavier attend sur le recto, où Entrée passe à la ligne sans valider.
    assert_eq!(focused(w).as_deref(), Some("Recto = "));
    w.simulate_input("Allemagne");
    w.simulate_keystrokes("enter");
    w.simulate_input("capitale ?");
    assert!(library(&folder.session(), Kind::Card).is_empty());
    write(w, "Verso", "Bonn");
    write(w, "Nouveau paquet", "Europe");
    choose(w, "Chapitre : Fractions");
    choose(w, "Enregistrer");
    sees(w, &["Carte ajoutée."]);
    misses(w, "Bonn");

    let session = folder.session();
    let saved = library(&session, Kind::Card).remove(0);
    let front = "Allemagne\ncapitale ?".to_owned();
    assert_eq!(saved.face, Face::Card { front });
    assert_eq!(saved.links, [course(&session).0]);
    assert!(saved.deck_id.is_some());

    reach(w, "Modifier la carte");
    press(w, "enter");
    assert_eq!(focused(w).as_deref(), Some("Recto = Allemagne\ncapitale ?"));
    reach(w, "Verso");
    w.simulate_keystrokes("backspace backspace backspace backspace");
    w.simulate_input("Berlin");
    choose(w, "Enregistrer");
    sees(w, &["Carte modifiée."]);
    let back = session.reveal(&saved.id).unwrap();
    assert_eq!(back, Answer::Back("Berlin".into()));
}

#[gpui::test]
async fn a_long_text_keeps_its_layout_and_gaps(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let lines: Vec<String> = (1..=30)
        .map(|i| format!("Ligne {i}, assez longue pour passer à la ligne dans une fenêtre."))
        .collect();
    let start = format!("{}\n  La capitale est ", lines.join("\n"));
    let (middle, end) = (".\nSon fleuve est la ", ".");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    choose(w, "Cartes et fiches");
    choose(w, "Nouvelle carte");
    choose(w, "Texte à trous");
    write(
        w,
        "Texte entier",
        &format!("{start}Paris{middle}Seine{end}"),
    );
    // Sans sélection, rien n'est masqué ni enregistré.
    choose(w, "Masquer la sélection");
    sees(w, &["Sélectionne d’abord le texte à masquer"]);
    w.simulate_keystrokes(&format!("left {WORD}"));
    reach(w, "Masquer la sélection");
    let scrolled = offset(w);
    press(w, "enter");
    // La page reste sur le passage masqué, au lieu de revenir au début du texte.
    let moved = (offset(w) - scrolled).abs();
    assert!(moved < px(300.), "{moved:?}");
    sees(w, &["1 trou.", "Démasquer « Seine »"]);
    reach(w, "Texte entier");
    w.simulate_keystrokes(&format!("home left left {WORD}"));
    choose(w, "Masquer la sélection");
    sees(w, &["2 trous.", "Démasquer « Paris »"]);
    choose(w, "Enregistrer");
    sees(
        w,
        &["Carte ajoutée.", "Ligne 30", "La capitale est [trou]."],
    );
    misses(w, "Paris");
    misses(w, "Seine");

    choose(w, "Montrer les solutions");
    sees(w, &["Solutions : Paris ; Seine.", "La capitale est Paris."]);
    choose(w, "Masquer les solutions");
    misses(w, "Seine");

    // Une phrase ajoutée à la fin ne déplace pas les trous.
    choose(w, "Modifier la carte");
    reach(w, "Texte entier");
    w.simulate_keystrokes("enter");
    w.simulate_input("Fin.");
    choose(w, "Enregistrer");
    let session = folder.session();
    let saved = library(&session, Kind::Card).remove(0);
    let text = |part: &str| Segment::Text(part.into());
    let hidden = |part: &str| Segment::Hidden(part.into());
    assert_eq!(
        session.reveal(&saved.id).unwrap(),
        Answer::Cloze(vec![
            text(&start),
            hidden("Paris"),
            text(middle),
            hidden("Seine"),
            text(&format!("{end}\nFin.")),
        ])
    );

    choose(w, "Modifier la carte");
    choose(w, "Démasquer « Paris »");
    sees(w, &["1 trou."]);
    choose(w, "Annuler");
    assert_eq!(library(&session, Kind::Card)[0].version, saved.version);
}

#[gpui::test]
async fn a_session_opens_supports_and_is_found_unchanged(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "Somme; Produit");
    let session = folder.session();
    let (_, lesson, _) = course(&session);
    add(
        &session,
        card("Numérateur ?", "En haut"),
        vec![lesson.clone()],
    );
    let sheet = Content::Sheet {
        title: "Règles".into(),
        body: "Même dénominateur.".into(),
    };
    add(&session, sheet, vec![lesson]);
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    choose(w, "J0 · Maths");
    // Avant le score, rien n'est proposé.
    misses(w, "Numérateur");
    misses(w, "Règles");
    w.simulate_keystrokes("shift-right");
    choose(w, "Confirmer 10 %");
    press(w, "space");
    sees(
        w,
        &["Somme = True", "Carte : Numérateur ?", "Fiche : Règles"],
    );

    choose(w, "Carte : Numérateur ?");
    misses(w, "En haut");
    misses(w, "Somme");
    press(w, "enter");
    sees(w, &["En haut"]);
    choose(w, "Revenir à la séance");
    assert_eq!(focused(w).as_deref(), Some("Carte : Numérateur ?"));
    sees(
        w,
        &["Score confirmé : 10 %.", "Somme = True", "Produit = False"],
    );
    misses(w, "En haut");

    choose(w, "Fiche : Règles");
    sees(w, &["Même dénominateur."]);
    choose(w, "Revenir à la séance");
    sees(w, &["Somme = True"]);
    // Ni terminé, ni noté autrement.
    let bubble = first_bubble(&session);
    let review = &bubble.sections[0].session.review;
    assert_eq!(review.score.map(|s| s.percent()), Some(10));
}

#[gpui::test]
async fn a_detached_card_stays_in_its_library(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let session = folder.session();
    let (chapter, lesson, _) = course(&session);
    add_course(&session, "Maths", "Angles", "2026-12-23", "");
    add(
        &session,
        card("Partagée", "Oui"),
        vec![chapter, lesson.clone()],
    );
    add(&session, card("Ailleurs", "Non"), Vec::new());
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    choose(w, "Cartes et fiches");
    choose(w, "Maths");
    choose(w, "Fractions, cours du 23/12/2026");
    sees(w, &["Carte : Partagée"]);
    misses(w, "Carte : Ailleurs");
    choose(w, "Carte : Partagée");
    reach(w, "Fractions, cours du 23/12/2026 = True");
    press(w, "space");
    sees(w, &["Fractions, cours du 23/12/2026 = False"]);
    reach(w, "Chapitre : Fractions = True");
    press(w, "space");
    choose(w, "Revenir à la liste");
    sees(w, &["Aucune carte ici."]);
    choose(w, "Toutes les matières");
    sees(w, &["Carte : Partagée", "Carte : Ailleurs"]);
    let kept = library(&session, Kind::Card).remove(0);
    assert!(kept.links.is_empty());
    assert_eq!(kept.version, 1);

    // Et se relie de la même façon.
    choose(w, "Carte : Partagée");
    reach(w, "Fractions, cours du 23/12/2026 = False");
    press(w, "space");
    assert_eq!(library(&session, Kind::Card)[0].links, [lesson]);
    choose(w, "Suivante");
    sees(w, &["2 sur 2", "Ailleurs"]);
}

#[gpui::test]
async fn an_unfinished_card_survives_another_screen(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    choose(w, "Cartes et fiches");
    choose(w, "Nouvelle carte");
    w.simulate_input("Commencée");
    command(w, "1");
    misses(w, "Commencée");
    choose(w, "Cartes et fiches");
    sees(w, &["Recto = Commencée"]);
    choose(w, "Annuler");
    command(w, "1");
    choose(w, "Cartes et fiches");
    sees(w, &["Aucune carte ici."]);
}

#[gpui::test]
async fn a_card_changed_elsewhere_is_not_silently_overwritten(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let session = folder.session();
    let saved = add(&session, card("Allemagne", "Bonn"), Vec::new());
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    choose(w, "Cartes et fiches");
    choose(w, "Carte : Allemagne");
    choose(w, "Modifier la carte");
    w.simulate_input(" !");
    session
        .edit_support(&saved.id, saved.version, card("Allemagne", "Berlin"))
        .unwrap();
    choose(w, "Enregistrer");
    sees(w, &["a été modifiée ailleurs", "Recto = Allemagne !"]);
    let back = |text: &str| Answer::Back(text.into());
    assert_eq!(session.reveal(&saved.id).unwrap(), back("Berlin"));
    choose(w, "Enregistrer");
    assert_eq!(session.reveal(&saved.id).unwrap(), back("Bonn"));
}

#[gpui::test]
async fn the_card_form_stays_on_screen_when_zoomed(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let (_, mut window) = launch(&folder, cx).await;
    window.simulate_resize(size(px(420.), px(420.)));
    for _ in 0..20 {
        command(&mut window, "=");
    }
    choose(&mut window, "Cartes et fiches");
    choose(&mut window, "Nouvelle carte");
    for _ in 0..16 {
        tabs(&mut window, 1);
        window.run_until_parked();
        let focused = window.debug_bounds("focus").expect("contrôle atteint");
        assert!(
            focused.top() >= px(0.) && focused.left() >= px(0.) && focused.right() <= px(420.),
            "{focused:?}"
        );
    }
}

#[gpui::test]
async fn a_notion_filters_cards_and_the_list_is_found_again(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "Somme");
    let session = folder.session();
    let library = session.library(Kind::Card, &Filter::default()).unwrap();
    let notion = library.notions[0].id.clone();
    add(
        &session,
        card("Additionner", "Plus"),
        vec![Target::Notion(notion)],
    );
    add(&session, card("Autre", "Non"), Vec::new());
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    choose(w, "Cartes et fiches");
    choose(w, "Maths");
    choose(w, "Notion : Somme");
    sees(w, &["Carte : Additionner"]);
    misses(w, "Carte : Autre");
    choose(w, "Carte : Additionner");
    sees(w, &["Notion : Somme (Fractions, 23/12/2026) = True"]);

    // Abandonner une correction ramène à la carte, puis le retour à son bouton.
    choose(w, "Modifier la carte");
    choose(w, "Annuler");
    assert_eq!(focused(w).as_deref(), Some("Retourner la carte"));
    choose(w, "Revenir à la liste");
    assert_eq!(focused(w).as_deref(), Some("Carte : Additionner"));
}
