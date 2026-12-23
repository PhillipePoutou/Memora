//! Fiches en blocs : lecture, éditeur, images, export, import et impression. Les dialogues
//! de fichiers sont simulés, les fichiers sont vrais.
use super::cards::{add, card, course, library, offset};
use super::*;
use crate::{files, pictures::tests::noise};
use image::ImageFormat;
use memora::domain::{
    sheet::{Block, Font, MAX_IMAGE_BYTES, Picture, Sheet, Span},
    support::{Kind, Support},
};

fn plain(text: &str) -> Vec<Span> {
    vec![Span::plain(text)]
}

fn add_sheet(session: &Session, title: &str, blocks: Vec<Block>) -> Support {
    let (chapter, _, subject) = course(session);
    let sheet = Sheet {
        title: title.into(),
        blocks,
    };
    session.create_sheet(&subject, sheet, &[chapter]).unwrap()
}

fn sheet(session: &Session, rank: usize) -> Sheet {
    let id = library(session, Kind::Sheet)[rank].id.clone();
    session.open_sheet(&id).unwrap().sheet
}

async fn fiches(folder: &Folder, cx: &mut TestAppContext) -> (Entity<AppState>, VisualTestContext) {
    let (state, mut window) = launch(folder, cx).await;
    choose(&mut window, "Cartes et fiches");
    choose(&mut window, "Fiches");
    (state, window)
}

fn pick(window: &mut VisualTestContext, path: PathBuf) {
    window.run_until_parked();
    window.simulate_path_prompt_response(|_| Some(vec![path]));
    window.run_until_parked();
}

fn save_as(window: &mut VisualTestContext, path: PathBuf) {
    window.run_until_parked();
    window.simulate_new_path_selection(|_| Some(path));
    window.run_until_parked();
}

/// Un profil et son cours, avec un dossier pour les fichiers choisis.
fn ready() -> (Folder, Folder) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "Somme");
    let chosen = Folder::new();
    fs::create_dir_all(&chosen.0).unwrap();
    (folder, chosen)
}

#[gpui::test]
async fn a_long_sheet_and_a_long_back_open_at_their_start(cx: &mut TestAppContext) {
    let (folder, _) = ready();
    let session = folder.session();
    let long: Vec<Block> = (1..=80)
        .map(|i| Block::Text(plain(&format!("Paragraphe {i}."))))
        .collect();
    add_sheet(&session, "Longue", long);
    let back = "Une ligne du verso.\n".repeat(80);
    add(&session, card("Longue carte", &back), Vec::new());
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    choose(w, "J0 · Maths");
    w.simulate_keystrokes("shift-right");
    choose(w, "Confirmer 10 %");
    choose(w, "Fiche : Longue");
    assert_eq!(offset(w), px(0.));
    choose(w, "Revenir à la séance");

    choose(w, "Cartes et fiches");
    choose(w, "Fiches");
    choose(w, "Fiche : Longue");
    assert_eq!(offset(w), px(0.));
    choose(w, "Revenir à la liste");
    choose(w, "Cartes");
    choose(w, "Carte : Longue carte");
    press(w, "enter");
    sees(w, &["Verso"]);
    assert_eq!(offset(w), px(0.));
}

#[gpui::test]
async fn unreadable_supports_are_told_in_the_session(cx: &mut TestAppContext) {
    let (folder, _) = ready();
    add_sheet(&folder.session(), "Règles", vec![Block::Text(plain("x"))]);
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    choose(w, "J0 · Maths");
    w.simulate_keystrokes("shift-right");
    let db = rusqlite::Connection::open(folder.0.join(FILE)).unwrap();
    let rename = |from: &str, to: &str| {
        let sql = format!("ALTER TABLE {from} RENAME TO {to}");
        db.execute_batch(&sql).unwrap();
    };
    rename("support_links", "ailleurs");
    choose(w, "Confirmer 10 %");
    sees(
        w,
        &[
            "Tes cartes et fiches ne se lisent pas pour l’instant.",
            "Somme = False",
        ],
    );
    misses(w, "Fiche : Règles");
    rename("ailleurs", "support_links");
    choose(w, "Réessayer");
    sees(w, &["Fiche : Règles"]);
    misses(w, "ne se lisent pas");
}

