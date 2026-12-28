//! Parcours complets au clavier, sur une vraie base dans un dossier temporaire. L'écran est
//! lu par son arbre d'accessibilité, comme le ferait un lecteur d'écran.
use crate::{
    draft,
    screens::FLIGHT,
    session::{Bubble, FILE, Limits, Problem, Session},
    state::AppState,
    ui::controls::PageScroll,
    window::{self, Shell, page_size},
};
use chrono::NaiveDate;
use gpui::{Entity, Pixels, Point, TestAppContext, VisualTestContext, px, size};
use memora::domain::{
    capacity::{Limit, Weekday},
    course::{CourseDetails, NotionDetails},
    engine::Score,
    exam::{ExamDetails, ExamKind},
    new_course::ChapterChoice,
    planning::View,
    preferences::{CardSize, Theme},
    profile::ProfileDetails,
    program::{CollegeGrade, Program},
    subject::{PALETTE, SubjectDetails},
    support::{Content, Draft, Segment},
};
use memora::{
    domain::cycle::Target,
    storage::Store,
    usecases::{exams, preparations, redistribution::Outcome, supports},
};
use serde_json::Value;
use std::{
    cell::Cell,
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
};

mod backup;
mod cards;
mod exams_and_moves;
mod gallery;
mod mascot;
mod navigation;
mod records;
mod reminders;
mod school;
mod sheets;
mod sounds;
mod subject_icons;

/// Midi UTC, le mercredi 23 décembre 2026.
const NOON: i64 = 1_798_027_200;

thread_local! {
    static NOW: Cell<i64> = const { Cell::new(NOON) };
}

fn clock() -> i64 {
    NOW.get()
}

fn pass_days(days: i64) {
    NOW.set(NOW.get() + days * 86_400);
}

struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let rank = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("memora-client-{}-{rank}", std::process::id());
        let path = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&path);
        Self(path)
    }

    fn session(&self) -> Session {
        let (session, problem) = Session::open(Some(&self.0), clock).unwrap();
        assert_eq!(problem, None);
        session
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn details(name: &str) -> ProfileDetails {
    ProfileDetails {
        name: name.into(),
        program: Some(Program::College(CollegeGrade::Troisieme)),
        establishment: None,
        time_zone: "Europe/Paris".parse().unwrap(),
        preferences: Default::default(),
    }
}

async fn launch(folder: &Folder, cx: &mut TestAppContext) -> (Entity<AppState>, VisualTestContext) {
    cx.update(window::prepare);
    let path = folder.0.clone();
    let opened = cx
        .update(|cx| {
            cx.open_window(Default::default(), |window, cx| {
                gpui::AppContext::new(cx, |cx| Shell::new(Some(path), clock, window, cx))
            })
        })
        .await
        .unwrap();
    let mut cx = VisualTestContext::from_window(opened.into(), cx);
    cx.simulate_resize(size(px(1180.), px(760.)));
    cx.simulate_accessibility_activation();
    let state = opened.root(&mut cx).unwrap();
    let state = state.read_with(&cx, |shell, _| shell.state().clone());
    (state, cx)
}

fn tabs(cx: &mut VisualTestContext, count: usize) {
    for _ in 0..count {
        cx.simulate_keystrokes("tab");
    }
}

/// Appuie puis relâche, comme une vraie touche.
fn press(cx: &mut VisualTestContext, key: &'static str) {
    let keystroke = gpui::Keystroke::parse(key).unwrap();
    cx.simulate_event(gpui::KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(gpui::KeyUpEvent { keystroke });
}

/// Une touche avec Cmd sur macOS, Ctrl ailleurs.
fn command(cx: &mut VisualTestContext, key: &str) {
    let modifier = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    cx.simulate_keystrokes(&format!("{modifier}-{key}"));
}

fn tree(cx: &mut VisualTestContext) -> Value {
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let json = cx.update(|window, _| window.debug_a11y_tree_json());
    serde_json::from_str(&json.expect("arbre d'accessibilité")).unwrap()
}

/// Nom, et valeur ou état, de tout ce qui est affiché, sans espace insécable.
fn shown(cx: &mut VisualTestContext) -> Vec<String> {
    let tree = tree(cx);
    let nodes = tree["nodes"].as_object().unwrap().values();
    nodes.filter_map(|node| described(&node["aria"])).collect()
}

fn described(aria: &Value) -> Option<String> {
    let label = aria["label"].as_str()?;
    let state = aria["value"].as_str().or(aria["toggled"].as_str());
    let state = state.map_or(String::new(), |state| format!(" = {state}"));
    Some(format!("{label}{state}").replace('\u{a0}', " "))
}

/// Vérifie que chaque texte est affiché, au moins comme partie d'un autre.
#[track_caller]
fn sees(cx: &mut VisualTestContext, texts: &[&str]) {
    let shown = shown(cx);
    for text in texts {
        let found = shown.iter().any(|s| s.contains(text));
        assert!(found, "« {text} » absent de {shown:#?}");
    }
}

#[track_caller]
fn misses(cx: &mut VisualTestContext, text: &str) {
    let shown = shown(cx);
    assert!(!shown.iter().any(|s| s.contains(text)), "{shown:#?}");
}

/// Vérifie un nom et sa valeur en entier, par exemple un champ vidé.
#[track_caller]
fn sees_exactly(cx: &mut VisualTestContext, text: &str) {
    let shown = shown(cx);
    assert!(shown.iter().any(|s| s == text), "{shown:#?}");
}

fn focused(cx: &mut VisualTestContext) -> Option<String> {
    let tree = tree(cx);
    let node = tree["gpui_focus"].as_str()?;
    described(&tree["nodes"][node]["aria"])
}

/// Avance avec Tab jusqu'au contrôle dont le nom commence ainsi.
#[track_caller]
fn reach(cx: &mut VisualTestContext, name: &str) {
    let mut seen = Vec::new();
    for _ in 0..60 {
        let at = focused(cx).unwrap_or_default();
        if at.starts_with(name) {
            return;
        }
        seen.push(at);
        tabs(cx, 1);
    }
    panic!("« {name} » hors d'atteinte : {seen:#?}");
}

#[track_caller]
fn choose(cx: &mut VisualTestContext, name: &str) {
    reach(cx, name);
    press(cx, "enter");
}

/// Ouvre une rubrique du menu, puis un de ses écrans.
#[track_caller]
fn open_in(cx: &mut VisualTestContext, topic: &str, screen: &str) {
    choose(cx, topic);
    choose(cx, screen);
}

#[track_caller]
fn write(cx: &mut VisualTestContext, field: &str, text: &str) {
    reach(cx, field);
    cx.simulate_input(text);
}

fn name(state: &Entity<AppState>, cx: &VisualTestContext) -> Option<String> {
    state.read_with(cx, |s, _| s.profile().map(|p| p.details.name.clone()))
}

#[gpui::test]
async fn a_profile_is_created_and_found_again_without_a_mouse(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let (state, mut window) = launch(&folder, cx).await;
    assert_eq!(name(&state, &window), None);

    tabs(&mut window, 1);
    window.simulate_input("Zoé");
    tabs(&mut window, 1);
    press(&mut window, "space"); // Collège
    tabs(&mut window, 7); // trois autres niveaux, puis 6e, 5e, 4e, 3e
    press(&mut window, "enter");
    tabs(&mut window, 1);
    window.simulate_input("Collège fictif");
    window.simulate_keystrokes("enter");

    let session = folder.session();
    let saved = session.current().unwrap();
    assert_eq!(saved.details.name, "Zoé");
    assert_eq!(
        saved.details.program,
        Some(Program::College(CollegeGrade::Troisieme))
    );
    assert_eq!(
        saved.details.establishment.as_deref(),
        Some("Collège fictif")
    );
    assert_eq!(name(&state, &window).as_deref(), Some("Zoé"));
}

#[gpui::test]
async fn an_incomplete_profile_is_explained_and_not_written(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let (state, mut window) = launch(&folder, cx).await;
    let notice = |window: &VisualTestContext| {
        state.read_with(window, |s, _| s.notice().map(|n| n.text.to_string()))
    };
    tabs(&mut window, 1);
    window.simulate_keystrokes("enter");
    assert_eq!(
        notice(&window).as_deref(),
        Some("Le nom du profil est vide.")
    );
    window.simulate_input("Zoé");
    window.simulate_keystrokes("enter");
    assert_eq!(
        notice(&window).as_deref(),
        Some("Le niveau n'est pas renseigné.")
    );
    assert!(folder.session().profiles().is_empty());
}

#[gpui::test]
async fn preferences_follow_their_profile(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let mut session = folder.session();
    session.create(details("Alix")).unwrap();
    session.create(details("Noé")).unwrap();
    drop(session);

    let (state, mut window) = launch(&folder, cx).await;
    assert_eq!(name(&state, &window).as_deref(), Some("Noé"));
    open_in(&mut window, "Réglages", "Affichage");
    choose(&mut window, "Clair");
    choose(&mut window, "Grande");
    let preferences = state.read_with(&window, |s, _| s.preferences());
    assert_eq!(preferences.theme, Theme::Light);
    assert_eq!(preferences.card_size, CardSize::Large);

    let mut session = folder.session();
    assert_eq!(session.current().unwrap().details.preferences, preferences);
    let alix = session.profiles()[0].id.clone();
    session.switch(&alix).unwrap();
    let details = &session.current().unwrap().details;
    assert_eq!(details.preferences, Default::default());
}

#[gpui::test]
async fn every_control_stays_visible_when_zoomed_in_a_small_window(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let (state, mut window) = launch(&folder, cx).await;
    window.simulate_resize(size(px(420.), px(420.)));
    window.simulate_scale_factor_change(2.);
    for _ in 0..20 {
        command(&mut window, "=");
    }
    assert_eq!(state.read_with(&window, |s, _| s.zoom_percent()), 200);
    // Deux fois le tour : nom, quatre niveaux, établissement, fuseau, création.
    for _ in 0..16 {
        tabs(&mut window, 1);
        window.run_until_parked();
        let focused = window.debug_bounds("focus").expect("contrôle atteint");
        assert!(
            focused.top() >= px(0.) && focused.bottom() <= px(420.) && focused.right() <= px(420.),
            "{focused:?}"
        );
    }
}

#[gpui::test]
async fn opening_the_form_brings_its_first_field_on_screen(cx: &mut TestAppContext) {
    let folder = Folder::new();
    folder.session().create(details("Alix")).unwrap();
    let (_, mut window) = launch(&folder, cx).await;
    window.simulate_resize(size(px(420.), px(300.)));
    open_in(&mut window, "Réglages", "Profils");
    choose(&mut window, "Nouveau profil");
    window.run_until_parked();
    let focused = window.debug_bounds("focus").expect("champ du nom");
    assert!(focused.top() >= px(0.) && focused.bottom() <= px(300.));
}

#[gpui::test]
async fn the_preview_only_counts_the_room_left_by_the_menu(cx: &mut TestAppContext) {
    let folder = Folder::new();
    folder.session().create(details("Alix")).unwrap();
    let (_, mut window) = launch(&folder, cx).await;
    let room = |window: &mut VisualTestContext| {
        window.run_until_parked();
        window.update(|window, cx| page_size(window, cx))
    };
    // Menu de 14 rem à gauche, marges de 1,5 rem et 44 px réservés à Écho.
    assert_eq!(
        room(&mut window),
        size(1180. - 224. - 48., 760. - 48. - 44.)
    );
    window.simulate_resize(size(px(420.), px(420.)));
    let small = room(&mut window);
    assert_eq!(small.width, 420. - 24.);
    assert!(small.height < 420. - 24. - 40., "{small:?}");
}

#[gpui::test]
async fn a_line_break_never_enters_a_field(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let (state, mut window) = launch(&folder, cx).await;
    tabs(&mut window, 1);
    // Une dictée ou un service du système insère le texte sans passer par « Coller ».
    window.simulate_input("Zoé\nÀ");
    tabs(&mut window, 1);
    press(&mut window, "space");
    tabs(&mut window, 4);
    press(&mut window, "space");
    tabs(&mut window, 4);
    window.simulate_keystrokes("enter");
    assert_eq!(name(&state, &window).as_deref(), Some("Zoé À"));
}

#[test]
fn a_profile_created_but_not_opened_is_not_a_failure() {
    let folder = Folder::new();
    let mut session = folder.session();
    let db = rusqlite::Connection::open(folder.0.join(FILE)).unwrap();
    db.execute_batch(
        "CREATE TRIGGER refus BEFORE INSERT ON active_profile
         BEGIN SELECT RAISE(ABORT, 'refus'); END",
    )
    .unwrap();
    let opened = session.create(details("Alix")).unwrap();
    assert!(matches!(opened, Some(Problem::Storage(_))));
    assert_eq!(session.profiles().len(), 1);
    assert!(session.current().is_none());
}

#[cfg(unix)]
#[test]
fn data_is_closed_to_other_accounts() {
    use std::os::unix::fs::PermissionsExt;
    let mode = |path: &PathBuf| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    let open_up = |path: &PathBuf, mode| {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    };
    let folder = Folder::new();
    let file = folder.0.join(FILE);
    folder.session();
    assert_eq!((mode(&folder.0), mode(&file)), (0o700, 0o600));

    // Base et dossier trop ouverts, puis dossier ouvert mais encore vide.
    open_up(&folder.0, 0o755);
    open_up(&file, 0o644);
    folder.session().create(details("Alix")).unwrap();
    assert_eq!(mode(&file), 0o600);
    fs::remove_file(&file).unwrap();
    folder.session();
    assert_eq!(mode(&file), 0o600);
}

#[gpui::test]
async fn an_unusable_database_is_reported_and_left_alone(cx: &mut TestAppContext) {
    let folder = Folder::new();
    fs::create_dir_all(&folder.0).unwrap();
    let file = folder.0.join(FILE);
    let content = "ceci n'est pas une base SQLite".repeat(50);
    fs::write(&file, &content).unwrap();
    let (state, mut window) = launch(&folder, cx).await;
    assert!(state.read_with(&window, |s, _| s.session().is_err()));
    assert_eq!(fs::read_to_string(&file).unwrap(), content);

    // Une fois la cause levée, « Réessayer » suffit.
    fs::remove_file(&file).unwrap();
    tabs(&mut window, 1);
    press(&mut window, "enter");
    assert!(state.read_with(&window, |s, _| s.session().is_ok()));
}

#[gpui::test]
async fn a_profile_created_in_another_window_appears_on_return(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let (state, mut window) = launch(&folder, cx).await;
    let known = |window: &VisualTestContext| {
        state.read_with(window, |s, _| s.session().unwrap().profiles().len())
    };
    window.deactivate_window();
    folder.session().create(details("Alix")).unwrap();
    assert_eq!(known(&window), 0);
    window.update(|window, _| window.activate_window());
    window.run_until_parked();
    assert_eq!(known(&window), 1);
}

#[test]
fn a_change_made_elsewhere_is_shown_instead_of_overwritten() {
    let folder = Folder::new();
    let mut first = folder.session();
    first.create(details("Alix")).unwrap();
    let mut second = folder.session();

    let mut light = first.current().unwrap().details.preferences.clone();
    light.theme = Theme::Light;
    first.set_preferences(light.clone()).unwrap();

    let mut large = second.current().unwrap().details.preferences.clone();
    large.card_size = CardSize::Large;
    assert_eq!(second.set_preferences(large), Err(Problem::Conflict));
    assert_eq!(second.current().unwrap().details.preferences, light);
}

/// Un profil avec une matière et un cours du `date`, son J0 à faire.
fn with_course(folder: &Folder, date: &str, notions: &str) {
    let mut session = folder.session();
    session.create(details("Alix")).unwrap();
    add_course(&session, "Maths", "Fractions", date, notions);
}

fn add_course(session: &Session, subject: &str, chapter: &str, date: &str, notions: &str) {
    let known = session.subjects().unwrap();
    let known = known.into_iter().find(|s| s.details.name == subject);
    let subject = known.unwrap_or_else(|| {
        let details = SubjectDetails::new(subject, PALETTE[0]);
        session.add_subject(details).unwrap()
    });
    let mut form = session.new_course().unwrap();
    form.subject = Some(subject.id);
    form.chapter = ChapterChoice::Titled(chapter.into());
    form.course = CourseDetails::new(date.parse().unwrap());
    let notions = draft::notions(notions).into_iter();
    form.notions = notions.map(NotionDetails::new).collect();
    session.submit_course(form).unwrap();
}

/// La bulle la plus prioritaire, ouverte comme depuis une autre fenêtre.
fn first_bubble(session: &Session) -> Bubble {
    let chapter = session.agenda().unwrap().groups[0].chapter.clone();
    session.open_bubble(&chapter).unwrap()
}

/// Note et termine tous les J de la première bulle.
fn pass_bubble(session: &Session, percent: i64) {
    let bubble = first_bubble(session);
    let score = Score::new(percent).unwrap();
    for section in &bubble.sections {
        let id = &section.session.review.id;
        session.confirm_score(&bubble.chapter, id, score).unwrap();
    }
    for section in first_bubble(session).sections {
        session.finish_review(&section.session).unwrap();
    }
}

/// Laisse un J terminé rejoindre le centre.
fn land(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.executor().advance_clock(FLIGHT);
    cx.run_until_parked();
}

/// Du premier lancement à la prochaine échéance, retrouvée après fermeture.
#[gpui::test]
async fn a_j_goes_from_a_new_profile_to_its_next_due_date_without_a_mouse(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    write(w, "Prénom", "Zoé");
    choose(w, "Collège");
    choose(w, "3e");
    choose(w, "Créer ce profil");
    sees(w, &["Bienvenue ! Commence par ajouter une matière"]);

    choose(w, "Ajouter une matière");
    sees(w, &["Aucune matière pour l’instant."]);
    choose(w, "Ajouter Mathématiques");
    // Un second appui n'ajoute pas la proposition suivante.
    press(w, "enter");
    assert_eq!(folder.session().subjects().unwrap().len(), 1);
    sees(w, &["Matière ajoutée : Mathématiques."]);
    write(w, "Nom de la matière", "Latin");
    choose(w, "Vert");
    choose(w, "Ajouter cette matière");
    sees(w, &["Matière ajoutée : Latin."]);
    sees_exactly(w, "Nom de la matière = ");

    choose(w, "Saisir un cours");
    sees(w, &["Date du cours (JJ/MM/AAAA) = 23/12/2026"]);
    choose(w, "Mathématiques");
    write(w, "Chapitre", "Fractions");
    write(w, "Description", "Pages 12 à 14");
    write(w, "Notions", "Somme ; Produit");
    choose(w, "Créer le J0");
    sees(
        w,
        &[
            "Cours enregistré. J0 prévu : aujourd’hui, mercredi 23 décembre 2026.",
            "À faire aujourd’hui (1)",
        ],
    );

    choose(w, "J0 · Mathématiques · Fractions · cours du 23/12/2026");
    // Le clavier attend déjà sur le score, et rien du cours n'est révélé.
    assert_eq!(
        focused(w).as_deref(),
        Some("Part du cours restituée de mémoire = Pas encore choisi")
    );
    sees(
        w,
        &[
            "J0 · cours du 23/12/2026 · prévu aujourd’hui",
            "Pages 12 à 14",
        ],
    );
    misses(w, "Somme");
    w.simulate_keystrokes("shift-right shift-right shift-right shift-right shift-right left");
    choose(w, "Confirmer 49 %");
    assert_eq!(focused(w).as_deref(), Some("Somme = False"));
    press(w, "space");
    choose(w, "Produit : difficile");
    sees(
        w,
        &[
            "Score confirmé : 49 %.",
            "Somme = True",
            "Produit = False",
            "Avancement : 50 %.",
            "À reprendre d’abord : Produit.",
        ],
    );
    choose(w, "J terminé");
    let next = "J1, demain, jeudi 24 décembre 2026";
    sees(w, &["J0 terminé", "Score : 49 %.", next]);
    assert_eq!(focused(w).as_deref(), Some("Revenir à Aujourd’hui"));
    press(w, "enter");
    let upcoming = "Demain, jeudi 24 décembre 2026 : J1 · Mathématiques · Fractions";
    land(w);
    sees(w, &["Tous les J du jour sont terminés.", upcoming]);
    w.update(|window, _| window.remove_window());

    // Même jour, application relancée.
    let (_, mut window) = launch(&folder, cx).await;
    sees(&mut window, &[upcoming]);
    choose(&mut window, "1 J terminé sur 1");
    sees(
        &mut window,
        &[
            "J terminés aujourd’hui",
            "J0 · Mathématiques · Fractions · cours du 23/12/2026 · 49 %",
        ],
    );
    assert_eq!(
        focused(&mut window).as_deref(),
        Some("Revenir à Aujourd’hui")
    );
    press(&mut window, "enter");
    assert!(
        focused(&mut window)
            .unwrap()
            .starts_with("1 J terminé sur 1")
    );
    sees(&mut window, &[upcoming, "Qu’a précisé ton professeur ?"]);
    window.update(|window, _| window.remove_window());

    // Le lendemain, le J1 est à faire, puis renvoie au J3.
    pass_days(1);
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    choose(w, "J1 · Mathématiques · Fractions");
    w.simulate_keystrokes("end");
    choose(w, "Confirmer 100 %");
    // Cases vierges, notion toujours signalée difficile.
    sees(w, &["Somme = False", "Produit : difficile = True"]);
    choose(w, "J terminé");
    sees(
        w,
        &[
            "Prochaine échéance : J3, dans 3 jours, dimanche 27 décembre 2026.",
            "un intervalle adapté à tes résultats",
        ],
    );
}

#[gpui::test]
async fn late_reviews_are_told_apart_and_come_first(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let session = folder.session();
    add_course(&session, "Latin", "Déclinaisons", "2026-12-21", "");
    for day in 1..=12 {
        let chapter = format!("Chapitre {day}");
        add_course(
            &session,
            "Latin",
            &chapter,
            &format!("2027-01-{day:02}"),
            "",
        );
    }
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    sees(
        w,
        &[
            "À faire aujourd’hui (2)",
            "Dans 9 jours, vendredi 1er janvier 2027 : J0 · Latin · Chapitre 1",
            "Chapitre 10",
            "Et 2 autres ensuite.",
        ],
    );
    misses(w, "Chapitre 11");
    command(w, "1");
    reach(w, "Commencer");
    tabs(w, 1);
    let late = "J0 · Latin · Déclinaisons · cours du 21/12/2026 · prévu le 21/12/2026, en retard de 2 jours";
    assert_eq!(focused(w).as_deref(), Some(late));
    press(w, "enter");
    sees(w, &["J0 · cours du 21/12/2026 · en retard de 2 jours"]);
    w.simulate_keystrokes("home");
    choose(w, "Confirmer 0 %");
    sees(w, &["Ce cours n’a pas de notion à cocher."]);
    assert_eq!(focused(w).as_deref(), Some("J terminé"));
    press(w, "enter");
    choose(w, "Revenir à Aujourd’hui");
    // Le clavier attend sur « Commencer », puis sur le J suivant.
    assert_eq!(focused(w).as_deref(), Some("Commencer"));
    tabs(w, 1);
    let next = "J0 · Maths · Fractions · cours du 23/12/2026";
    assert_eq!(focused(w).as_deref(), Some(next));
    misses(w, "en retard");
}

#[gpui::test]
async fn leaving_a_session_validates_nothing_and_keeps_its_score(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "Somme; Produit");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    choose(w, "J0 · Maths");
    // Confirmer sans avoir choisi n'enregistre pas un zéro.
    choose(w, "Confirmer mon score");
    sees(w, &["Choisis d’abord ton score, même s’il est de 0 %."]);
    misses(w, "Somme");
    w.simulate_keystrokes("shift-right");
    choose(w, "Confirmer 10 %");
    press(w, "space");
    choose(w, "Quitter la séance");
    sees(w, &["À faire aujourd’hui (1)"]);
    misses(w, "Prochaines échéances");
    w.update(|window, _| window.remove_window());

    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    choose(w, "J0 · Maths");
    sees(
        w,
        &["Score confirmé : 10 %.", "Somme = True", "Produit = False"],
    );
}

#[gpui::test]
async fn an_unusable_course_is_explained_and_not_written(cx: &mut TestAppContext) {
    let folder = Folder::new();
    folder.session().create(details("Alix")).unwrap();
    let (state, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "5");
    choose(w, "Ajouter une matière");
    reach(w, "Nom de la matière");
    w.simulate_keystrokes("enter");
    sees(w, &["Le nom de la matière est vide."]);
    w.simulate_input("Maths");
    w.simulate_keystrokes("enter");
    w.simulate_input("maths");
    w.simulate_keystrokes("enter");
    sees(w, &["Une matière porte déjà ce nom."]);

    command(w, "5");
    misses(w, "Une matière porte déjà ce nom.");
    reach(w, "Chapitre");
    w.simulate_keystrokes("enter");
    sees(w, &["La matière n'est pas choisie."]);
    choose(w, "Maths");
    reach(w, "Chapitre");
    w.simulate_keystrokes("enter");
    sees(w, &["Le titre du chapitre est vide."]);
    w.simulate_input("Fractions");
    write(w, "Date du cours", "x");
    w.simulate_keystrokes("enter");
    sees(
        w,
        &["La date du cours s’écrit JJ/MM/AAAA, par exemple 05/01/2027."],
    );
    w.simulate_keystrokes("backspace");
    write(w, "À savoir pour le", "22/12/2026");
    w.simulate_keystrokes("enter");
    sees(w, &["L'échéance précède la date du cours."]);
    for _ in 0..10 {
        w.simulate_keystrokes("backspace");
    }
    assert!(folder.session().agenda().unwrap().groups.is_empty());
    w.simulate_keystrokes("enter");
    sees(w, &["À faire aujourd’hui (1)"]);

    // Le même cours une seconde fois, par le chapitre proposé.
    command(w, "5");
    choose(w, "Maths");
    sees_exactly(w, "Chapitre = ");
    choose(w, "Fractions");
    sees(w, &["Chapitre = Fractions"]);
    choose(w, "Créer le J0");
    sees(w, &["Un cours porte déjà ce titre à cette date."]);
    let count = state.read_with(w, |s, _| {
        s.session().unwrap().agenda().unwrap().groups.len()
    });
    assert_eq!(count, 1);
}

#[gpui::test]
async fn a_review_finished_elsewhere_is_not_counted_twice(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    choose(w, "J0 · Maths");
    w.simulate_keystrokes("end");
    choose(w, "Confirmer 100 %");

    let other = folder.session();
    let same = first_bubble(&other);
    other.finish_review(&same.sections[0].session).unwrap();

    choose(w, "J terminé");
    sees(w, &["Modifié entre-temps", "1 J terminé sur 1", "Demain"]);
    assert_eq!(folder.session().agenda().unwrap().done.len(), 1);
}

#[gpui::test]
async fn a_failed_ending_is_reported_and_can_be_repeated(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    choose(w, "J0 · Maths");
    w.simulate_keystrokes("end");
    choose(w, "Confirmer 100 %");
    let db = rusqlite::Connection::open(folder.0.join(FILE)).unwrap();
    db.execute_batch(
        "CREATE TRIGGER panne BEFORE UPDATE ON reviews
         BEGIN SELECT RAISE(ABORT, 'panne'); END",
    )
    .unwrap();
    choose(w, "J terminé");
    sees(w, &["Memora n’a pas pu", "Score confirmé : 100 %."]);
    assert!(folder.session().agenda().unwrap().done.is_empty());
    db.execute_batch("DROP TRIGGER panne").unwrap();
    choose(w, "J terminé");
    sees(w, &["J0 terminé"]);
    misses(w, "Memora n’a pas pu");
    assert_eq!(folder.session().agenda().unwrap().done.len(), 1);
}

#[gpui::test]
async fn unreadable_reviews_are_not_shown_as_an_empty_day(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let db = rusqlite::Connection::open(folder.0.join(FILE)).unwrap();
    db.execute_batch("ALTER TABLE cycle_results RENAME TO ailleurs")
        .unwrap();
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    sees(w, &["Memora n’a pas pu lire ou enregistrer tes données."]);
    misses(w, "Aucun J");
    db.execute_batch("ALTER TABLE ailleurs RENAME TO cycle_results")
        .unwrap();
    choose(w, "Réessayer");
    sees(w, &["À faire aujourd’hui (1)"]);
}

#[gpui::test]
async fn the_day_changes_when_the_window_comes_back(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-24", "");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    sees(
        w,
        &["Rien à faire aujourd’hui.", "Demain, jeudi 24 décembre"],
    );
    command(w, "5");
    sees(w, &["Date du cours (JJ/MM/AAAA) = 23/12/2026"]);
    write(w, "Titre du cours", "Partie 2");
    w.deactivate_window();
    pass_days(1);
    w.update(|window, _| window.activate_window());
    // La date proposée suit, la saisie reste.
    sees(
        w,
        &[
            "Date du cours (JJ/MM/AAAA) = 24/12/2026",
            "Titre du cours (facultatif) = Partie 2",
        ],
    );
    command(w, "1");
    sees(w, &["À faire aujourd’hui (1)"]);
}

