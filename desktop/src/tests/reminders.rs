//! Réglages et envoi des rappels (#33). Aucune vraie notification : le système est factice.
use super::*;
use crate::reminders::{Notifier, Outlet, Service, Status, journal};
use memora::domain::{
    reminder::{Kind, Permission, Setting},
    timetable::ClockTime,
};
use std::sync::{Arc, Mutex};

/// 17 h à Paris, le 23 décembre 2026 : quatre heures après midi UTC.
const FIVE: i64 = NOON + 4 * 3600;
const DAY: i64 = 86_400;

#[derive(Default)]
struct Said {
    sent: Vec<String>,
    /// Lectures de l'autorisation.
    asked: usize,
    refused: bool,
    broken: bool,
    /// Le système ne répond pas avant ce délai.
    silent: Option<std::time::Duration>,
}

#[derive(Default)]
struct Fake(Mutex<Said>);

impl Fake {
    fn sent(&self) -> Vec<String> {
        self.0.lock().unwrap().sent.clone()
    }
}

impl Notifier for Fake {
    fn permission(&self) -> Permission {
        let mut said = self.0.lock().unwrap();
        said.asked += 1;
        if said.refused {
            Permission::Denied
        } else {
            Permission::Granted
        }
    }

    fn send(&self, text: &str) -> Result<(), String> {
        let silent = self.0.lock().unwrap().silent;
        if let Some(delay) = silent {
            std::thread::sleep(delay);
        }
        let mut said = self.0.lock().unwrap();
        if said.broken {
            return Err("service absent".into());
        }
        said.sent.push(text.to_owned());
        Ok(())
    }

    fn about(&self) -> &'static str {
        "Système factice."
    }
}

fn service(folder: &Folder) -> (Service, Arc<Fake>) {
    let fake = Arc::new(Fake::default());
    (Service::new(folder.0.clone(), clock, fake.clone()), fake)
}

fn set(session: &Session, kind: Kind, enabled: bool, minutes: u16) {
    let at = ClockTime::from_minutes(minutes).unwrap();
    session.set_reminder(kind, Setting { enabled, at }).unwrap();
}

/// Un profil avec un J0 aujourd'hui et le rappel des J à 17 h.
fn due_at_five() -> Folder {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "Addition");
    set(&folder.session(), Kind::DueReviews, true, 17 * 60);
    folder
}

/// Passe à cet instant et fait un passage.
fn at(service: &mut Service, instant: i64) -> (Status, u64) {
    NOW.set(instant);
    let (status, wait) = service.check();
    (status, wait.as_secs())
}

const DUE: &str = "Tes J t’attendent.";

#[test]
fn a_reminder_leaves_once_at_its_hour_even_after_a_restart() {
    let folder = due_at_five();
    let (mut first, fake) = service(&folder);
    let ready = Status::Ready("Système factice.");
    assert_eq!(at(&mut first, FIVE - 3600), (ready.clone(), 60));
    // L'attente s'arrête à l'heure du rappel.
    assert_eq!(at(&mut first, FIVE - 7).1, 7);
    assert_eq!(fake.sent(), [""; 0]);
    assert_eq!(at(&mut first, FIVE).0, ready);
    assert_eq!(fake.sent(), [DUE]);
    at(&mut first, FIVE + 60);
    // Relancé, horloge reculée avant l'heure : l'identifiant est parti.
    let (mut again, other) = service(&folder);
    at(&mut again, FIVE - 60);
    at(&mut again, FIVE);
    assert_eq!(other.sent(), [""; 0]);
    assert_eq!(fake.sent(), [DUE]);
    // Le journal ne dit que le type et l'instant.
    let kept = fs::read_to_string(folder.0.join(journal::FILE)).unwrap();
    assert_eq!(kept, format!("memora.rappel.reviews.{FIVE}\n"));
    // Le lendemain, le J toujours à faire rappelle de nouveau.
    at(&mut first, FIVE + DAY - 10);
    at(&mut first, FIVE + DAY);
    assert_eq!(fake.sent(), [DUE, DUE]);
}

#[test]
fn two_running_copies_send_one_reminder() {
    let folder = due_at_five();
    let (mut first, one) = service(&folder);
    let (mut second, two) = service(&folder);
    at(&mut first, FIVE - 30);
    at(&mut second, FIVE - 30);
    at(&mut first, FIVE);
    at(&mut second, FIVE);
    assert_eq!(one.sent().len() + two.sent().len(), 1);
}

