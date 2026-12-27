//! J finis, entretien, historique, notes et moyennes. Le jour courant est le mercredi 23
//! décembre 2026.
use super::*;
use memora::{
    domain::{
        archive::{ArchivedCycle, Filter},
        exam::{Outcome as Received, Scale},
        subject::Coefficient,
    },
    usecases::archives,
};

const TODAY: &str = "2026-12-23";

fn day(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

/// Attend le prochain jour prévu, au besoin, puis note et termine la première bulle.
fn pass_due(session: &Session, percent: i64) {
    let agenda = session.agenda().unwrap();
    if agenda.groups.is_empty() {
        pass_days((agenda.upcoming[0].date - agenda.today).num_days());
    }
    pass_bubble(session, percent);
}

/// Valide tous les J à leur date, jusqu'à ce que le dossier les recueille.
fn finish_all(session: &Session) {
    loop {
        let agenda = session.agenda().unwrap();
        if !agenda.groups.is_empty() {
            pass_bubble(session, 100);
        } else if let Some(next) = agenda.upcoming.first() {
            pass_days((next.date - agenda.today).num_days());
        } else {
            return;
        }
    }
}

fn finished(session: &Session) -> Vec<ArchivedCycle> {
    session
        .archive_board(&Filter::default(), false)
        .unwrap()
        .entries
}

fn waiting(session: &Session) -> usize {
    let agenda = session.agenda().unwrap();
    let ahead = agenda.upcoming.iter().map(|d| d.entries.len());
    agenda.groups.iter().map(|g| g.items.len()).sum::<usize>() + ahead.sum::<usize>()
}

fn reactivate(session: &Session) {
    let id = finished(session)[0].cycle.id.clone();
    let request = session.prepare_reactivation(&id).unwrap();
    session.reactivate(&request).unwrap();
}

/// Un profil avec un J fini de Maths, « Fractions ».
pub(super) fn with_archive(folder: &Folder) -> Session {
    with_course(folder, TODAY, "Somme");
    let session = folder.session();
    finish_all(&session);
    session
}

#[gpui::test]
async fn finished_reviews_are_filtered_and_read_without_writing(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, TODAY, "Somme");
    let session = folder.session();
    add_course(&session, "Latin", "Déclinaisons", TODAY, "");
    finish_all(&session);
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "8");
    sees(
        w,
        &["Dossier (2)", "Maths · Fractions · cours du 23/12/2026"],
    );
    choose(w, "Latin");
    sees(w, &["Dossier (1)", "Latin · Déclinaisons"]);
    misses(w, "Ouvrir : Maths");
    choose(w, "Toutes les matières");
    choose(w, "Ouvrir : Maths");
    sees(
        w,
        &[
            "J fini, en lecture",
            "apprentissage",
            "J100 : 100 % pour un seuil de 97 %, réussi",
            "Somme : non cochée",
        ],
    );
    choose(w, "Revenir aux J finis");
    assert_eq!(waiting(&session), 0);
    assert_eq!(finished(&session).len(), 2);
}

#[gpui::test]
async fn a_reactivation_waits_for_an_agreement_and_stays_told_apart(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let session = with_archive(&folder);
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "8");
    choose(w, "Réactiver : Maths");
    sees(w, &["Réactiver ce J ?", "Son J1 est à faire aujourd’hui"]);
    choose(w, "Ne rien changer");
    assert_eq!(waiting(&session), 0);
    choose(w, "Réactiver : Maths");
    choose(w, "Réactiver en entretien");
    sees(w, &["J d’entretien ouvert"]);
    assert_eq!(waiting(&session), 1);
    // Une seconde demande est refusée sans rien écrire.
    choose(w, "Réactiver : Maths");
    misses(w, "Réactiver ce J ?");
    assert_eq!(waiting(&session), 1);
    command(w, "1");
    sees(w, &["J1 d’entretien · Maths · Fractions"]);
    command(w, "2");
    sees(w, &["J1 d’entretien · Maths · Fractions"]);
    command(w, "1");
    choose(w, "Commencer");
    sees(w, &["J1 d’entretien · cours du 23/12/2026"]);
}