#[gpui::test]
async fn every_step_stays_visible_when_zoomed_in_a_small_window(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "Somme; Produit; Quotient");
    let long = "Un chapitre au titre vraiment très long, anticonstitutionnellement parlant";
    add_course(&folder.session(), "Latin", long, "2026-12-20", "");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    w.simulate_resize(size(px(420.), px(420.)));
    for _ in 0..8 {
        command(w, "=");
    }
    let tour = |w: &mut VisualTestContext, count: usize| {
        for _ in 0..count {
            tabs(w, 1);
            on_screen(w);
        }
    };
    tour(w, 9);
    command(w, "5");
    tour(w, 18);
    command(w, "6");
    tour(w, 30);
    command(w, "1");
    choose(w, "J0 · Maths");
    on_screen(w);
    // Un message laisse de la place à l'écran.
    choose(w, "Confirmer mon score");
    sees(w, &["Choisis d’abord ton score"]);
    on_screen(w);
    let page = w.update(|_, cx| cx.global::<PageScroll>().handle.bounds());
    assert!(page.size.height >= px(140.), "{page:?}");
    tour(w, 9);
    reach(w, "Part du cours");
    w.simulate_keystrokes("end");
    choose(w, "Confirmer 100 %");
    on_screen(w);
    tour(w, 14);
    choose(w, "J terminé");
    on_screen(w);
}