#[gpui::test]
async fn a_sheet_is_written_block_by_block_with_the_keyboard(cx: &mut TestAppContext) {
    let (folder, _) = ready();
    let (_, mut window) = fiches(&folder, cx).await;
    let w = &mut window;
    choose(w, "Nouvelle fiche");
    assert_eq!(focused(w).as_deref(), Some("Titre de la fiche = "));
    w.simulate_input("Fractions");
    choose(w, "Ajouter un bloc : Texte");
    // Le clavier attend dans le nouveau bloc.
    w.simulate_input("Un quotient");
    w.simulate_keystrokes("enter");
    w.simulate_input("de deux nombres");
    choose(w, "Gras, bloc 1");
    sees(w, &["Sélectionne d’abord le texte à mettre en forme"]);
    reach(w, "Texte");
    let word = if cfg!(target_os = "macos") {
        "alt-shift-left"
    } else {
        "ctrl-shift-left"
    };
    w.simulate_keystrokes(word);
    choose(w, "Gras, bloc 1");
    sees(w, &["Gras, bloc 1 = True"]);
    choose(w, "Surligné, bloc 1");
    choose(w, "Police : sans empattement, bloc 1");

    choose(w, "Ajouter un bloc : Définition");
    w.simulate_input("Numérateur");
    write(w, "Définition", "Le nombre du haut");
    choose(w, "Ajouter un bloc : Pictogramme");
    choose(w, "Enregistrer");
    sees(
        w,
        &["Bloc 3 (Pictogramme) : un bloc de la fiche est incomplet."],
    );
    assert!(library(&folder.session(), Kind::Sheet).is_empty());
    write(w, "Libellé du pictogramme", "À retenir");
    choose(w, "Important, bloc 3");
    choose(w, "Monter le bloc 3");
    choose(w, "Chapitre : Fractions");
    choose(w, "Enregistrer");
    sees(
        w,
        &[
            "Fiche ajoutée.",
            "Fractions",
            "★ À retenir",
            "de deux nombres",
        ],
    );

    let session = folder.session();
    let saved = sheet(&session, 0);
    assert_eq!(saved.title, "Fractions");
    let marked = Span {
        text: "nombres".into(),
        bold: true,
        highlight: true,
        font: Font::Serif,
    };
    assert_eq!(
        saved.blocks,
        [
            Block::Text(vec![Span::plain("Un quotient\nde deux "), marked]),
            Block::Pictogram {
                name: "important".into(),
                label: "À retenir".into(),
            },
            Block::Definition {
                term: plain("Numérateur"),
                text: plain("Le nombre du haut"),
            },
        ]
    );
    assert_eq!(
        library(&session, Kind::Sheet)[0].links,
        [course(&session).0]
    );

    choose(w, "Modifier la fiche");
    choose(w, "Retirer le bloc 2");
    choose(w, "Enregistrer");
    assert_eq!(sheet(&session, 0).blocks.len(), 2);
    // Et elle s'ouvre depuis la séance.
    command(w, "1");
    choose(w, "J0 · Maths");
    w.simulate_keystrokes("shift-right");
    choose(w, "Confirmer 10 %");
    choose(w, "Fiche : Fractions");
    sees(w, &["Numérateur", "Le nombre du haut"]);
}

#[gpui::test]
async fn an_unknown_block_and_the_formats_survive_an_edit(cx: &mut TestAppContext) {
    let (folder, chosen) = ready();
    let file = chosen.0.join("recue.memora.json");
    let unknown = r#"{"type":"video","v":1,"src":"  é  ","n":1.50}"#;
    let text = format!(
        r#"{{"format":"memora.fiche","version":1,"title":"Reçue","blocks":[
        {{"type":"text","v":1,"text":[{{"t":"a "}},{{"t":"gras","b":true}},{{"t":" z","font":"mono"}}]}},
        {unknown}]}}"#
    );
    fs::write(&file, text).unwrap();
    let (_, mut window) = fiches(&folder, cx).await;
    let w = &mut window;
    choose(w, "Importer une fiche…");
    pick(w, file);
    sees(
        w,
        &[
            "Fiche importée.",
            "Reçue",
            "Bloc non pris en charge",
            "a gras z",
        ],
    );
    let session = folder.session();
    let before = sheet(&session, 0);
    let version = library(&session, Kind::Sheet)[0].version;

    // Sans changement, rien n'est réécrit.
    choose(w, "Modifier la fiche");
    sees(w, &["Bloc 2 : Bloc non pris en charge"]);
    choose(w, "Enregistrer");
    assert_eq!(library(&session, Kind::Sheet)[0].version, version);

    choose(w, "Modifier la fiche");
    choose(w, "Monter le bloc 2");
    write(w, "Texte", "!");
    choose(w, "Enregistrer");
    let after = sheet(&session, 0);
    assert_eq!(after.blocks[0], before.blocks[1]);
    let Block::Unknown(kept) = &after.blocks[0] else {
        panic!("{after:?}");
    };
    assert_eq!(kept.raw(), unknown);
    let Block::Text(spans) = &after.blocks[1] else {
        panic!("{after:?}");
    };
    let read: Vec<_> = spans
        .iter()
        .map(|s| (s.text.as_str(), s.bold, s.font))
        .collect();
    assert_eq!(
        read,
        [
            ("a ", false, Font::Sans),
            ("gras", true, Font::Sans),
            (" z!", false, Font::Mono),
        ]
    );
}