#[gpui::test]
async fn old_courses_are_offered_on_light_days_or_holidays(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let session = with_archive(&folder);
    let (state, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "8");
    // Fini cette année : rien à proposer.
    sees(w, &["Aucun ancien cours à proposer aujourd’hui"]);
    pass_days(400);
    w.update(|_, cx| state.update(cx, AppState::refresh));
    misses(w, "Aucun ancien cours à proposer");
    add_course(&session, "Latin", "Un", "2026-12-23", "");
    add_course(&session, "Latin", "Deux", "2026-12-23", "");
    w.update(|_, cx| state.update(cx, AppState::refresh));
    sees(w, &["Aucun ancien cours à proposer aujourd’hui"]);
    choose(w, "Je suis en vacances");
    misses(w, "Aucun ancien cours à proposer");
    // Ignorer la proposition n'écrit rien.
    assert_eq!(waiting(&session), 2);
}

#[gpui::test]
async fn three_failures_offer_to_learn_again_and_refusing_changes_nothing(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let session = with_archive(&folder);
    reactivate(&session);
    for _ in 0..2 {
        pass_bubble(&session, 0);
        pass_days(1);
    }
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    misses(w, "Reprendre en apprentissage");
    choose(w, "Commencer");
    w.simulate_keystrokes("home");
    choose(w, "Confirmer 0 %");
    choose(w, "J terminé");
    sees(
        w,
        &["J1 d’entretien · cours du 23/12/2026 : plusieurs essais sous le seuil"],
    );
    let before = waiting(&session);
    choose(w, "Continuer l’entretien");
    misses(w, "Reprendre en apprentissage");
    assert_eq!(waiting(&session), before);

    pass_days(1);
    choose(w, "Revenir à Aujourd’hui");
    command(w, "1");
    choose(w, "Commencer");
    choose(w, "Reprendre en apprentissage");
    sees(w, &["Reprise en apprentissage : un J0"]);
    sees(w, &["J0 · cours du 23/12/2026"]);
    misses(w, "d’entretien");
}

#[gpui::test]
async fn the_history_shows_a_failed_then_passed_step_by_chapter(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, TODAY, "");
    let session = folder.session();
    for percent in [100, 100, 40, 70] {
        pass_due(&session, percent);
    }
    add_course(&session, "Maths", "Aires", TODAY, "");
    add_course(&session, "Latin", "Déclinaisons", "2026-12-30", "");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "9");
    choose(w, "Historique des J");
    choose(w, "Maths");
    sees(
        w,
        &[
            "J3 : premier essai 0 sur 1 (0 %), tous essais 1 sur 2 (50 %), score moyen 55 %",
            "J3 : 40 % pour un seuil de 60 %, sous le seuil",
            "J3 : 70 % pour un seuil de 60 %, réussi",
        ],
    );
    choose(w, "Aires");
    sees(w, &["Aucune séance terminée pour ce choix."]);
    misses(w, "0 %");
    choose(w, "Fractions");
    sees(w, &["J3 : 40 %"]);
    choose(w, "Latin");
    sees(w, &["Aucune séance terminée pour ce choix."]);
    misses(w, "J3");
}

#[gpui::test]
async fn a_mark_is_entered_and_an_absence_carries_no_number(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, TODAY, "");
    let session = folder.session();
    add_note(&folder, &session, "2026-12-16", None);
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "3");
    choose(w, "Modifier : Contrôle");
    write(w, "Enseignant (facultatif)", "Mme Exemple");
    write(w, "Barème", "10");
    write(w, "Coefficient", "1,5");
    choose(w, "Une note");
    write(w, "Note obtenue", "11");
    choose(w, "Enregistrer le contrôle");
    // Au-dessus du barème : le cœur refuse, la saisie reste.
    sees(w, &["Modifier le contrôle"]);
    reach(w, "Note obtenue");
    command(w, "a");
    w.simulate_input("7,5");
    choose(w, "Enregistrer le contrôle");
    sees(
        w,
        &["Enseignant : Mme Exemple · coefficient 1,5 · note : 7,5 sur 10."],
    );
    choose(w, "Modifier : Contrôle");
    choose(w, "Absence");
    choose(w, "Enregistrer le contrôle");
    sees(
        w,
        &["barème : 10 · coefficient 1,5 · absence : aucune note"],
    );
    misses(w, "note : ");
    command(w, "9");
    sees(w, &["Pas de moyenne sur cette durée"]);
    misses(w, "0 sur 20");
}