/// Le haut du contrôle actif, au moins, et toute sa largeur.
#[track_caller]
fn on_screen(cx: &mut VisualTestContext) {
    let name = focused(cx);
    let bounds = cx.debug_bounds("focus").expect("contrôle atteint");
    let (width, height) = (px(420.), px(420.));
    assert!(
        bounds.top() >= px(0.) && bounds.top() < height && bounds.right() <= width,
        "{name:?} {bounds:?}"
    );
    assert!(
        bounds.bottom() <= height || bounds.size.height > height - px(100.),
        "{name:?} {bounds:?}"
    );
}

#[gpui::test]
async fn a_result_left_on_screen_does_not_hide_the_next_reviews(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    let finish = |w: &mut VisualTestContext, review: &str| {
        choose(w, review);
        w.simulate_keystrokes("end");
        choose(w, "Confirmer 100 %");
        choose(w, "J terminé");
        sees(w, &["Prochaine échéance : J1, demain"]);
    };
    finish(w, "J0 · Maths");
    command(w, "5");
    choose(w, "Maths");
    write(w, "Chapitre", "Aires");
    choose(w, "Créer le J0");
    sees(w, &["Cours enregistré.", "À faire aujourd’hui (1)"]);
    misses(w, "J0 terminé");
    land(w);

    // Resté affiché jusqu'au lendemain.
    finish(w, "J0 · Maths · Aires");
    come_back(w, 1);
    sees(w, &["À faire aujourd’hui (2)"]);
    misses(w, "J0 terminé");
}

/// Double-clic au milieu du contrôle actif.
fn double_click(cx: &mut VisualTestContext) {
    let target = cx.debug_bounds("focus").unwrap().center();
    for click_count in [1, 2] {
        click(cx, target, click_count);
    }
}

fn click(cx: &mut VisualTestContext, position: Point<Pixels>, click_count: usize) {
    mouse_down(cx, position, click_count);
    mouse_up(cx, position, click_count);
}

fn mouse_down(cx: &mut VisualTestContext, position: Point<Pixels>, click_count: usize) {
    let (button, modifiers) = (gpui::MouseButton::Left, Default::default());
    cx.simulate_event(gpui::MouseDownEvent {
        position,
        button,
        modifiers,
        click_count,
        first_mouse: false,
    });
}

fn mouse_up(cx: &mut VisualTestContext, position: Point<Pixels>, click_count: usize) {
    let (button, modifiers) = (gpui::MouseButton::Left, Default::default());
    cx.simulate_event(gpui::MouseUpEvent {
        position,
        button,
        modifiers,
        click_count,
    });
}

/// Quitte la fenêtre et y revient quelques jours plus tard.
fn come_back(cx: &mut VisualTestContext, days: i64) {
    cx.deactivate_window();
    pass_days(days);
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
}

#[gpui::test]
async fn an_unfinished_session_follows_the_day(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    choose(w, "J0 · Maths");
    w.simulate_keystrokes("end");
    come_back(w, 1);
    sees(
        w,
        &[
            "J0 · cours du 23/12/2026 · en retard de 1 jour",
            "Confirmer 100 %",
        ],
    );
}

#[gpui::test]
async fn a_score_confirmed_elsewhere_is_shown_instead_of_refused_forever(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "Somme");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    choose(w, "J0 · Maths");
    let other = folder.session();
    let same = first_bubble(&other);
    let score = Score::new(60).unwrap();
    let id = &same.sections[0].session.review.id;
    other.confirm_score(&same.chapter, id, score).unwrap();

    w.simulate_keystrokes("end");
    choose(w, "Confirmer 100 %");
    sees(
        w,
        &["Le score est déjà confirmé.", "Score confirmé : 60 %."],
    );
    assert_eq!(focused(w).as_deref(), Some("Somme = False"));
}

#[gpui::test]
async fn a_score_never_slips_to_the_next_review(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    choose(w, "J0 · Maths");
    w.simulate_keystrokes("end");
    let other = folder.session();
    pass_bubble(&other, 60);
    pass_days(1);

    choose(w, "Confirmer 100 %");
    sees(w, &["Modifié entre-temps", "J1 · cours du 23/12/2026"]);
    sees(
        w,
        &["Part du cours restituée de mémoire = Pas encore choisi"],
    );
    let next = first_bubble(&other);
    assert_eq!(next.sections[0].session.review.score, None);
}

#[gpui::test]
async fn a_passing_failure_keeps_the_date_already_typed(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "5");
    reach(w, "Date du cours");
    for _ in 0..10 {
        w.simulate_keystrokes("backspace");
    }
    w.simulate_input("20/12/2026");
    let db = rusqlite::Connection::open(folder.0.join(FILE)).unwrap();
    db.execute_batch("ALTER TABLE profiles RENAME TO ailleurs")
        .unwrap();
    come_back(w, 0);
    sees(w, &["Memora n’a pas pu"]);
    db.execute_batch("ALTER TABLE ailleurs RENAME TO profiles")
        .unwrap();
    come_back(w, 0);
    sees_exactly(w, "Date du cours (JJ/MM/AAAA) = 20/12/2026");
}

#[gpui::test]
async fn a_session_started_before_midnight_is_finished_after(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "Somme");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    choose(w, "J0 · Maths");
    w.simulate_keystrokes("end");
    choose(w, "Confirmer 100 %");
    // La fenêtre reste active : seule l'action de l'élève fait découvrir le nouveau jour.
    pass_days(1);
    press(w, "space");
    sees(w, &["Somme = True", "en retard de 1 jour"]);
    choose(w, "J terminé");
    sees(w, &["J0 terminé", "J1, demain, vendredi 25 décembre 2026"]);
}

#[gpui::test]
async fn finishing_right_after_midnight_still_shows_the_result(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    choose(w, "J0 · Maths");
    w.simulate_keystrokes("end");
    choose(w, "Confirmer 100 %");
    pass_days(1);
    choose(w, "J terminé");
    sees(w, &["J0 terminé", "J1, demain, vendredi 25 décembre 2026"]);
}

#[gpui::test]
async fn a_review_passed_elsewhere_leaves_the_screen_the_next_day(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let session = folder.session();
    pass_bubble(&session, 100);
    pass_days(1);
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    choose(w, "J1 · Maths");
    pass_bubble(&session, 100);
    come_back(w, 1);
    sees(
        w,
        &[
            "Rien à faire aujourd’hui.",
            "Dans 2 jours, dimanche 27 décembre 2026 : J3",
        ],
    );
}

#[gpui::test]
async fn a_double_click_adds_a_single_subject(cx: &mut TestAppContext) {
    let folder = Folder::new();
    folder.session().create(details("Alix")).unwrap();
    let suggested = folder.session().suggested_subjects().unwrap();
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    // Fenêtre étroite : les propositions tiennent sur plusieurs rangées, et chaque ajout
    // en fait descendre une autre sous le pointeur.
    w.simulate_resize(size(px(420.), px(760.)));
    command(w, "6");
    for (rank, subject) in suggested.iter().enumerate() {
        reach(w, &format!("Ajouter {}", subject.name));
        double_click(w);
        let added = folder.session().subjects().unwrap().len();
        assert_eq!(added, rank + 1, "{}", subject.name);
    }
}

/// T10 : deux J3 du même chapitre, 40 % et 90 %, une seule présentation, deux suites.
#[gpui::test]
async fn two_reviews_of_a_chapter_share_a_session_and_go_their_own_way(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-22", "Somme");
    let session = folder.session();
    add_course(&session, "Maths", "Fractions", "2026-12-23", "Produit");
    // Juste au-dessus du seuil, l'intervalle reste nominal : les deux J3 tombent ensemble.
    pass_bubble(&session, 55);
    pass_days(1);
    pass_bubble(&session, 55);
    pass_days(2);
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    sees(w, &["À faire aujourd’hui (2)"]);
    choose(w, "Maths · Fractions · 2 J : J3 · cours du ");
    // À priorité égale, l'ordre des deux J dépend de leur identifiant, tiré au sort.
    let mut courses = [("22/12/2026", "Somme"), ("23/12/2026", "Produit")];
    let opened = shown(w);
    let is_first = |date: &str| {
        opened
            .iter()
            .any(|t| t.contains(&format!("cours du {date}")))
    };
    if !is_first(courses[0].0) {
        courses.reverse();
    }
    let [(first, notion), (second, other)] = courses;
    sees(w, &["Score 1 sur 2", &format!("J3 · cours du {first}")]);
    w.simulate_keystrokes("shift-right shift-right shift-right shift-right");
    choose(w, "Confirmer 40 %");
    // Le premier score ne révèle rien, et ne passe pas au second J.
    sees(w, &["Score 2 sur 2", &format!("J3 · cours du {second}")]);
    assert_eq!(
        focused(w).as_deref(),
        Some("Part du cours restituée de mémoire = Pas encore choisi")
    );
    misses(w, "Somme");
    misses(w, "Produit");
    w.simulate_keystrokes("end shift-left");
    choose(w, "Confirmer 90 %");
    sees(
        w,
        &["Somme = False", "Produit = False", "Score confirmé : 40 %."],
    );
    assert_eq!(focused(w), Some(format!("{notion} = False")));
    choose(w, &format!("Terminer J3 · cours du {first}"));
    sees(
        w,
        &["Score : 40 %.", "J3, demain, dimanche 27 décembre 2026"],
    );
    // L'autre J reste ouvert, avec son score et sa liste.
    misses(w, notion);
    sees(w, &["Score confirmé : 90 %."]);
    assert_eq!(focused(w), Some(format!("{other} = False")));
    press(w, "space");
    choose(w, &format!("Terminer J3 · cours du {second}"));
    sees(
        w,
        &[
            "Score : 40 %.",
            "Score : 90 %.",
            "J7, dans 5 jours, jeudi 31 décembre 2026",
        ],
    );
    press(w, "enter");
    sees(w, &["2 J terminés sur 2"]);
}