#[gpui::test]
async fn pictures_are_reduced_and_a_broken_one_is_explained(cx: &mut TestAppContext) {
    let (folder, chosen) = ready();
    let photo = chosen.0.join("photo.png");
    let bytes = noise(1200, 800, ImageFormat::Png);
    assert!(bytes.len() > MAX_IMAGE_BYTES);
    fs::write(&photo, &bytes).unwrap();
    let broken = chosen.0.join("abimee.png");
    fs::write(&broken, &bytes[..bytes.len() / 3]).unwrap();
    let (_, mut window) = fiches(&folder, cx).await;
    let w = &mut window;
    choose(w, "Nouvelle fiche");
    w.simulate_input("Avec image");
    choose(w, "Ajouter un bloc : Schéma");
    pick(w, broken);
    sees(
        w,
        &["Cette image est illisible ou trop grande.", "Aucun bloc"],
    );
    choose(w, "Ajouter un bloc : Schéma");
    pick(w, chosen.0.join("absente.png"));
    sees(w, &["Ce fichier est illisible"]);
    choose(w, "Ajouter un bloc : Schéma");
    pick(w, photo);
    sees(w, &["1 bloc.", "Bloc 1 : Schéma"]);
    // Sans description, rien n'est enregistré.
    choose(w, "Enregistrer");
    sees(w, &["Bloc 1 (Schéma)"]);
    write(w, "Description de l’image", "Du bruit");
    let drawing = chosen.0.join("dessin.png");
    let small = noise(30, 20, ImageFormat::Png);
    fs::write(&drawing, &small).unwrap();
    choose(w, "Changer l’image du bloc 1");
    pick(w, drawing);
    choose(w, "Enregistrer");
    sees(w, &["Fiche ajoutée.", "Du bruit"]);
    let saved = sheet(&folder.session(), 0);
    let Block::Schema(figure) = &saved.blocks[0] else {
        panic!("{saved:?}");
    };
    assert_eq!(figure.picture, Picture::new(&small).unwrap());
    assert_eq!(figure.alt, "Du bruit");
}

#[gpui::test]
async fn a_thirteenth_picture_is_not_asked_for(cx: &mut TestAppContext) {
    let (folder, _) = ready();
    let picture = Picture::new(&noise(8, 8, ImageFormat::Png)).unwrap();
    let figure = Block::Schema(memora::domain::sheet::Figure {
        picture,
        alt: "a".into(),
        caption: String::new(),
    });
    add_sheet(&folder.session(), "Pleine", vec![figure; 12]);
    let (_, mut window) = fiches(&folder, cx).await;
    let w = &mut window;
    choose(w, "Fiche : Pleine");
    choose(w, "Modifier la fiche");
    reach(w, "Titre de la fiche");
    w.simulate_keystrokes("shift-tab shift-tab shift-tab");
    reach_back(w, "Ajouter un bloc : Illustration");
    press(w, "enter");
    sees(w, &["Une fiche a douze images au plus."]);
    assert!(!w.did_prompt_for_paths());
}

/// Remonte avec Maj+Tab, pour le bas d'un long formulaire.
fn reach_back(cx: &mut VisualTestContext, name: &str) {
    for _ in 0..60 {
        if focused(cx).unwrap_or_default().starts_with(name) {
            return;
        }
        cx.simulate_keystrokes("shift-tab");
    }
    panic!("« {name} » hors d'atteinte");
}