/// Contrôle de Maths, « Fractions », avec sa note éventuelle sur un barème, coefficient 1.
pub(super) fn add_note(folder: &Folder, session: &Session, date: &str, mark: Option<(u32, u32)>) {
    let subject = session.subjects().unwrap()[0].id.clone();
    let chapter = session.chapters(&subject).unwrap()[0].id.clone();
    let mut details = ExamDetails::new(subject, vec![chapter], ExamKind::Test, day(date));
    if let Some((points, scale)) = mark {
        details.outcome = Some(Received::Score(points));
        details.scale = Some(Scale::from_hundredths(scale).unwrap());
        details.coefficient = Some(Coefficient::from_hundredths(100).unwrap());
    }
    let store = Store::open(folder.0.join(FILE)).unwrap();
    let owner = &session.current().unwrap().id;
    exams::create(&store, owner, details).unwrap();
}

#[gpui::test]
async fn the_general_average_is_only_in_statistics_and_leaves_gaps(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, TODAY, "");
    let session = folder.session();
    add_note(&folder, &session, "2026-12-01", Some((700, 1000)));
    add_note(&folder, &session, "2026-12-18", Some((1600, 2000)));
    add_note(&folder, &session, "2026-10-15", Some((900, 2000)));
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    misses(w, "Moyenne");
    misses(w, "sur 20");
    command(w, "9");
    sees(
        w,
        &[
            "Moyenne générale : 15 sur 20.",
            "Maths : 15 sur 20.",
            "Mardi 1er décembre 2026 : moyenne générale 14 sur 20. Notes du jour : Maths 14 sur 20.",
            "Courbe de la moyenne générale sur 20, 2 jours notés",
            "Comment c’est calculé",
        ],
    );
    choose(w, "3 mois");
    sees(w, &["Moyenne générale : 13 sur 20.", "3 jours notés"]);
    choose(w, "1 mois");
    choose(w, "Période précédente");
    sees(w, &["Pas de moyenne sur cette durée"]);
    misses(w, "Jours notés");
    choose(w, "Période précédente");
    sees(w, &["Moyenne générale : 9 sur 20."]);
    choose(w, "Jusqu’à aujourd’hui");
    sees(w, &["Moyenne générale : 15 sur 20."]);
    let store = Store::open(folder.0.join(FILE)).unwrap();
    let owner = &session.current().unwrap().id;
    let kept = archives::list(&store, owner, &Filter::default()).unwrap();
    assert!(kept.is_empty());
}

#[gpui::test]
async fn two_reviews_of_a_chapter_have_distinct_move_buttons(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, TODAY, "");
    add_course(&folder.session(), "Maths", "Fractions", "2026-12-22", "");
    let (_, mut window) = launch(&folder, cx).await;
    command(&mut window, "2");
    let shown = shown(&mut window);
    let movers: Vec<_> = shown
        .iter()
        .filter(|name| name.starts_with("Déplacer : "))
        .collect();
    assert_eq!(movers.len(), 2);
    assert_ne!(movers[0], movers[1]);
}

#[gpui::test]
async fn two_alike_exams_have_distinct_buttons(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, TODAY, "");
    let session = folder.session();
    add_note(&folder, &session, "2026-12-30", None);
    add_note(&folder, &session, "2026-12-30", None);
    let (_, mut window) = launch(&folder, cx).await;
    command(&mut window, "3");
    let shown = shown(&mut window);
    let modify: Vec<_> = shown
        .iter()
        .filter(|name| name.starts_with("Modifier : "))
        .collect();
    assert_eq!(modify.len(), 2);
    assert_ne!(modify[0], modify[1]);
}

