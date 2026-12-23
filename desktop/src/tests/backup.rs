//! Sauvegarde et restauration (#42). Les dialogues de fichiers sont simulés, les fichiers
//! sont vrais.
use super::*;
use crate::{pictures::tests::noise, state::Work};
use image::ImageFormat;
use memora::domain::sheet::{Block, Figure, Picture, Sheet};
use std::path::Path;

/// Un profil avec un cours et une fiche illustrée, et un dossier pour les fichiers choisis.
fn ready() -> (Folder, Folder) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "Somme");
    let session = folder.session();
    let subject = session.subjects().unwrap()[0].id.clone();
    let figure = Block::Illustration(Figure {
        picture: Picture::new(&noise(30, 20, ImageFormat::Jpeg)).unwrap(),
        alt: "Photo".into(),
        caption: String::new(),
    });
    let sheet = Sheet {
        title: "La cellule".into(),
        blocks: vec![figure],
    };
    session.create_sheet(&subject, sheet, &[]).unwrap();
    let chosen = Folder::new();
    fs::create_dir_all(&chosen.0).unwrap();
    (folder, chosen)
}

async fn saving(folder: &Folder, cx: &mut TestAppContext) -> (Entity<AppState>, VisualTestContext) {
    let (state, mut window) = launch(folder, cx).await;
    open_in(&mut window, "Réglages", "Sauvegarde");
    (state, window)
}

fn pick(window: &mut VisualTestContext, path: &Path) {
    window.run_until_parked();
    window.simulate_path_prompt_response(|_| Some(vec![path.to_path_buf()]));
    window.run_until_parked();
}

fn save_as(window: &mut VisualTestContext, path: &Path) {
    window.run_until_parked();
    window.simulate_new_path_selection(|_| Some(path.to_path_buf()));
    window.run_until_parked();
}

fn names(folder: &Folder) -> Vec<String> {
    let session = folder.session();
    session.profiles().iter().map(|p| p.name.clone()).collect()
}

/// Exporte le profil de `folder` dans `file`, sans passer par l'écran.
fn archive(folder: &Folder, file: &Path) {
    let session = folder.session();
    let owner = session.current().unwrap().id.clone();
    let pictures = memora::domain::backup::Pictures::Included;
    crate::session::backup::export(&folder.0, &owner, NOON, pictures, file).unwrap();
}

#[gpui::test]
async fn an_export_says_what_it_holds_and_leaves_pictures_out_unless_asked(
    cx: &mut TestAppContext,
) {
    let (folder, chosen) = ready();
    let (_, mut window) = saving(&folder, cx).await;
    let w = &mut window;
    sees(
        w,
        &[
            "Le fichier n’est pas chiffré",
            "l’établissement",
            "Emporter les images : 1 image",
        ],
    );
    let without = chosen.0.join("sans.memora");
    choose(w, "Choisir où enregistrer…");
    save_as(w, &without);
    sees(
        w,
        &[
            "Sauvegarde enregistrée : ",
            "Profil « Alix », sauvegardé le",
            "1 matière, 1 chapitre, 1 cours",
            "Non emportées : 1 image.",
        ],
    );
    let with = chosen.0.join("avec.memora");
    choose(w, "Emporter les images");
    choose(w, "Choisir où enregistrer…");
    save_as(w, &with);
    misses(w, "Non emportées");
    assert!(fs::metadata(&with).unwrap().len() > fs::metadata(&without).unwrap().len());
}

#[gpui::test]
async fn an_export_never_replaces_a_file_and_can_be_given_up(cx: &mut TestAppContext) {
    let (folder, chosen) = ready();
    let taken = chosen.0.join("pris.memora");
    fs::write(&taken, "autre chose").unwrap();
    let (state, mut window) = saving(&folder, cx).await;
    let w = &mut window;
    choose(w, "Choisir où enregistrer…");
    // Rien n'est encore en cours tant que le nom n'est pas choisi.
    sees(w, &["Choix du fichier…"]);
    misses(w, "en cours");
    w.simulate_new_path_selection(|_| None);
    w.run_until_parked();
    assert!(state.read_with(w, |s, _| !s.desk().busy() && s.desk().exported().is_none()));
    choose(w, "Choisir où enregistrer…");
    save_as(w, &taken);
    sees(
        w,
        &[
            "n’en remplace jamais",
            "La sauvegarde n’a pas été enregistrée.",
        ],
    );
    assert_eq!(fs::read_to_string(&taken).unwrap(), "autre chose");
}