#[gpui::test]
async fn a_sheet_is_exported_then_imported_unchanged(cx: &mut TestAppContext) {
    let (folder, chosen) = ready();
    let figure = Block::Illustration(memora::domain::sheet::Figure {
        picture: Picture::new(&noise(30, 20, ImageFormat::Jpeg)).unwrap(),
        alt: "Photo".into(),
        caption: "Légende".into(),
    });
    add_sheet(&folder.session(), "La cellule : 1/2", vec![figure]);
    let (_, mut window) = fiches(&folder, cx).await;
    let w = &mut window;
    choose(w, "Fiche : La cellule");
    choose(w, "Exporter la fiche…");
    let file = chosen.0.join("cellule.memora.json");
    save_as(w, file.clone());
    sees(w, &["Fiche exportée : "]);
    choose(w, "Revenir à la liste");
    choose(w, "Importer une fiche…");
    pick(w, file);
    let session = folder.session();
    assert_eq!(library(&session, Kind::Sheet).len(), 2);
    assert_eq!(sheet(&session, 0), sheet(&session, 1));

    // Un fichier qui n'est pas une fiche, ou trop gros, ne crée rien.
    let other = chosen.0.join("autre.json");
    fs::write(&other, "{}").unwrap();
    choose(w, "Revenir à la liste");
    choose(w, "Importer une fiche…");
    pick(w, other.clone());
    sees(w, &["Ce fichier n'est pas une fiche lisible."]);
    let huge = fs::File::create(&other).unwrap();
    huge.set_len(13 * 1024 * 1024).unwrap();
    choose(w, "Importer une fiche…");
    pick(w, other);
    sees(w, &["Ce fichier est trop gros."]);
    assert_eq!(library(&session, Kind::Sheet).len(), 2);
}

#[gpui::test]
async fn printing_opens_a_private_page_removed_at_the_next_start(cx: &mut TestAppContext) {
    let (folder, _) = ready();
    add_sheet(
        &folder.session(),
        "À imprimer",
        vec![Block::Text(plain("<b>"))],
    );
    let (_, mut window) = fiches(&folder, cx).await;
    let w = &mut window;
    choose(w, "Fiche : À imprimer");
    choose(w, "Imprimer la fiche");
    let prints = folder.0.join(files::PRINTS);
    let printed: Vec<_> = fs::read_dir(&prints).unwrap().flatten().collect();
    assert_eq!(printed.len(), 1);
    let path = printed[0].path();
    let html = fs::read_to_string(&path).unwrap();
    assert!(
        html.contains("&lt;b&gt;") && !html.contains("<button"),
        "{html}"
    );
    let name = path.file_name().unwrap().to_string_lossy().into_owned();
    sees(w, &["Fiche ouverte pour l’impression", &name, "supprime"]);
    misses(w, "  ");
    // Fermée par le bouton de la fenêtre : la racine part avant que l'application quitte.
    w.update(|window, _| window.remove_window());
    w.run_until_parked();
    cx.update(|app| app.shutdown());
    assert!(!path.exists());

    fs::write(&path, "reste d'un arrêt brutal").unwrap();
    let (_, _window) = launch(&folder, cx).await;
    assert!(!path.exists());
}

#[gpui::test]
async fn an_unfinished_sheet_survives_another_screen(cx: &mut TestAppContext) {
    let (folder, _) = ready();
    let saved = add_sheet(&folder.session(), "Règles", vec![Block::Text(plain("Un"))]);
    let (_, mut window) = fiches(&folder, cx).await;
    let w = &mut window;
    choose(w, "Fiche : Règles");
    choose(w, "Modifier la fiche");
    write(w, "Texte", " deux");
    command(w, "1");
    misses(w, "Un deux");
    choose(w, "Cartes et fiches");
    sees(w, &["Texte = Un deux"]);
    choose(w, "Annuler");
    sees(w, &["Modifier la fiche", "Un"]);
    misses(w, "Un deux");

    // Modifiée ailleurs : la saisie reste, et un second accord la remplace.
    let session = folder.session();
    choose(w, "Modifier la fiche");
    write(w, "Texte", " à moi");
    let mut other = session.open_sheet(&saved.id).unwrap();
    other.sheet.title = "Autre".into();
    session
        .save_sheet(&saved.id, other.version, other.sheet)
        .unwrap();
    choose(w, "Enregistrer");
    sees(w, &["a été modifiée ailleurs", "Texte = Un à moi"]);
    assert_eq!(sheet(&session, 0).title, "Autre");
    choose(w, "Enregistrer");
    assert_eq!(sheet(&session, 0).title, "Règles");
}

#[gpui::test]
async fn the_pictures_of_a_closed_sheet_are_released(cx: &mut TestAppContext) {
    let (folder, _) = ready();
    let bytes = noise(16, 16, ImageFormat::Png);
    let picture = Picture::new(&bytes).unwrap();
    let kept = crate::screens::sheet_image(&picture);
    let figure = Block::Schema(memora::domain::sheet::Figure {
        picture,
        alt: "a".into(),
        caption: String::new(),
    });
    add_sheet(&folder.session(), "Image", vec![figure]);
    let (_, mut window) = fiches(&folder, cx).await;
    let w = &mut window;
    choose(w, "Fiche : Image");
    w.run_until_parked();
    assert!(w.update(|_, cx| kept.is_asset_cached(cx)));
    choose(w, "Revenir à la liste");
    w.run_until_parked();
    assert!(!w.update(|_, cx| kept.is_asset_cached(cx)));
}