#[gpui::test]
async fn finished_reviews_are_filtered_by_year_and_chapter(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, TODAY, "");
    let session = folder.session();
    finish_all(&session);
    pass_days(1);
    let today = session.today().unwrap().to_string();
    add_course(&session, "Maths", "Aires", &today, "");
    finish_all(&session);
    let years: Vec<_> = finished(&session)
        .iter()
        .map(|e| chrono::Datelike::year(&e.finished_on.unwrap()).to_string())
        .collect();
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "8");
    sees(w, &["Dossier (2)"]);
    choose(w, &years[0]);
    sees(w, &["Ouvrir : Maths · Aires"]);
    choose(w, "Toutes les années");
    choose(w, "Maths");
    choose(w, "Aires");
    sees(w, &["Dossier (1)", "Ouvrir : Maths · Aires"]);
    misses(w, "Ouvrir : Maths · Fractions");
}

#[gpui::test]
async fn two_offers_in_a_bubble_name_their_review(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, TODAY, "");
    let session = folder.session();
    add_course(&session, "Maths", "Fractions", "2026-12-22", "");
    finish_all(&session);
    for entry in finished(&session) {
        let request = session.prepare_reactivation(&entry.cycle.id).unwrap();
        session.reactivate(&request).unwrap();
    }
    for _ in 0..3 {
        pass_bubble(&session, 0);
        pass_days(1);
    }
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    choose(w, "Commencer");
    let offered: Vec<_> = shown(w)
        .into_iter()
        .filter(|name| name.starts_with("Reprendre en apprentissage : "))
        .collect();
    assert_eq!(offered.len(), 2, "{offered:?}");
    assert_ne!(offered[0], offered[1]);
    // Accepter l'un laisse l'autre proposé.
    choose(w, &offered[1]);
    misses(w, &offered[1]);
    sees(w, &[&offered[0]]);
}

#[gpui::test]
async fn an_offer_taken_elsewhere_leaves_the_result(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let session = with_archive(&folder);
    reactivate(&session);
    for _ in 0..2 {
        pass_bubble(&session, 0);
        pass_days(1);
    }
    let (state, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    choose(w, "Commencer");
    w.simulate_keystrokes("home");
    choose(w, "Confirmer 0 %");
    let cycle = first_bubble(&session).sections[0]
        .session
        .review
        .cycle_id
        .clone();
    choose(w, "J terminé");
    sees(w, &["Reprendre en apprentissage"]);
    let offer = session.relearning(&cycle).unwrap().unwrap();
    session.relearn(&offer).unwrap();
    w.update(|_, cx| state.update(cx, AppState::refresh));
    misses(w, "Reprendre en apprentissage");
}

#[gpui::test]
async fn the_whole_menu_stays_on_screen_in_a_low_window(cx: &mut TestAppContext) {
    let folder = Folder::new();
    folder.session().create(details("Alix")).unwrap();
    let (_, mut window) = launch(&folder, cx).await;
    for height in [580., 500.] {
        window.simulate_resize(size(px(1180.), px(height)));
        window.run_until_parked();
        reach(&mut window, "Réglages");
        window.run_until_parked();
        let focused = window.debug_bounds("focus").expect("dernière entrée");
        assert!(focused.bottom() <= px(height), "{height}: {focused:?}");
    }
}

#[gpui::test]
async fn a_marked_exam_is_not_cancelled_silently(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, TODAY, "");
    let session = folder.session();
    add_note(&folder, &session, "2026-12-16", Some((1200, 2000)));
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "3");
    choose(w, "Annuler ce contrôle : ");
    sees(w, &["note : 12 sur 20"]);
    misses(w, "· annulé");
    let kept = session.exam_board().unwrap().exams;
    assert_eq!(kept[0].0.details.outcome, Some(Received::Score(1200)));
}