#[gpui::test]
async fn a_course_added_to_the_chapter_hides_the_lists_until_its_score(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-22", "Somme; Reste");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    choose(w, "J0 · Maths");
    w.simulate_keystrokes("end");
    choose(w, "Confirmer 100 %");
    let other = folder.session();
    add_course(&other, "Maths", "Fractions", "2026-12-23", "Produit");
    press(w, "space");
    sees(w, &["Score 2 sur 2", "J0 · cours du 23/12/2026"]);
    misses(w, "Somme");
    w.simulate_keystrokes("end");
    choose(w, "Confirmer 100 %");
    // La case cochée juste avant est gardée.
    sees(w, &["Somme = True", "Reste = False", "Produit = False"]);

    // De même au retour dans la fenêtre, sans autre action.
    add_course(&other, "Maths", "Fractions", "2026-12-21", "Quotient");
    come_back(w, 0);
    sees(w, &["Score 3 sur 3"]);
    misses(w, "Somme");
}

#[gpui::test]
async fn help_is_offered_at_the_third_failure_and_stays_closed(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "Somme");
    let session = folder.session();
    let first_chapter = first_bubble(&session).chapter;
    pass_bubble(&session, 100);
    for _ in 0..2 {
        pass_days(1);
        pass_bubble(&session, 20);
    }
    let store = Store::open(folder.0.join(FILE)).unwrap();
    let hidden = Segment::Hidden("dénominateur".into());
    let segments = vec![Segment::Text("Même ".into()), hidden];
    let (front, back) = ("Un demi ?".into(), "0,5".into());
    for content in [Content::Cloze { segments }, Content::Card { front, back }] {
        let draft = Draft {
            subject_id: session.subjects().unwrap()[0].id.clone(),
            deck_id: None,
            content,
            links: vec![Target::Chapter(first_chapter.clone())],
        };
        supports::create(&store, &session.current().unwrap().id, draft).unwrap();
    }
    pass_days(1);
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    choose(w, "J1 · Maths");
    misses(w, "quelques pistes");
    w.simulate_keystrokes("shift-right");
    choose(w, "Confirmer 10 %");
    // Les cartes sans leur verso, les textes à trous sans leurs solutions.
    sees(w, &["Un demi ?", "Même [trou]"]);
    misses(w, "0,5");
    misses(w, "dénominateur");
    sees(
        w,
        &["Trois essais sous le seuil", "Se rappeler avant de relire"],
    );
    assert_eq!(focused(w).as_deref(), Some("Fermer l’aide"));
    press(w, "enter");
    misses(w, "quelques pistes");
    assert_eq!(focused(w).as_deref(), Some("Somme = False"));
    press(w, "space");
    choose(w, "Quitter la séance");
    choose(w, "J1 · Maths");
    sees(w, &["Somme = True"]);
    misses(w, "quelques pistes");
}

#[gpui::test]
async fn a_double_click_acts_on_a_single_review(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-22", "");
    let session = folder.session();
    add_course(&session, "Maths", "Fractions", "2026-12-23", "");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    choose(w, "Maths · Fractions");
    w.simulate_keystrokes("end");
    reach(w, "Confirmer 100 %");
    double_click(w);
    sees(w, &["Score 2 sur 2"]);
    misses(w, "Choisis d’abord");
    reach(w, "Part du cours");
    w.simulate_keystrokes("end");
    choose(w, "Confirmer 100 %");
    reach(w, "Terminer J0");
    double_click(w);
    assert_eq!(folder.session().agenda().unwrap().done.len(), 1);
    choose(w, "Terminer J0");
    // Le résultat ne se referme pas avant d'avoir été lu.
    reach(w, "Revenir à Aujourd’hui");
    let back = w.debug_bounds("focus").unwrap().center();
    click(w, back, 2);
    sees(w, &["J0 terminé"]);
    click(w, back, 1);
    misses(w, "J0 terminé");
}

#[gpui::test]
async fn a_box_saved_before_a_failure_is_shown_checked(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "Somme");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    choose(w, "J0 · Maths");
    w.simulate_keystrokes("end");
    choose(w, "Confirmer 100 %");
    // La case s'enregistre, mais la relecture de la bulle échoue.
    let db = rusqlite::Connection::open(folder.0.join(FILE)).unwrap();
    db.execute_batch("ALTER TABLE cycle_results RENAME TO ailleurs")
        .unwrap();
    press(w, "space");
    sees(w, &["Memora n’a pas pu", "Somme = True"]);
    db.execute_batch("ALTER TABLE ailleurs RENAME TO cycle_results")
        .unwrap();
    choose(w, "J terminé");
    sees(w, &["J0 terminé"]);
}

/// Deux J du chapitre à leur troisième échec, dans une petite fenêtre très zoomée.
#[gpui::test]
async fn the_help_of_each_review_waits_and_keeps_the_keyboard_near(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-22", "Somme");
    let session = folder.session();
    add_course(&session, "Maths", "Fractions", "2026-12-23", "Produit");
    pass_bubble(&session, 100);
    for _ in 0..2 {
        pass_days(1);
        pass_bubble(&session, 20);
    }
    pass_days(1);
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    w.simulate_resize(size(px(420.), px(420.)));
    for _ in 0..8 {
        command(w, "=");
    }
    choose(w, "Maths · Fractions");
    for rank in 0..2 {
        misses(w, "quelques pistes");
        on_screen(w);
        w.simulate_keystrokes("shift-right");
        choose(w, "Confirmer 10 %");
        assert_eq!(
            rank == 1,
            shown(w).iter().any(|t| t.contains("quelques pistes"))
        );
    }
    for _ in 0..16 {
        tabs(w, 1);
        on_screen(w);
    }
    // L'aide du second J : la première est passée, puis on ferme la suivante.
    reach(w, "Fermer l’aide");
    tabs(w, 1);
    reach(w, "Fermer l’aide");
    press(w, "enter");
    // Le clavier va à la liste de ce J, et non à l'aide encore ouverte de l'autre.
    let kept = focused(w).unwrap();
    assert!(
        ["Somme = False", "Produit = False"].contains(&&*kept),
        "{kept}"
    );
    sees(w, &["quelques pistes"]);
}

/// Règle les plafonds comme depuis une autre fenêtre.
fn set_limits(session: &Session, limits: &[(Weekday, Option<u32>)]) {
    let Limits { settings, .. } = session.limits().unwrap();
    let mut capacity = settings.capacity;
    for (day, limit) in limits {
        capacity.set_weekly(*day, limit.map(Limit::new));
    }
    session.save_limits(settings.version, &capacity).unwrap();
}

/// Trois J0 le mercredi 23, chacun dans son chapitre.
fn with_busy_day(folder: &Folder) -> Session {
    with_course(folder, "2026-12-23", "Somme");
    let session = folder.session();
    add_course(&session, "Maths", "Aires", "2026-12-23", "");
    add_course(&session, "Latin", "Déclinaisons", "2026-12-23", "");
    session
}

fn due_count(session: &Session) -> usize {
    let groups = session.agenda().unwrap().groups;
    groups.iter().map(|group| group.cycles()).sum()
}

#[gpui::test]
async fn the_planning_is_read_by_week_and_by_month_without_a_mouse(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "Somme");
    let session = folder.session();
    pass_bubble(&session, 100);
    add_course(&session, "Latin", "Déclinaisons", "2026-12-21", "");
    add_course(&session, "Latin", "Verbes", "2027-01-12", "");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "2");
    sees(
        w,
        &[
            "Du lundi 21 décembre 2026 au dimanche 27 décembre 2026",
            "Graphique de charge. À faire : 2 J, terminés : 1. Jour le plus chargé : \
             mercredi 23 décembre 2026, 2 J.",
            "Mercredi 23 décembre 2026 · aujourd’hui",
            "1 J terminé, 1 J à faire, sans limite.",
            "Terminé : J0 · Maths · Fractions · cours du 23/12/2026 · 100 %",
            "J0 · Latin · Déclinaisons · cours du 21/12/2026 · prévu le 21/12/2026, en retard \
             de 2 jours",
            "J1 · Maths · Fractions",
            "Aucun J terminé.",
            "Aucun J ni préparation à faire, sans limite.",
        ],
    );
    misses(w, "Somme");
    misses(w, "trop chargé");
    choose(w, "Semaine suivante");
    sees(w, &["Du lundi 28 décembre 2026 au dimanche 3 janvier 2027"]);
    sees(w, &["Aucun J sur cette période."]);
    choose(w, "Semaine en cours");
    choose(w, "Mois");
    sees(w, &["Mois = True", "Décembre 2026"]);
    choose(w, "Mois suivant");
    sees(w, &["Janvier 2027"]);
    choose(w, "Mardi 12 janvier 2027 : 1 J à faire, sans limite");
    // Le clavier suit sur le jour choisi.
    assert_eq!(focused(w).as_deref(), Some("Mardi 12 janvier 2027"));
    sees(w, &["Semaine = True", "J0 · Latin · Verbes"]);
    // Revenir au planning repart de la semaine en cours.
    command(w, "1");
    command(w, "2");
    sees(w, &["aujourd’hui"]);
}