#[test]
fn what_is_switched_off_or_done_is_read_again_before_sending() {
    let folder = due_at_five();
    let (mut running, fake) = service(&folder);
    at(&mut running, FIVE - 30);
    set(&folder.session(), Kind::DueReviews, false, 17 * 60);
    assert_eq!(at(&mut running, FIVE).0, Status::Off);

    let folder = due_at_five();
    let (mut running, done) = service(&folder);
    at(&mut running, FIVE - 30);
    pass_bubble(&folder.session(), 90);
    at(&mut running, FIVE);
    assert_eq!((fake.sent(), done.sent()), (Vec::new(), Vec::new()));

    let folder = due_at_five();
    let (mut running, moved) = service(&folder);
    at(&mut running, FIVE - 30);
    let session = folder.session();
    let groups = session.agenda().unwrap().groups;
    let cycle = groups[0].items[0].card.cycle_id.clone();
    let later = "2026-12-28".parse().unwrap();
    let preview = session.preview_move(&cycle, later).unwrap();
    session.confirm_move(&preview, true).unwrap();
    at(&mut running, FIVE);
    assert_eq!(moved.sent(), [""; 0]);
}

#[test]
fn a_new_hour_replaces_the_old_one_and_a_past_hour_is_not_caught_up() {
    let folder = due_at_five();
    let (mut running, fake) = service(&folder);
    at(&mut running, FIVE - 3600);
    set(&folder.session(), Kind::DueReviews, true, 18 * 60);
    at(&mut running, FIVE);
    assert_eq!(fake.sent(), [""; 0]);
    at(&mut running, FIVE + 3600);
    assert_eq!(fake.sent(), [DUE]);

    // Lancé après l'heure, ou heure choisie déjà passée : rien.
    let folder = due_at_five();
    let (mut late, fake) = service(&folder);
    at(&mut late, FIVE + 5);
    set(&folder.session(), Kind::DueReviews, true, 16 * 60);
    at(&mut late, FIVE + 10);
    assert_eq!(fake.sent(), [""; 0]);
}

#[test]
fn after_a_sleep_only_the_same_day_is_sent() {
    let folder = due_at_five();
    let (mut running, fake) = service(&folder);
    at(&mut running, FIVE - 30);
    // Réveil trois heures après : encore le 23.
    at(&mut running, FIVE + 3 * 3600);
    assert_eq!(fake.sent(), [DUE]);

    let folder = due_at_five();
    let (mut running, fake) = service(&folder);
    at(&mut running, FIVE - 30);
    // Réveil le 24 après minuit : le rappel du 23 est périmé.
    at(&mut running, FIVE + 8 * 3600);
    assert_eq!(fake.sent(), [""; 0]);
    at(&mut running, FIVE + DAY);
    assert_eq!(fake.sent(), [DUE]);
}

#[test]
fn a_reminder_just_before_midnight_leaves_on_its_day() {
    let folder = due_at_five();
    set(&folder.session(), Kind::DueReviews, true, 23 * 60 + 59);
    let midnight = FIVE + 7 * 3600;
    let (mut running, fake) = service(&folder);
    at(&mut running, midnight - 90);
    at(&mut running, midnight - 60);
    assert_eq!(fake.sent(), [DUE]);
}

#[test]
fn another_time_zone_moves_the_reminder() {
    let folder = due_at_five();
    let (mut running, fake) = service(&folder);
    at(&mut running, FIVE - 7200);
    let session = folder.session();
    let profile = session.current().unwrap();
    let mut moved = profile.details.clone();
    moved.time_zone = "Europe/London".parse().unwrap();
    let store = Store::open(folder.0.join(FILE)).unwrap();
    memora::usecases::profiles::update(&store, &profile.id, profile.version, moved).unwrap();
    at(&mut running, FIVE);
    assert_eq!(fake.sent(), [""; 0]);
    at(&mut running, FIVE + 3600);
    assert_eq!(fake.sent(), [DUE]);
}

#[test]
fn every_profile_is_reminded_whichever_is_open() {
    let folder = due_at_five();
    let (mut running, fake) = service(&folder);
    at(&mut running, FIVE - 30);
    folder.session().create(details("Noé")).unwrap();
    at(&mut running, FIVE);
    assert_eq!(fake.sent(), [DUE]);
}

#[test]
fn the_system_is_left_alone_until_a_reminder_is_switched_on() {
    let folder = Folder::new();
    let (mut running, fake) = service(&folder);
    assert_eq!(at(&mut running, NOON).0, Status::Off);
    with_course(&folder, "2026-12-23", "Addition");
    assert_eq!(at(&mut running, FIVE - 30).0, Status::Off);
    assert_eq!(at(&mut running, FIVE).0, Status::Off);
    assert_eq!(fake.0.lock().unwrap().asked, 0);
    assert!(!folder.0.join(journal::FILE).exists());
}