#[gpui::test]
async fn a_new_device_shows_the_content_before_restoring_it(cx: &mut TestAppContext) {
    let (folder, chosen) = ready();
    let file = chosen.0.join("alix.memora");
    archive(&folder, &file);
    let new = Folder::new();
    let (state, mut window) = launch(&new, cx).await;
    let w = &mut window;
    choose(w, "Restaurer une sauvegarde");
    misses(w, "Enregistrer ce profil");
    choose(w, "Choisir une sauvegarde…");
    pick(w, &file);
    sees(
        w,
        &[
            "Contenu de cette sauvegarde",
            "Profil « Alix »",
            "1 carte ou fiche",
        ],
    );
    assert!(names(&new).is_empty());
    choose(w, "Restaurer ce profil");
    sees(w, &["Profil « Alix » ajouté à cet appareil."]);
    assert_eq!(names(&new), ["Alix"]);
    assert_eq!(name(&state, w), None);
    choose(w, "Ouvrir Alix");
    assert_eq!(name(&state, w).as_deref(), Some("Alix"));
    assert!(state.read_with(w, |s, _| s.desk().restored().is_none()));
    let restored = new.session();
    let original = folder.session();
    assert_eq!(
        restored.agenda().unwrap().groups.len(),
        original.agenda().unwrap().groups.len()
    );
}

#[gpui::test]
async fn a_duplicate_is_shown_and_kept_only_after_an_agreement(cx: &mut TestAppContext) {
    let (folder, chosen) = ready();
    let file = chosen.0.join("alix.memora");
    archive(&folder, &file);
    let (_, mut window) = saving(&folder, cx).await;
    let w = &mut window;
    choose(w, "Choisir une sauvegarde…");
    pick(w, &file);
    sees(w, &["Déjà sur cet appareil : « Alix », même nom"]);
    misses(w, "Restaurer ce profil");
    choose(w, "Garder les deux…");
    sees(w, &["Rien n’est remplacé ni fusionné."]);
    assert_eq!(names(&folder).len(), 1);
    choose(w, "Annuler");
    misses(w, "Contenu de cette sauvegarde");
    assert_eq!(names(&folder).len(), 1);
    choose(w, "Choisir une sauvegarde…");
    pick(w, &file);
    choose(w, "Garder les deux…");
    choose(w, "Oui, garder les deux");
    sees(
        w,
        &["Profil « Alix » restauré. Le profil ouvert n’a pas changé."],
    );
    assert_eq!(names(&folder), ["Alix", "Alix"]);
}

#[gpui::test]
async fn a_damaged_or_foreign_file_changes_nothing(cx: &mut TestAppContext) {
    let (folder, chosen) = ready();
    let file = chosen.0.join("alix.memora");
    archive(&folder, &file);
    let mut bytes = fs::read(&file).unwrap();
    bytes.truncate(bytes.len() - 20);
    let damaged = chosen.0.join("abime.memora");
    fs::write(&damaged, bytes).unwrap();
    let newer = chosen.0.join("futur.memora");
    fs::write(&newer, "MEMORA-ARCHIVE 9\n").unwrap();
    let foreign = chosen.0.join("photo.jpg");
    fs::write(&foreign, "autre").unwrap();
    let (_, mut window) = saving(&folder, cx).await;
    let w = &mut window;
    for (path, cause) in [
        (&damaged, "L’archive est abîmée"),
        (&newer, "version non prise en charge"),
        (&foreign, "pas une archive Memora"),
        (&chosen.0, "pas un fichier ordinaire"),
    ] {
        choose(w, "Choisir une sauvegarde…");
        pick(w, path);
        let shown = shown(w);
        let cause = cause.replace('’', "'");
        let found = shown
            .iter()
            .any(|s| s.replace('’', "'").contains(&cause) && s.contains("Rien n’a été modifié"));
        assert!(found, "{cause} : {shown:#?}");
        misses(w, "Contenu de cette sauvegarde");
    }
    assert_eq!(names(&folder), ["Alix"]);
}

/// Avance tâche par tâche jusqu'à ce que le travail soit lancé, sans le terminer.
fn until_working(state: &Entity<AppState>, w: &mut VisualTestContext) {
    while state.read_with(w, |s, _| s.desk().working().is_none()) {
        assert!(w.executor().tick(), "le travail n'a pas commencé");
    }
}