#[gpui::test]
async fn an_unset_day_and_a_zero_are_told_apart(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let session = with_busy_day(&folder);
    let leave = "2027-02-01".parse().unwrap();
    let mut settings = session.limits().unwrap().settings;
    settings.capacity.add_leave(leave, leave).unwrap();
    session.save_limits(0, &settings.capacity).unwrap();
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "7");
    sees_exactly(w, "Mercredi : sans limite.");
    misses(w, "Avec ces plafonds");
    write(w, "Lundi", "6");
    write(w, "Mercredi", "0");
    sees(
        w,
        &[
            "Lundi : 6 au plus, J et préparations comptés.",
            "Mercredi : indisponible, ni J ni préparation ce jour-là.",
            "Jeudi : sans limite.",
            "Avec ces plafonds",
            "Aujourd’hui, mercredi 23 décembre 2026 : 3 J à faire, jour indisponible, 3 J de \
             trop.",
        ],
    );
    write(w, "Vendredi", "2,5");
    w.simulate_keystrokes("enter");
    sees(
        w,
        &["Vendredi : le plafond est un nombre entier, zéro ou plus."],
    );
    // Rien n'est écrit, et le clavier est sur le champ à corriger.
    assert_eq!(focused(w).as_deref(), Some("Vendredi = 2,5"));
    let saved = || session.limits().unwrap().settings.capacity;
    assert_eq!(saved().weekly(Weekday::Mon), None);
    w.simulate_keystrokes("backspace backspace backspace");
    choose(w, "Enregistrer les plafonds");
    sees(w, &["Plafonds enregistrés."]);
    misses(w, "Avec ces plafonds");
    assert_eq!(saved().weekly(Weekday::Mon), Some(Limit::new(6)));
    assert_eq!(saved().weekly(Weekday::Wed), Some(Limit::UNAVAILABLE));
    assert_eq!(saved().weekly(Weekday::Fri), None);
    assert_eq!(saved().leave().collect::<Vec<_>>(), [leave]);
    // Aucun J n'a bougé.
    assert_eq!(due_count(&session), 3);

    choose(w, "Ouvrir le planning");
    sees(
        w,
        &[
            "3 J à faire, jour indisponible, 3 J de trop.",
            "Aucun J ni préparation à faire, sans limite.",
            "trop chargé",
        ],
    );
    // Vider le champ retire la limite.
    command(w, "7");
    reach(w, "Mercredi = 0");
    w.simulate_keystrokes("backspace enter");
    assert_eq!(saved().weekly(Weekday::Wed), None);
}

#[gpui::test]
async fn limits_changed_elsewhere_are_never_overwritten_silently(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let session = with_busy_day(&folder);
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "7");
    write(w, "Lundi", "4");
    set_limits(&session, &[(Weekday::Tue, Some(2))]);
    // Au retour, le jour modifié ailleurs suit, la saisie reste.
    come_back(w, 0);
    sees_exactly(w, "Lundi = 4");
    sees_exactly(w, "Mardi = 2");
    set_limits(&session, &[(Weekday::Mon, Some(1))]);
    let compared = [
        "Tes plafonds ont changé dans une autre fenêtre.",
        "Lundi : 4 au plus, J et préparations comptés. Enregistré : 1 au plus, J et préparations comptés.",
    ];
    choose(w, "Enregistrer les plafonds");
    sees(w, &compared);
    let monday = || {
        session
            .limits()
            .unwrap()
            .settings
            .capacity
            .weekly(Weekday::Mon)
    };
    assert_eq!(monday(), Some(Limit::new(1)));
    // Un clic commencé avant un autre changement n'enregistre pas, message déjà affiché.
    reach(w, "Enregistrer les plafonds");
    let save = w.debug_bounds("focus").unwrap().center();
    mouse_down(w, save, 1);
    set_limits(&session, &[(Weekday::Mon, Some(2))]);
    come_back(w, 0);
    mouse_up(w, save, 1);
    sees(
        w,
        &[
            "Lundi : 4 au plus, J et préparations comptés. Enregistré : 2 au plus, J et préparations comptés.",
        ],
    );
    assert_eq!(monday(), Some(Limit::new(2)));
    choose(w, "Enregistrer les plafonds");
    misses(w, compared[0]);

    // Au retour, le clavier a quitté le champ : Entrée n'enregistre pas.
    reach(w, "Lundi");
    w.simulate_keystrokes("backspace 6");
    set_limits(&session, &[(Weekday::Mon, Some(3))]);
    come_back(w, 0);
    assert_eq!(focused(w).as_deref(), Some("Plafonds de la semaine"));
    press(w, "enter");
    // Le message du haut remplace le précédent.
    misses(w, "Plafonds enregistrés.");
    sees(
        w,
        &[
            compared[0],
            "Lundi : 6 au plus, J et préparations comptés. Enregistré : 3 au plus, J et préparations comptés.",
        ],
    );
    assert_eq!(monday(), Some(Limit::new(3)));
    // Revenir à la valeur enregistrée clôt la comparaison.
    reach(w, "Lundi");
    w.simulate_keystrokes("backspace 3");
    misses(w, compared[0]);
    reach(w, "Jeudi");
    w.simulate_keystrokes("2 backspace");
    misses(w, compared[0]);

    // De même depuis un autre écran, qui ne reçoit pas le message.
    reach(w, "Lundi");
    w.simulate_keystrokes("backspace 5");
    command(w, "1");
    set_limits(&session, &[(Weekday::Mon, None)]);
    come_back(w, 0);
    misses(w, compared[0]);
    command(w, "7");
    sees(
        w,
        &[
            compared[0],
            "Lundi : 5 au plus, J et préparations comptés. Enregistré : sans limite.",
        ],
    );
    choose(w, "Enregistrer les plafonds");
    sees(w, &["Plafonds enregistrés."]);
    sees_exactly(w, "Lundi : 5 au plus, J et préparations comptés.");
    assert_eq!(monday(), Some(Limit::new(5)));
}

#[gpui::test]
async fn an_overloaded_day_is_spread_only_when_accepted(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let session = with_busy_day(&folder);
    set_limits(&session, &[(Weekday::Wed, Some(1))]);
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "2");
    choose(w, "Voir la répartition proposée");
    let proposed = [
        "Déplacements proposés (2)",
        ": du mercredi 23 décembre 2026 au ",
        "3 J prévus pour un plafond de 1",
        "Mercredi 23 décembre 2026 : 3 J avant, 1 après, plafond de 1, aucune place restante.",
        "0 J avant, 2 après, sans limite.",
    ];
    sees(w, &proposed);
    misses(w, "Somme");
    assert_eq!(focused(w).as_deref(), Some("Proposition de répartition"));

    choose(w, "Refuser, ne rien déplacer");
    sees(w, &["Du lundi 21 décembre 2026"]);
    assert_eq!(due_count(&session), 3);

    choose(w, "Voir la répartition proposée");
    choose(w, "Accepter les 2 déplacements");
    sees(w, &["2 J déplacés.", "1 J à faire, plafond de 1."]);
    misses(w, "trop chargé");
    assert_eq!(due_count(&session), 1);
}

#[gpui::test]
async fn an_outdated_proposal_writes_nothing_and_shows_the_new_one(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let session = with_busy_day(&folder);
    set_limits(&session, &[(Weekday::Wed, Some(1))]);
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    let changed = "aucun J n’a été déplacé. Voici la nouvelle proposition.";
    command(w, "2");
    choose(w, "Voir la répartition proposée");
    set_limits(&session, &[(Weekday::Wed, Some(2))]);
    choose(w, "Accepter les 2 déplacements");
    sees(w, &[changed, "Déplacements proposés (1)"]);
    assert_eq!(due_count(&session), 3);
    // Un second appui n'accepte pas la nouvelle sans l'avoir lue.
    press(w, "enter");
    assert_eq!(due_count(&session), 3);

    // De même au retour dans la fenêtre, clavier laissé sur l'accord.
    reach(w, "Accepter ce déplacement");
    set_limits(&session, &[(Weekday::Wed, Some(1))]);
    come_back(w, 0);
    press(w, "enter");
    sees(w, &[changed, "Déplacements proposés (2)"]);
    assert_eq!(focused(w).as_deref(), Some("Proposition de répartition"));
    assert_eq!(due_count(&session), 3);

    // Un clic commencé sur l'ancienne proposition n'accepte pas la nouvelle.
    reach(w, "Accepter les 2 déplacements");
    let accept = w.debug_bounds("focus").unwrap().center();
    mouse_down(w, accept, 1);
    set_limits(&session, &[(Weekday::Wed, Some(0))]);
    come_back(w, 0);
    // Relâché sur le nouveau bouton, où qu'il soit.
    reach(w, "Accepter les 3 déplacements");
    let accept = w.debug_bounds("focus").unwrap().center();
    mouse_up(w, accept, 1);
    sees(w, &["Déplacements proposés (3)"]);
    assert_eq!(due_count(&session), 3);
    // Ni le clic qui ramène à la fenêtre.
    w.simulate_event(gpui::MouseDownEvent {
        position: accept,
        button: gpui::MouseButton::Left,
        modifiers: Default::default(),
        click_count: 1,
        first_mouse: true,
    });
    mouse_up(w, accept, 1);
    assert_eq!(due_count(&session), 3);

    // Jusqu'à ne plus rien proposer.
    set_limits(&session, &[(Weekday::Wed, None)]);
    come_back(w, 0);
    sees(w, &["plus aucun jour proche", "il n’y a rien à déplacer"]);
    misses(w, "nouvelle proposition");
    choose(w, "Revenir au planning");
    sees(w, &["Du lundi 21 décembre 2026"]);
}

#[gpui::test]
async fn a_failed_acceptance_keeps_the_proposal(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let session = with_busy_day(&folder);
    set_limits(&session, &[(Weekday::Wed, Some(1))]);
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "2");
    choose(w, "Voir la répartition proposée");
    let db = rusqlite::Connection::open(folder.0.join(FILE)).unwrap();
    db.execute_batch(
        "CREATE TRIGGER panne BEFORE INSERT ON review_moves
         BEGIN SELECT RAISE(ABORT, 'panne'); END",
    )
    .unwrap();
    choose(w, "Accepter les 2 déplacements");
    sees(w, &["Memora n’a pas pu", "Déplacements proposés (2)"]);
    assert_eq!(due_count(&session), 3);
    db.execute_batch("DROP TRIGGER panne").unwrap();
    choose(w, "Accepter les 2 déplacements");
    assert_eq!(due_count(&session), 1);
}

