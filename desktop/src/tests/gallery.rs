//! Regarder l'interface : un profil fictif bien rempli, et ses écrans rendus en images par le
//! vrai moteur graphique, sans fenêtre ni autorisation. Rien n'est comparé : ces deux
//! commandes servent à l'œil, et ne tournent que sur demande (`--ignored`).
use super::records::add_note;
use super::*;
use memora::domain::{
    sheet::{Block, Sheet, Span},
    timetable::{Hours, Rhythm, SlotDetails, WeekLetter},
};

const TODAY: &str = "2026-12-23";

fn date(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

/// Cinq semaines de cours, de séances, de notes et de fiches, toutes inventées.
pub(super) fn fill(folder: &Folder) {
    let now = NOW.get();
    NOW.set(now - 40 * 86_400);
    let mut session = folder.session();
    session.create(details("Alix")).unwrap();
    let subjects = [
        ("Mathématiques", "mathematics"),
        ("Français", "french"),
        ("Histoire-géographie", "history-geography"),
        ("Anglais", "languages"),
        ("SVT", "life-earth-science"),
        ("Physique-chimie", "physics-chemistry"),
    ];
    for (rank, (name, icon)) in subjects.into_iter().enumerate() {
        let mut details = SubjectDetails::new(name, PALETTE[rank]);
        details.icon = icon.parse().unwrap();
        session.add_subject(details).unwrap();
    }
    let courses = [
        (
            40,
            "Mathématiques",
            "Théorème de Thalès",
            "Énoncé, Réciproque, Agrandissement",
        ),
        (
            36,
            "Histoire-géographie",
            "La Première Guerre mondiale",
            "Dates, Tranchées",
        ),
        (
            33,
            "SVT",
            "La respiration cellulaire",
            "Mitochondrie, Énergie",
        ),
        (
            28,
            "Anglais",
            "Present perfect",
            "Forme, Emplois, For et since",
        ),
        (
            21,
            "Physique-chimie",
            "Les ions",
            "Formule, Tests d’identification",
        ),
        (14, "Français", "Le Horla", "Narrateur, Champ lexical"),
        (
            7,
            "Mathématiques",
            "Fonctions affines",
            "Coefficient directeur",
        ),
        (
            4,
            "SVT",
            "Génétique et hérédité",
            "ADN, Chromosomes, Allèles",
        ),
        (
            1,
            "Histoire-géographie",
            "Les aires urbaines",
            "Centre, Couronne",
        ),
        (0, "Anglais", "Phrasal verbs", "Séparables, Inséparables"),
        (0, "Mathématiques", "Probabilités", "Événement, Arbre"),
    ];
    for back in (0..=40).rev() {
        NOW.set(now - back * 86_400);
        let session = folder.session();
        for (_, subject, chapter, notions) in courses.iter().filter(|c| c.0 == back) {
            let day = session.today().unwrap().to_string();
            add_course(&session, subject, chapter, &day, notions);
        }
        // Les derniers jours restent à faire, sauf un J du jour.
        let mut left = match back {
            0 => 1,
            1..=2 => 0,
            _ => 9,
        };
        while left > 0 && !session.agenda().unwrap().groups.is_empty() {
            pass_bubble(&session, 72 + (back * 7 + left * 5) % 28);
            left -= 1;
        }
    }
    let session = folder.session();
    use Weekday::{Fri, Mon, Sat, Sun, Thu, Tue, Wed};
    set_limits(
        &session,
        &[Mon, Tue, Wed, Thu, Fri, Sat, Sun].map(|day| (day, Some(5))),
    );
    let marks = [
        ("2026-11-20", 1300),
        ("2026-11-27", 1150),
        ("2026-12-04", 1450),
        ("2026-12-11", 1400),
        ("2026-12-18", 1650),
    ];
    for (day, mark) in marks {
        add_note(folder, &session, day, Some((mark, 2000)));
    }
    let found = session.subjects().unwrap();
    let subject = |name: &str| {
        found
            .iter()
            .find(|s| s.details.name == name)
            .unwrap()
            .id
            .clone()
    };
    for (name, day, start, end) in [
        ("Mathématiques", Weekday::Mon, "08:00", "09:00"),
        ("Français", Weekday::Tue, "10:00", "12:00"),
        ("Mathématiques", Weekday::Wed, "08:00", "09:00"),
        ("Anglais", Weekday::Wed, "09:00", "10:00"),
        ("SVT", Weekday::Wed, "10:15", "11:15"),
        ("Physique-chimie", Weekday::Thu, "14:00", "16:00"),
    ] {
        let hours = Hours::new(start.parse().unwrap(), end.parse().unwrap()).unwrap();
        let mut slot = SlotDetails::new(subject(name), day, hours, date("2026-11-02"));
        slot.rhythm = Rhythm::Weekly;
        session.save_slot(None, slot).unwrap();
    }
    session.set_week(date(TODAY), Some(WeekLetter::A)).unwrap();
    let maths = subject("Mathématiques");
    let chapters = session.chapters(&maths).unwrap();
    let exam = ExamDetails::new(
        maths.clone(),
        vec![chapters[0].id.clone()],
        ExamKind::Test,
        date("2026-12-28"),
    );
    let exam = session.create_exam(exam).unwrap();
    let proposal = session.propose_preparations(&exam.id).unwrap();
    session.accept_preparations(&proposal).unwrap();
    let links = vec![Target::Chapter(chapters[0].id.clone())];
    for (front, back) in [
        ("Que dit le théorème de Thalès ?", "Des droites parallèles…"),
        (
            "Quand utiliser la réciproque ?",
            "Pour montrer que deux droites sont parallèles.",
        ),
        (
            "Que devient l’aire dans un agrandissement de rapport k ?",
            "Multipliée par k².",
        ),
    ] {
        let content = Content::Card {
            front: front.into(),
            back: back.into(),
        };
        let draft = Draft {
            subject_id: maths.clone(),
            deck_id: None,
            content,
            links: links.clone(),
        };
        session.create_support(draft).unwrap();
    }
    let plain = |text: &str| vec![Span::plain(text)];
    let sheet = Sheet {
        title: "Thalès en une page".into(),
        blocks: vec![
            Block::Heading {
                level: 1,
                text: plain("Quand s’en servir"),
            },
            Block::Text(plain(
                "Deux droites sécantes, coupées par deux parallèles : les longueurs sont \
                 proportionnelles.",
            )),
            Block::Definition {
                term: plain("Réciproque"),
                text: plain("Si les rapports sont égaux, alors les droites sont parallèles."),
            },
        ],
    };
    session.create_sheet(&maths, sheet, &links).unwrap();
}

/// Remplit le dossier donné par `MEMORA_DATA_DIR`, pour y lancer ensuite l'application.
#[test]
#[ignore = "à la demande : MEMORA_DATA_DIR=… cargo test -p memora-desktop exemple -- --ignored"]
fn exemple() {
    let path = PathBuf::from(std::env::var_os("MEMORA_DATA_DIR").expect("MEMORA_DATA_DIR"));
    assert!(
        !path.join(FILE).exists(),
        "ce dossier contient déjà une base"
    );
    // Gardé après le test, contrairement aux autres dossiers.
    fill(&std::mem::ManuallyDrop::new(Folder(path)));
}

#[cfg(target_os = "macos")]
mod images {
    use super::*;
    use gpui::{AppContext, HeadlessAppContext, Size, WindowHandle};
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    use std::sync::Arc;

    struct Studio {
        cx: HeadlessAppContext,
        window: WindowHandle<Shell>,
        to: PathBuf,
    }

    impl Studio {
        fn new(folder: &Folder, to: PathBuf, view: Size<Pixels>) -> Self {
            let mut cx = HeadlessAppContext::with_platform(
                Arc::new(gpui_platform_apple::AppleTextSystem::new()),
                Arc::new(()),
                gpui_platform::current_headless_renderer,
            );
            cx.allow_parking();
            cx.update(window::prepare);
            let path = folder.0.clone();
            let window = cx
                .open_window(view, |window, cx| {
                    cx.new(|cx| Shell::new(Some(path), clock, window, cx))
                })
                .unwrap();
            cx.update(|cx| cx.set_reduce_motion(true));
            Self { cx, window, to }
        }

        fn state(&mut self, act: impl FnOnce(&mut AppState, &mut gpui::Context<AppState>)) {
            let window = self.window;
            self.cx
                .update_window(window.into(), |root, _, cx| {
                    let shell = root.downcast::<Shell>().unwrap();
                    let state = shell.read(cx).state().clone();
                    state.update(cx, act);
                })
                .unwrap();
            self.settle();
        }

        fn visit(&mut self, section: &'static str) {
            self.state(|state, cx| state.visit(section, cx));
        }

        fn keys(&mut self, keys: &'static str) {
            for key in keys.split(' ') {
                let keystroke = gpui::Keystroke::parse(key).unwrap();
                let up = gpui::KeyUpEvent {
                    keystroke: keystroke.clone(),
                };
                self.cx
                    .update_window(self.window.into(), |_, window, cx| {
                        window.dispatch_keystroke(keystroke, cx);
                        window.dispatch_event(gpui::InputEvent::to_platform_input(up), cx);
                    })
                    .unwrap();
                self.settle();
            }
        }

        fn settle(&mut self) {
            // Les images se décodent hors du fil d'affichage.
            for _ in 0..3 {
                self.cx.run_until_parked();
                self.cx
                    .update_window(self.window.into(), |_, window, cx| {
                        window.refresh();
                        window.draw(cx).clear(cx);
                    })
                    .unwrap();
            }
        }

        fn shoot(&mut self, name: &str) {
            self.settle();
            let image = self.cx.capture_screenshot(self.window.into()).unwrap();
            // Peu compressé : sans optimisation, l'encodage prendrait l'essentiel du temps.
            let file = fs::File::create(self.to.join(format!("{name}.png"))).unwrap();
            let fast = PngEncoder::new_with_quality(
                std::io::BufWriter::new(file),
                CompressionType::Fast,
                FilterType::NoFilter,
            );
            image.write_with_encoder(fast).unwrap();
        }
    }

    /// Gestes au clavier depuis un écran, pour voir ce qu'il ouvre.
    const STEPS: [(&str, &str, &str); 3] = [
        ("seance", "ecran-aujourdhui", "tab tab enter"),
        (
            "seance-notee",
            "ecran-aujourdhui",
            "tab tab enter end tab enter",
        ),
        ("mois", "ecran-planning", "tab tab enter"),
    ];

    /// Où paraît la mascotte (#34), et les gestes pour y arriver.
    const SCENES: [(&str, &str); 8] = [
        ("bienvenue", ""),
        ("jour-vide", ""),
        ("fin", ""),
        ("fin-masquee", ""),
        ("fin-preparation", ""),
        ("restitution", "tab tab enter"),
        ("aide", "tab tab enter shift-right tab enter"),
        ("souci", ""),
    ];

    fn staged(scene: &str) -> Folder {
        NOW.set(NOON);
        let folder = Folder::new();
        match scene {
            "bienvenue" => {
                folder.session().create(details("Alix")).unwrap();
            }
            "jour-vide" => with_course(&folder, "2026-12-24", ""),
            "aide" => mascot::failing(&folder, 2),
            _ => with_course(&folder, "2026-12-23", ""),
        }
        if scene.starts_with("fin") {
            let session = folder.session();
            if scene == "fin-preparation" {
                prepare_exam(&folder, &session, "2026-12-24");
            }
            pass_bubble(&session, 100);
            session.show_mascot(scene != "fin-masquee").unwrap();
        }
        if scene == "souci" {
            let db = rusqlite::Connection::open(folder.0.join(FILE)).unwrap();
            db.execute_batch("ALTER TABLE cycle_results RENAME TO ailleurs")
                .unwrap();
        }
        folder
    }

    /// Images dont le nom contient `MEMORA_ECRANS`, ou toutes. Une vue par fil : le rendu
    /// complet tient en une minute environ.
    #[test]
    #[ignore = "à la demande : MEMORA_IMAGES=… cargo test -p memora-desktop galerie -- --ignored"]
    fn galerie() {
        let to = PathBuf::from(std::env::var_os("MEMORA_IMAGES").expect("MEMORA_IMAGES"));
        fs::create_dir_all(&to).unwrap();
        let only = std::env::var("MEMORA_ECRANS").unwrap_or_default();
        let wanted = |name: &str| only.is_empty() || only.split(',').any(|o| name.contains(o));
        let folder = Folder::new();
        fill(&folder);
        let empty = Folder::new();
        empty.session().create(details("Alix")).unwrap();
        let views = [
            ("grand", size(px(1180.), px(760.)), 0),
            ("long", size(px(1180.), px(1900.)), 0),
            ("petit", size(px(420.), px(620.)), 0),
            ("zoom", size(px(1180.), px(760.)), 5),
            // La plus petite fenêtre au plus grand zoom, allongée pour tout voir.
            ("etroit", size(px(420.), px(2400.)), 5),
            ("vide", size(px(1180.), px(760.)), 0),
        ];
        let mut lots = Vec::new();
        for (view, size, zoom) in views {
            for theme in [Theme::Dark, Theme::Light] {
                let named = |name: &str| format!("{view}-{theme:?}-{name}").to_lowercase();
                let sections = crate::screens::sections().into_iter();
                let sections = sections.map(|s| (named(&s.id[6..]), s.id, ""));
                let steps = STEPS.into_iter().filter(|_| view != "vide");
                let steps = steps.map(|(name, id, keys)| (named(name), id, keys));
                let shots = sections.chain(steps).filter(|(name, _, _)| wanted(name));
                let shots: Vec<_> = shots.collect();
                let filled = if view == "vide" { &empty } else { &folder };
                let lot = |shots: &[_]| (filled, size, zoom, theme, shots.to_vec());
                lots.extend(shots.chunks(3).map(lot));
            }
        }
        // De petits lots sur huit fils au plus : la machine reste disponible.
        let lots = std::sync::Mutex::new(lots);
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    loop {
                        let Some(lot) = lots.lock().unwrap().pop() else {
                            return;
                        };
                        let (filled, size, zoom, theme, shots) = lot;
                        // Chacun sa copie : le thème se retient dans le profil.
                        let copy = Folder::new();
                        fs::create_dir_all(&copy.0).unwrap();
                        fs::copy(filled.0.join(FILE), copy.0.join(FILE)).unwrap();
                        let mut studio = Studio::new(&copy, to.clone(), size);
                        studio.state(|state, cx| {
                            let mut preferences = state.preferences();
                            preferences.theme = theme;
                            state.set_preferences(preferences, cx);
                            for _ in 0..zoom {
                                state.zoom_in(cx);
                            }
                        });
                        for (name, id, keys) in shots {
                            studio.visit(id);
                            if !keys.is_empty() {
                                studio.keys(keys);
                            }
                            studio.shoot(&name);
                        }
                    }
                });
            }
        });
        for theme in [Theme::Dark, Theme::Light] {
            for (scene, keys) in SCENES {
                for (view, view_size, zoom) in [
                    ("grand", size(px(1180.), px(760.)), 0),
                    ("petit", size(px(420.), px(620.)), 0),
                    ("etroit", size(px(420.), px(2400.)), 5),
                    ("haut", size(px(420.), px(900.)), 0),
                    ("moyen", size(px(900.), px(600.)), 0),
                    ("large", size(px(1180.), px(730.)), 0),
                ] {
                    let name = format!("{view}-{theme:?}-mascotte-{scene}").to_lowercase();
                    if !wanted(&name) {
                        continue;
                    }
                    let folder = staged(scene);
                    let mut studio = Studio::new(&folder, to.clone(), view_size);
                    studio.state(|state, cx| {
                        let mut preferences = state.preferences();
                        preferences.theme = theme;
                        state.set_preferences(preferences, cx);
                        for _ in 0..zoom {
                            state.zoom_in(cx);
                        }
                    });
                    studio.visit("ecran-aujourdhui");
                    if !keys.is_empty() {
                        studio.keys(keys);
                    }
                    studio.shoot(&name);
                }
            }
        }
        if wanted("accueil") {
            let size = size(px(1180.), px(760.));
            Studio::new(&Folder::new(), to, size).shoot("accueil");
        }
    }
}