#[gpui::test]
async fn while_saving_nothing_is_written_nor_started_twice(cx: &mut TestAppContext) {
    let (folder, chosen) = ready();
    let file = chosen.0.join("alix.memora");
    let (state, mut window) = saving(&folder, cx).await;
    let w = &mut window;
    choose(w, "Choisir où enregistrer…");
    w.run_until_parked();
    w.simulate_new_path_selection(|_| Some(file.clone()));
    until_working(&state, w);
    w.update(|_, cx| {
        state.update(cx, |s, cx| {
            assert_eq!(s.desk().working(), Some(Work::Export));
            s.export_backup(cx);
            s.choose_archive(cx);
            let mut preferences = s.preferences();
            preferences.theme = Theme::Light;
            s.set_preferences(preferences, cx);
            assert_eq!(s.theme(), Theme::Dark);
            assert!(!s.create(details("Noé"), cx));
            assert!(s.notice().unwrap().text.contains("rien ne s’enregistre"));
            // Lire reste possible.
            assert!(s.consult(cx, |session| session.today()).is_ok());
            // Changer d'écran n'abandonne rien.
            s.visit(crate::screens::planning::SECTION.id, cx);
        });
    });
    assert!(!w.did_prompt_for_new_path());
    assert!(!w.did_prompt_for_paths());
    w.run_until_parked();
    assert!(state.read_with(w, |s, _| s.desk().working().is_none()));
    sees(w, &["Sauvegarde enregistrée : "]);
    open_in(w, "Réglages", "Sauvegarde");
    sees(w, &["Sauvegarde enregistrée : ", "Profil « Alix »"]);
    assert!(fs::metadata(&file).unwrap().len() > 0);
    assert_eq!(names(&folder), ["Alix"]);
}

#[gpui::test]
async fn every_menu_entry_stays_on_screen(cx: &mut TestAppContext) {
    let (folder, _) = ready();
    let (state, mut window) = launch(&folder, cx).await;
    // Les plus basses fenêtres où le menu reste vertical, un long message au-dessus.
    for (width, height) in [(740., 736.), (740., 760.), (1180., 736.)] {
        window.simulate_resize(size(px(width), px(height)));
        let long = "un long message qui passe à la ligne ".repeat(4);
        window.update(|_, cx| state.update(cx, |s, cx| s.refuse(&long, cx)));
        reach(&mut window, "Réglages");
        window.run_until_parked();
        let entry = window.debug_bounds("focus").expect("menu visible");
        assert!(
            entry.bottom() <= px(height),
            "{width} × {height} : {entry:?}"
        );
    }
}

#[gpui::test]
async fn another_profile_sees_nothing_of_a_backup_left_behind(cx: &mut TestAppContext) {
    let (folder, chosen) = ready();
    let mut session = folder.session();
    let alix = session.current().unwrap().id.clone();
    session.create(details("Noé")).unwrap();
    let noe = session.current().unwrap().id.clone();
    session.switch(&alix).unwrap();
    let (state, mut window) = saving(&folder, cx).await;
    let w = &mut window;
    choose(w, "Emporter les images");
    let file = chosen.0.join("alix.memora");
    choose(w, "Choisir où enregistrer…");
    save_as(w, &file);
    // Profil changé pendant que le nom se choisit.
    choose(w, "Choisir où enregistrer…");
    w.run_until_parked();
    w.update(|_, cx| state.update(cx, |s, cx| s.switch(&noe, cx)));
    sees(w, &["aucune sauvegarde n’a été enregistrée"]);
    assert!(state.read_with(w, |s, _| {
        let desk = s.desk();
        !desk.busy() && desk.exported().is_none() && !desk.with_pictures()
    }));
    open_in(w, "Réglages", "Sauvegarde");
    misses(w, "Sauvegarde enregistrée");
}

#[gpui::test]
async fn the_keyboard_stays_near_what_was_just_done(cx: &mut TestAppContext) {
    let (folder, chosen) = ready();
    let file = chosen.0.join("alix.memora");
    let (_, mut window) = saving(&folder, cx).await;
    let w = &mut window;
    choose(w, "Choisir où enregistrer…");
    save_as(w, &file);
    assert_eq!(focused(w).as_deref(), Some("Choisir où enregistrer…"));
    choose(w, "Choisir une sauvegarde…");
    sees(w, &["Choix du fichier…"]);
    misses(w, "en cours");
    pick(w, &file);
    assert_eq!(focused(w).as_deref(), Some("Choisir une sauvegarde…"));
    choose(w, "Garder les deux…");
    assert_eq!(focused(w).as_deref(), Some("Oui, garder les deux"));
    press(w, "enter");
    w.run_until_parked();
    assert_eq!(focused(w).as_deref(), Some("Choisir une sauvegarde…"));
    assert_eq!(names(&folder).len(), 2);
}
