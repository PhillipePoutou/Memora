//! Réglages des rappels (#33). Rien n'est envoyé.
use super::*;
use memora::domain::reminder::{Kind, Setting};

fn setting(folder: &Folder, kind: Kind) -> (bool, String) {
    let Setting { enabled, at } = folder.session().reminders().unwrap().get(kind);
    (enabled, at.to_string())
}

async fn rappels(folder: &Folder, cx: &mut TestAppContext) -> VisualTestContext {
    let (_, mut window) = launch(folder, cx).await;
    open_in(&mut window, "Réglages", "Rappels");
    window
}

fn ready() -> Folder {
    let folder = Folder::new();
    folder.session().create(details("Alix")).unwrap();
    folder
}

#[gpui::test]
async fn reminders_are_off_at_first_and_said_not_to_be_sent(cx: &mut TestAppContext) {
    let folder = ready();
    let mut window = rappels(&folder, cx).await;
    let w = &mut window;
    sees(
        w,
        &[
            "Les rappels ne sont pas encore envoyés",
            "Rappel « J à faire » activé = False",
            "Rappel « Contrôles » activé = False",
            "Rappel « Réorganisation » activé = False",
            "Heure des J à faire (HH:MM) = 17:00",
            "Heure des contrôles (HH:MM) = 17:00",
            "Tes J t’attendent.",
        ],
    );
    assert_eq!(setting(&folder, Kind::Exams), (false, "17:00".into()));
}

#[gpui::test]
async fn each_type_keeps_its_own_switch_and_hour(cx: &mut TestAppContext) {
    let folder = ready();
    let mut window = rappels(&folder, cx).await;
    let w = &mut window;
    choose(w, "Rappel « J à faire » activé");
    assert_eq!(setting(&folder, Kind::DueReviews), (true, "17:00".into()));
    sees(
        w,
        &[
            "Rappel « J à faire » activé = True",
            "Rappel « J à faire » activé, à 17:00.",
        ],
    );
    // Entrée dans le champ enregistre l'heure de ce type seul.
    reach(w, "Heure des J à faire");
    w.simulate_keystrokes("end backspace backspace backspace backspace backspace");
    w.simulate_input("07:30");
    press(w, "enter");
    assert_eq!(setting(&folder, Kind::DueReviews), (true, "07:30".into()));
    assert_eq!(setting(&folder, Kind::Exams), (false, "17:00".into()));
    // Couper garde l'heure.
    choose(w, "Rappel « J à faire » activé");
    assert_eq!(setting(&folder, Kind::DueReviews), (false, "07:30".into()));
}

#[gpui::test]
async fn an_unreadable_hour_saves_nothing_and_stays_typed(cx: &mut TestAppContext) {
    let folder = ready();
    let mut window = rappels(&folder, cx).await;
    let w = &mut window;
    reach(w, "Heure des J à faire");
    w.simulate_input("9");
    press(w, "enter");
    sees(w, &["Écris l’heure comme 17:30"]);
    assert_eq!(setting(&folder, Kind::DueReviews), (false, "17:00".into()));
    // La saisie survit à l'activation et au changement d'écran.
    choose(w, "Rappel « J à faire » activé");
    open_in(w, "Mes cours", "Matières");
    open_in(w, "Réglages", "Rappels");
    sees(w, &["Heure des J à faire (HH:MM) = 17:009"]);
}
