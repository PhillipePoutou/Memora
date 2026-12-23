//! Icônes de matières (#35) : choix dans les matières, et la même partout.
use super::records::add_note;
use super::*;
use memora::{domain::subject::Subject, usecases::subjects};

const TODAY: &str = "2026-12-23";

fn maths(folder: &Folder) -> Subject {
    folder.session().subjects().unwrap().remove(0)
}

fn ready() -> Folder {
    let folder = Folder::new();
    with_course(&folder, TODAY, "");
    folder
}

/// Change l'icône comme le ferait une autre fenêtre.
fn set_icon(folder: &Folder, icon: &str) {
    let session = folder.session();
    let owner = session.current().unwrap().id.clone();
    let subject = maths(folder);
    let store = Store::open(folder.0.join(FILE)).unwrap();
    subjects::change_icon(&store, &owner, &subject.id, subject.version, icon).unwrap();
}

/// L'icône est dessinée, sur 16 px au zoom normal.
#[track_caller]
fn drawn(window: &mut VisualTestContext, selector: &'static str) {
    shown(window);
    let bounds = window.debug_bounds(selector);
    let bounds = bounds.unwrap_or_else(|| panic!("{selector} absente"));
    assert_eq!(bounds.size, size(px(16.), px(16.)), "{selector}");
}

#[gpui::test]
async fn an_icon_is_previewed_then_saved_and_keeps_the_color(cx: &mut TestAppContext) {
    let folder = ready();
    let before = maths(&folder);
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    open_in(w, "Mes cours", "Matières");
    drawn(w, "icone-generic");
    choose(w, "Changer l’icône de Maths");
    assert_eq!(focused(w).as_deref(), Some("Générique = True"));
    choose(w, "Mathématiques");
    // L'option choisie garde le clavier.
    assert_eq!(focused(w).as_deref(), Some("Mathématiques = True"));
    sees(w, &["Aperçu : Pictogramme de mathématiques"]);
    assert_eq!(maths(&folder), before);
    choose(w, "Enregistrer l’icône");
    sees(
        w,
        &["Icône enregistrée : Maths.", "Pictogramme de mathématiques"],
    );
    misses(w, "Aperçu :");
    assert_eq!(focused(w).as_deref(), Some("Changer l’icône de Maths"));
    let after = maths(&folder);
    assert_eq!(after.details.icon.as_str(), "mathematics");
    assert_eq!(after.details.color, before.details.color);
    choose(w, "Changer l’icône de Maths");
    choose(w, "Musique");
    choose(w, "Annuler");
    assert_eq!(maths(&folder), after);
}

#[gpui::test]
async fn the_same_icon_is_shown_in_today_planning_and_statistics(cx: &mut TestAppContext) {
    let folder = ready();
    add_note(&folder, &folder.session(), "2026-12-18", Some((1500, 2000)));
    set_icon(&folder, "mathematics");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    // La bulle du jour.
    drawn(w, "icone-mathematics");
    choose(w, "Planning");
    drawn(w, "icone-mathematics");
    sees(w, &["Pictogramme de mathématiques"]);
    choose(w, "Statistiques");
    drawn(w, "icone-mathematics");
    sees(w, &["Pictogramme de mathématiques", "Maths : 15 sur 20."]);
    choose(w, "Historique des J");
    drawn(w, "icone-mathematics");
}

#[gpui::test]
async fn an_unknown_icon_is_replaced_without_losing_the_subject(cx: &mut TestAppContext) {
    let folder = ready();
    set_icon(&folder, "astronomie");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    drawn(w, "icone-generic");
    open_in(w, "Mes cours", "Matières");
    sees(w, &["Maths", "Pictogramme de matière"]);
    choose(w, "Changer l’icône de Maths");
    choose(w, "Enregistrer l’icône");
    assert_eq!(maths(&folder).details.icon.as_str(), "astronomie");
    assert_eq!(maths(&folder).details.name, "Maths");
}
