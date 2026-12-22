//! Parcours complets au clavier, sur une vraie base dans un dossier temporaire.
use crate::{
    session::{FILE, Problem, Session},
    state::AppState,
    window::{self, Shell},
};
use gpui::{Entity, TestAppContext, VisualTestContext, px, size};
use memora::domain::{
    preferences::{CardSize, Theme},
    profile::ProfileDetails,
    program::{CollegeGrade, Program},
};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
};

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
        let (session, problem) = Session::open(Some(&self.0)).unwrap();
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
                gpui::AppContext::new(cx, |cx| Shell::new(Some(path), window, cx))
            })
        })
        .await
        .unwrap();
    let mut cx = VisualTestContext::from_window(opened.into(), cx);
    cx.simulate_resize(size(px(1180.), px(760.)));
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
        state.read_with(window, |s, _| s.notice().map(ToString::to_string))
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
    let show_display = if cfg!(target_os = "macos") {
        "cmd-2"
    } else {
        "ctrl-2"
    };
    window.simulate_keystrokes(show_display);
    tabs(&mut window, 4); // deux écrans, thème sombre, thème clair
    press(&mut window, "space");
    tabs(&mut window, 3); // compacte, standard, grande
    press(&mut window, "space");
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
    let zoom_in = if cfg!(target_os = "macos") {
        "cmd-="
    } else {
        "ctrl-="
    };
    for _ in 0..20 {
        window.simulate_keystrokes(zoom_in);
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