/// T08 : aucun jour disponible, donc aucun déplacement, et tous les J restent visibles.
#[gpui::test]
async fn without_room_every_review_is_left_to_the_student(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let session = with_busy_day(&folder);
    let week = [
        Weekday::Mon,
        Weekday::Tue,
        Weekday::Wed,
        Weekday::Thu,
        Weekday::Fri,
        Weekday::Sat,
        Weekday::Sun,
    ];
    set_limits(&session, &week.map(|day| (day, Some(0))));
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "2");
    choose(w, "Voir ce qui est à trancher");
    sees(
        w,
        &[
            "à toi de trancher",
            "Mercredi 23 décembre 2026 : jour indisponible, 3 J de trop",
            "J0 · Maths · Fractions",
            "J0 · Maths · Aires",
            "J0 · Latin · Déclinaisons",
            "aucune place dans les 7 jours suivants",
            "Aucun jour libre à proposer.",
        ],
    );
    misses(w, "Accepter");
    choose(w, "Modifier les plafonds");
    sees(w, &["Mercredi : indisponible"]);
    assert_eq!(due_count(&session), 3);
}

/// Quatre J, une place ce jour et deux ensuite : le reste est visible, à trancher.
#[gpui::test]
async fn a_partial_spread_shows_moves_and_what_is_left(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let session = with_busy_day(&folder);
    add_course(&session, "Latin", "Verbes", "2026-12-23", "");
    let limits = [
        (Weekday::Mon, 0),
        (Weekday::Tue, 0),
        (Weekday::Wed, 1),
        (Weekday::Thu, 1),
        (Weekday::Fri, 0),
        (Weekday::Sat, 0),
        (Weekday::Sun, 0),
    ];
    set_limits(&session, &limits.map(|(day, limit)| (day, Some(limit))));
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "2");
    choose(w, "Voir la répartition proposée");
    sees(
        w,
        &[
            "Déplacements proposés (2)",
            "au jeudi 24 décembre 2026",
            "plafond de 1, 1 J de trop",
            "Les J listés ci-dessous y restent prévus.",
        ],
    );
    let left = shown(w);
    let left = left.iter().filter(|t| t.contains("aucune place dans"));
    assert_eq!(left.count(), 2);
    reach(w, "Accepter les 2 déplacements");
    double_click(w);
    sees(w, &["2 J déplacés.", "trop chargé"]);
    assert_eq!(due_count(&session), 2);
}

/// Une séance ouverte ici, dont le J est déplacé ailleurs, ne reçoit plus de score.
#[gpui::test]
async fn a_moved_review_closes_its_open_session(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "Somme");
    let session = folder.session();
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    choose(w, "J0 · Maths");
    w.simulate_keystrokes("end");
    set_limits(&session, &[(Weekday::Wed, Some(0))]);
    let proposal = session.calendar(View::Week, None).unwrap().overload;
    assert_eq!(session.accept(&proposal), Ok(Outcome::Applied));
    choose(w, "Confirmer 100 %");
    misses(w, "Somme");
    sees(w, &["Rien à faire aujourd’hui.", "Prochaines échéances"]);
    let shown = shown(w);
    assert!(
        shown
            .iter()
            .any(|t| t.contains("Modifié entre-temps") || t.contains("n’existe plus")),
        "{shown:#?}"
    );
    assert_eq!(session.agenda().unwrap().done.len(), 0);
}

#[gpui::test]
async fn an_unreadable_planning_is_not_shown_as_empty(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_busy_day(&folder);
    let db = rusqlite::Connection::open(folder.0.join(FILE)).unwrap();
    db.execute_batch("ALTER TABLE weekly_limits RENAME TO ailleurs")
        .unwrap();
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    for screen in ["2", "7"] {
        command(w, screen);
        sees(w, &["Memora n’a pas pu lire"]);
        misses(w, "sans limite");
    }
    db.execute_batch("ALTER TABLE ailleurs RENAME TO weekly_limits")
        .unwrap();
    choose(w, "Réessayer");
    sees(w, &["Mercredi : sans limite."]);
}

#[gpui::test]
async fn planning_and_limits_stay_visible_when_zoomed_in_a_small_window(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let session = with_busy_day(&folder);
    set_limits(
        &session,
        &[(Weekday::Wed, Some(1)), (Weekday::Thu, Some(0))],
    );
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    w.simulate_resize(size(px(420.), px(420.)));
    for _ in 0..8 {
        command(w, "=");
    }
    let tour = |w: &mut VisualTestContext, count: usize| {
        for _ in 0..count {
            tabs(w, 1);
            on_screen(w);
        }
    };
    command(w, "7");
    tour(w, 18);
    command(w, "2");
    tour(w, 14);
    choose(w, "Voir la répartition proposée");
    tour(w, 3);
    // Le texte sans contrôle se lit au clavier.
    let offset = |w: &mut VisualTestContext| {
        w.run_until_parked();
        w.update(|_, cx| cx.global::<PageScroll>().handle.offset().y)
    };
    command(w, "2");
    let top = offset(w);
    press(w, "pagedown");
    let lower = offset(w);
    assert!(lower < top, "{lower:?} {top:?}");
    press(w, "pageup");
    assert_eq!(offset(w), top);
    choose(w, "Mois");
    tour(w, 45);
    choose(w, "Jeudi 24 décembre 2026");
    on_screen(w);
}

/// Un J0 du jour par chapitre, « Chapitre 1 » en tête : le plus en retard.
fn with_chapters(folder: &Folder, count: u32) {
    let mut session = folder.session();
    session.create(details("Alix")).unwrap();
    for rank in 1..=count {
        let date = format!("2026-12-{:02}", 10 + rank);
        add_course(&session, "Maths", &format!("Chapitre {rank}"), &date, "");
    }
}

/// Chapitres des bulles autour du centre, dans l'ordre de lecture et de Tab.
fn bubbles(cx: &mut VisualTestContext) -> Vec<u32> {
    let tree = tree(cx);
    let nodes = tree["nodes"].as_object().unwrap();
    let names = |node: &Value| -> Vec<String> {
        let children = node["children"].as_array();
        let children = children.into_iter().flatten().filter_map(Value::as_str);
        children
            .filter_map(|id| described(&nodes[id]["aria"]))
            .collect()
    };
    let label = |node: &&Value| {
        let label = node["aria"]["label"].as_str().unwrap_or_default();
        label.starts_with("À faire aujourd’hui (") && node["aria"]["role"] == "Group"
    };
    let Some(orbit) = nodes.values().find(label) else {
        return Vec::new();
    };
    let rank = |name: &String| {
        let (_, title) = name.split_once("Chapitre ")?;
        title.split(' ').next()?.parse().ok()
    };
    names(orbit).iter().filter_map(rank).collect()
}

/// Place dans la page de la bulle d'un chapitre, défilement déduit.
fn place_of(cx: &mut VisualTestContext, chapter: u32) -> Point<Pixels> {
    reach(cx, &format!("J0 · Maths · Chapitre {chapter} "));
    let shown = cx.debug_bounds("focus").unwrap().origin;
    shown - cx.update(|_, cx| cx.global::<PageScroll>().handle.offset())
}

/// Depuis « Commencer », jusqu'au retour à Aujourd'hui.
fn pass_next(cx: &mut VisualTestContext) {
    choose(cx, "Commencer");
    cx.simulate_keystrokes("end");
    choose(cx, "Confirmer 100 %");
    choose(cx, "J terminé");
    choose(cx, "Revenir à Aujourd’hui");
}

/// T14, avec l'animation : le cinquième J prend la place libérée par le premier.
#[gpui::test]
async fn a_finished_review_leaves_its_place_to_the_next_one(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_chapters(&folder, 6);
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    assert_eq!(bubbles(w), [1, 2, 3, 4]);
    sees(w, &["0 J terminé sur 6", "Ensuite (2)"]);
    let (freed, kept) = (place_of(w, 1), place_of(w, 3));

    // « Commencer » ouvre le plus prioritaire.
    choose(w, "Commencer");
    sees(w, &["Chapitre 1", "J0 · cours du 11/12/2026"]);
    choose(w, "Quitter la séance");
    sees(w, &["0 J terminé sur 6"]);
    assert_eq!(bubbles(w), [1, 2, 3, 4]);

    pass_next(w);
    // Compté tout de suite ; sa place se libère à la fin de l'animation.
    sees(w, &["1 J terminé sur 6", "À faire aujourd’hui (5)"]);
    assert_eq!(bubbles(w), [2, 3, 4]);
    assert_eq!(focused(w).as_deref(), Some("Commencer"));
    land(w);
    sees(w, &["1 J terminé sur 6", "Ensuite (1)"]);
    assert_eq!(bubbles(w), [2, 3, 4, 5]);
    assert_eq!((place_of(w, 5), place_of(w, 3)), (freed, kept));

    // « Commencer » enchaîne sur le suivant.
    choose(w, "Commencer");
    sees(w, &["Chapitre 2"]);
}

#[gpui::test]
async fn an_interrupted_arrival_counts_its_review_once(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_chapters(&folder, 6);
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    pass_next(w);
    // Interrompue par une autre séance, puis par un autre écran.
    pass_next(w);
    sees(w, &["2 J terminés sur 6"]);
    command(w, "2");
    command(w, "1");
    sees(w, &["2 J terminés sur 6"]);
    assert_eq!(bubbles(w), [3, 4, 5, 6]);
    land(w);
    sees(w, &["2 J terminés sur 6"]);
    assert_eq!(folder.session().agenda().unwrap().done.len(), 2);
}

#[gpui::test]
async fn reduced_motion_updates_the_day_at_once(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_chapters(&folder, 5);
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    open_in(w, "Réglages", "Affichage");
    sees(w, &["Complètes = True", "Réduites = False"]);
    choose(w, "Réduites");
    sees(w, &["Réduites = True"]);
    command(w, "1");
    pass_next(w);
    sees(w, &["1 J terminé sur 5"]);
    assert_eq!(bubbles(w), [2, 3, 4, 5]);
    for _ in 0..4 {
        pass_next(w);
    }
    sees(w, &["5 J terminés sur 5", "Bravo ! Tous les J du jour"]);
}