#[test]
fn a_refusal_or_a_breakdown_is_said_and_blocks_nothing() {
    let folder = due_at_five();
    let (mut running, fake) = service(&folder);
    fake.0.lock().unwrap().refused = true;
    assert_eq!(at(&mut running, FIVE - 30).0, Status::Refused);
    at(&mut running, FIVE);
    assert_eq!(fake.sent(), [""; 0]);

    let (mut running, fake) = service(&folder);
    fake.0.lock().unwrap().broken = true;
    at(&mut running, FIVE - 30);
    let failed = Status::Failed("service absent".into());
    assert_eq!(at(&mut running, FIVE).0, failed);
    // Un envoi raté n'est pas retenté.
    fake.0.lock().unwrap().broken = false;
    assert_eq!(at(&mut running, FIVE + 30).0, failed);
    assert_eq!(fake.sent(), [""; 0]);
    // Les données restent utilisables.
    assert!(folder.session().agenda().is_ok());
}

#[test]
fn a_silent_system_is_given_up_on() {
    let folder = due_at_five();
    let (mut running, fake) = service(&folder);
    running.patience = std::time::Duration::from_millis(20);
    fake.0.lock().unwrap().silent = Some(std::time::Duration::from_secs(2));
    at(&mut running, FIVE - 30);
    let said = Status::Failed("le système ne répond pas".into());
    assert_eq!(at(&mut running, FIVE).0, said);
}

#[test]
fn unreadable_data_is_said_and_read_again_without_haste() {
    let folder = due_at_five();
    let (mut running, fake) = service(&folder);
    at(&mut running, FIVE - 30);
    fs::write(folder.0.join(FILE), "pas une base").unwrap();
    assert_eq!(at(&mut running, FIVE), (Status::Unreadable, 60));
    assert_eq!(fake.sent(), [""; 0]);
}

#[test]
fn an_unreadable_journal_sends_nothing_and_does_not_spin() {
    let folder = due_at_five();
    let (mut running, fake) = service(&folder);
    at(&mut running, FIVE - 30);
    // Un dossier à la place du fichier : illisible sur chaque système.
    fs::create_dir(folder.0.join(journal::FILE)).unwrap();
    assert_eq!(at(&mut running, FIVE), (Status::Unreadable, 60));
    assert_eq!(fake.sent(), [""; 0]);
}

#[test]
fn removed_data_empties_the_queue() {
    let folder = due_at_five();
    let (mut running, _) = service(&folder);
    at(&mut running, FIVE - 30);
    fs::remove_file(folder.0.join(FILE)).unwrap();
    assert_eq!(at(&mut running, FIVE), (Status::Off, 60));
}

#[test]
fn a_damaged_journal_stops_nothing() {
    let folder = due_at_five();
    fs::write(folder.0.join(journal::FILE), b"\xff\xfe").unwrap();
    let (mut running, fake) = service(&folder);
    at(&mut running, FIVE - 30);
    at(&mut running, FIVE);
    at(&mut running, FIVE + 30);
    assert_eq!(fake.sent(), [DUE]);
}

#[gpui::test]
async fn the_window_sends_on_time_and_shows_where_it_stands(cx: &mut TestAppContext) {
    let folder = ready();
    with_course_in(&folder);
    let fake = Arc::new(Fake::default());
    cx.update(|cx| cx.set_global(Outlet(fake.clone())));
    NOW.set(FIVE - 30);
    let mut window = rappels(&folder, cx).await;
    let w = &mut window;
    sees(w, &["Aucun rappel activé"]);
    choose(w, "Rappel « J à faire » activé");
    w.run_until_parked();
    sees(w, &["Système factice."]);
    assert_eq!(fake.sent(), [""; 0]);
    NOW.set(FIVE);
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(30));
    w.run_until_parked();
    assert_eq!(fake.sent(), [DUE]);
}

fn with_course_in(folder: &Folder) {
    add_course(
        &folder.session(),
        "Maths",
        "Fractions",
        "2026-12-23",
        "Addition",
    );
}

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
async fn reminders_are_off_at_first_and_say_when_they_leave(cx: &mut TestAppContext) {
    let folder = ready();
    let mut window = rappels(&folder, cx).await;
    let w = &mut window;
    sees(
        w,
        &[
            "Les rappels partent quand Memora est ouverte",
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