/// Seule une dernière validation lance la fin, une fois le J arrivé au centre.
#[gpui::test]
async fn only_the_last_review_ends_the_day(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_chapters(&folder, 2);
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    pass_next(w);
    land(w);
    misses(w, "Tous les J");
    pass_next(w);
    sees(w, &["2 J terminés sur 2"]);
    misses(w, "Tous les J");
    land(w);
    sees(w, &["Bravo ! Tous les J du jour sont terminés."]);
    misses(w, "Commencer");
    misses(w, "À faire aujourd’hui");
    // Retrouvée plus tard, la journée est achevée sans relancer la fin.
    command(w, "2");
    command(w, "1");
    sees(
        w,
        &["2 J terminés sur 2", "Tous les J du jour sont terminés."],
    );
    misses(w, "Bravo");
}

/// Quitter le résultat par le menu montre la même arrivée et la même fin, une seule fois.
#[gpui::test]
async fn leaving_the_result_by_the_menu_still_ends_the_day(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_chapters(&folder, 1);
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    choose(w, "Commencer");
    w.simulate_keystrokes("end");
    choose(w, "Confirmer 100 %");
    choose(w, "J terminé");
    command(w, "2");
    command(w, "1");
    sees(w, &["1 J terminé sur 1"]);
    misses(w, "Tous les J");
    land(w);
    sees(w, &["Bravo ! Tous les J du jour sont terminés."]);
    command(w, "1");
    misses(w, "Bravo");
    assert_eq!(folder.session().agenda().unwrap().done.len(), 1);
}

/// Termine le J le plus prioritaire, puis quitte son résultat pour le planning.
fn pass_and_leave(cx: &mut VisualTestContext) {
    choose(cx, "Commencer");
    cx.simulate_keystrokes("end");
    choose(cx, "Confirmer 100 %");
    choose(cx, "J terminé");
    command(cx, "2");
}

#[gpui::test]
async fn coming_back_by_the_menu_keeps_the_other_bubbles_in_place(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_chapters(&folder, 6);
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    let (freed, kept) = (place_of(w, 1), place_of(w, 2));
    pass_and_leave(w);
    command(w, "1");
    assert_eq!(bubbles(w), [2, 3, 4]);
    land(w);
    assert_eq!(bubbles(w), [2, 3, 4, 5]);
    assert_eq!((place_of(w, 5), place_of(w, 2)), (freed, kept));
    // De même après une séance quittée sans rien terminer.
    choose(w, "Commencer");
    command(w, "2");
    command(w, "1");
    assert_eq!((place_of(w, 5), place_of(w, 2)), (freed, kept));
}

/// Une arrivée en attente ne passe ni au lendemain ni à un autre profil.
#[gpui::test]
async fn a_pending_arrival_never_outlives_its_day_or_its_profile(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_chapters(&folder, 1);
    let (state, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    pass_and_leave(w);
    come_back(w, 1);
    pass_bubble(&folder.session(), 100);
    command(w, "1");
    sees(
        w,
        &["1 J terminé sur 1", "Tous les J du jour sont terminés."],
    );
    misses(w, "Bravo");

    add_course(&folder.session(), "Maths", "Chapitre 2", "2026-12-24", "");
    command(w, "1");
    pass_and_leave(w);
    let alix = state.read_with(w, |s, _| s.profile().unwrap().id.clone());
    state.update(w, |s, cx| s.create(details("Noé"), cx));
    state.update(w, |s, cx| s.switch(&alix, cx));
    command(w, "1");
    sees(
        w,
        &["2 J terminés sur 2", "Tous les J du jour sont terminés."],
    );
    misses(w, "Bravo");
}

/// Le jour du contrôle suit deux jours libres, dont l'un reçoit la préparation.
fn prepare_exam(folder: &Folder, session: &Session, date: &str) -> NaiveDate {
    let store = Store::open(folder.0.join(FILE)).unwrap();
    let owner = &session.current().unwrap().id;
    let subject = session.subjects().unwrap()[0].id.clone();
    let chapter = session.chapters(&subject).unwrap()[0].id.clone();
    let date = date.parse().unwrap();
    let details = ExamDetails::new(subject, vec![chapter], ExamKind::Test, date);
    let exam = exams::create(&store, owner, details).unwrap();
    let proposal = preparations::preview(&store, owner, &exam.id, clock()).unwrap();
    preparations::accept(&store, owner, &proposal, clock()).unwrap();
    let accepted = preparations::for_exam(&store, owner, &exam.id).unwrap();
    assert_eq!(accepted.len(), 1);
    accepted[0].date
}

/// Une préparation (#19) prend une place dans la charge, sans être un J.
#[gpui::test]
async fn preparations_count_in_the_planning_and_the_limits(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let session = folder.session();
    // Contrôle le lendemain : la préparation rejoint le J d'aujourd'hui.
    let date = prepare_exam(&folder, &session, "2026-12-24");
    assert_eq!(date.to_string(), "2026-12-23");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "2");
    sees(
        w,
        &[
            "1 J et 1 préparation à faire, sans limite.",
            "À faire : 1 J et 1 préparation, terminés : 0.",
            "J et préparations par jour",
        ],
    );
    command(w, "7");
    write(w, "Mercredi", "1");
    sees(
        w,
        &["1 J et 1 préparation à faire, plafond de 1, 1 de trop"],
    );
    // Elle ne compte pas dans la progression des J.
    command(w, "1");
    sees(w, &["0 J terminé sur 1"]);
}

#[gpui::test]
async fn a_day_with_only_a_preparation_announces_no_review(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let session = folder.session();
    // Rien aujourd'hui pour la préparation : elle va au lendemain.
    set_limits(&session, &[(Weekday::Wed, Some(1))]);
    let date = prepare_exam(&folder, &session, "2026-12-25");
    assert_eq!(date.to_string(), "2026-12-24");
    let ahead = session.agenda().unwrap().upcoming;
    assert!(ahead.len() == 1 && ahead[0].entries.is_empty());
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    sees(w, &["0 J terminé sur 1"]);
    misses(w, "Prochaines échéances");
}

/// T21
#[gpui::test]
async fn an_empty_day_rests(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2027-01-12", "");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    sees(w, &["Rien à faire aujourd’hui.", "Prochaines échéances"]);
    for text in ["terminé", "Commencer", "Bravo"] {
        misses(w, text);
    }
    open_in(w, "Mes cours", "Nouveau J");
    sees(w, &["Date du cours (JJ/MM/AAAA)"]);
}

/// Les boutons de comparaison de la maquette, « Orbite », « Cerveau » et « Cristaux ».
#[gpui::test]
async fn the_three_mockup_buttons_are_nowhere(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_chapters(&folder, 1);
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    let check = |w: &mut VisualTestContext| {
        let mut names = shown(w);
        for _ in 0..20 {
            tabs(w, 1);
            names.extend(focused(w));
        }
        for name in names {
            for word in ["orbite", "cerveau", "crista", "moyenne"] {
                assert!(!name.to_lowercase().contains(word), "{name}");
            }
        }
    };
    check(w);
    pass_next(w);
    check(w);
    land(w);
    sees(w, &["Bravo"]);
    check(w);
}

#[gpui::test]
async fn the_size_of_bubbles_changes_neither_the_total_nor_the_order(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_chapters(&folder, 8);
    pass_bubble(&folder.session(), 100);
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    for (size, last) in [("Compacte", 7), ("Standard", 5), ("Grande", 4)] {
        open_in(w, "Réglages", "Affichage");
        choose(w, size);
        sees(w, &[&format!("{} J visibles à la fois", last - 1)]);
        command(w, "1");
        assert_eq!(bubbles(w), (2..=last).collect::<Vec<_>>(), "{size}");
        sees(w, &["1 J terminé sur 8", "À faire aujourd’hui (7)"]);
        sees(w, &[&format!("Ensuite ({})", 8 - last)]);
    }
}

/// Un chapitre garde sa bulle tant qu'il lui reste un J.
#[gpui::test]
async fn a_bubble_stays_while_its_chapter_has_reviews(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_chapters(&folder, 1);
    add_course(&folder.session(), "Maths", "Chapitre 1", "2026-12-12", "");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    sees(w, &["0 J terminé sur 2"]);
    choose(w, "Commencer");
    for _ in 0..2 {
        w.simulate_keystrokes("end");
        choose(w, "Confirmer 100 %");
    }
    choose(w, "Terminer J0");
    choose(w, "Quitter la séance");
    sees(w, &["1 J terminé sur 2"]);
    assert_eq!(bubbles(w), [1]);
    land(w);
    assert_eq!(bubbles(w), [1]);
    misses(w, "Tous les J");
}

/// Sans place pour des bulles, chaque J reste accessible en liste.
#[gpui::test]
async fn every_review_stays_within_reach_in_a_small_window(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_chapters(&folder, 6);
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    let visit = |w: &mut VisualTestContext| {
        for rank in 1..=6 {
            reach(w, &format!("J0 · Maths · Chapitre {rank} "));
            let view = w.update(|window, _| window.viewport_size());
            let focus = w.debug_bounds("focus").unwrap();
            assert!(focus.left() >= px(0.) && focus.right() <= view.width);
            // Très agrandi, un long libellé montre au moins son début.
            assert!(
                focus.top() >= px(0.) && focus.top() < view.height / 2.
                    || focus.bottom() <= view.height,
                "{focus:?}"
            );
        }
    };
    for _ in 0..2 {
        command(w, "=");
    }
    // 125 %, puis une petite fenêtre et 200 %.
    assert_eq!(bubbles(w), [1, 2, 3, 4]);
    visit(w);
    w.simulate_resize(size(px(420.), px(420.)));
    for _ in 0..8 {
        command(w, "=");
    }
    assert_eq!(bubbles(w), [0; 0]);
    sees(w, &["0 J terminé sur 6", "À faire aujourd’hui (6)"]);
    visit(w);
    // Sans place, pas d'animation : la journée avance tout de suite.
    pass_next(w);
    sees(w, &["1 J terminé sur 6", "À faire aujourd’hui (5)"]);
}
