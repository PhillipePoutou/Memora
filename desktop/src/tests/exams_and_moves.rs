//! Contrôles, préparations et déplacement voulu d'un J. Le jour courant est le mercredi
//! 23 décembre 2026.
use super::*;
use memora::{
    domain::{
        exam::{Exam, ExamState},
        preparation::Preparation,
        reschedule::Postponement,
    },
    usecases::{archives, maintenance, reschedule},
};

const WEEK: [Weekday; 7] = [
    Weekday::Mon,
    Weekday::Tue,
    Weekday::Wed,
    Weekday::Thu,
    Weekday::Fri,
    Weekday::Sat,
    Weekday::Sun,
];

fn day(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

fn exams_of(session: &Session) -> Vec<(Exam, Vec<Preparation>)> {
    session.exam_board().unwrap().exams
}

fn prepared(session: &Session) -> Vec<NaiveDate> {
    let exams = exams_of(session);
    let preparations = exams.iter().flat_map(|(_, found)| found);
    preparations.map(|p| p.date).collect()
}

/// Date prévue et dernier déplacement du J du seul cours de ce chapitre.
fn planned(session: &Session, chapter: &str) -> (NaiveDate, Option<Postponement>) {
    let agenda = session.agenda().unwrap();
    let today = agenda.today;
    let due = agenda.groups.iter().flat_map(|group| &group.items);
    let due = due.map(|item| (&item.card, item.due));
    let ahead = agenda.upcoming.iter().flat_map(|d| {
        let entries = d.entries.iter();
        entries.map(move |entry| (&entry.card, d.date))
    });
    let (card, date) = due
        .chain(ahead)
        .find(|(card, _)| card.chapter_title == chapter)
        .unwrap();
    assert!(date >= today || agenda.upcoming.is_empty());
    let moved = session
        .planned_review(&card.cycle_id)
        .unwrap()
        .unwrap()
        .moved;
    (date, moved)
}

/// Contrôle de Maths, « Fractions », saisi ailleurs, sans préparation.
fn add_exam(folder: &Folder, session: &Session, date: &str) {
    let subject = session.subjects().unwrap()[0].id.clone();
    let chapter = session.chapters(&subject).unwrap()[0].id.clone();
    let details = ExamDetails::new(subject, vec![chapter], ExamKind::Test, day(date));
    let store = Store::open(folder.0.join(FILE)).unwrap();
    let owner = &session.current().unwrap().id;
    exams::create(&store, owner, details).unwrap();
}

/// Le champ est vidé puis rempli.
fn replace(cx: &mut VisualTestContext, field: &str, text: &str) {
    reach(cx, field);
    command(cx, "a");
    cx.simulate_input(text);
}

#[gpui::test]
async fn an_exam_is_entered_and_its_preparations_accepted_without_a_mouse(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let session = folder.session();
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "3");
    sees(w, &["Aucun contrôle à venir."]);
    choose(w, "Nouveau contrôle");
    choose(w, "Maths");
    choose(w, "Fractions");
    choose(w, "Oral");
    write(w, "Date du contrôle", "28/12/2026");
    w.simulate_keystrokes("enter");

    // La proposition s'affiche, et rien n'est encore ajouté.
    sees(
        w,
        &[
            "Contrôle enregistré.",
            "Préparations proposées",
            "Pour le contrôle du lundi 28 décembre 2026.",
            "1 préparation voulue.",
            "Préparation le dimanche 27 décembre 2026, nouvelle.",
        ],
    );
    assert_eq!(exams_of(&session)[0].0.details.kind, ExamKind::Oral);
    assert!(prepared(&session).is_empty());
    choose(w, "Accepter cette proposition");
    sees(
        w,
        &[
            "Préparations enregistrées.",
            "Oral · Maths : Fractions",
            "Dans 5 jours, lundi 28 décembre 2026.",
            "Préparation · Fractions : à faire le dimanche 27 décembre 2026.",
        ],
    );
    assert_eq!(prepared(&session), [day("2026-12-27")]);
}

#[gpui::test]
async fn a_refused_proposal_and_an_unusable_exam_write_nothing(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let session = folder.session();
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "3");
    choose(w, "Nouveau contrôle");
    choose(w, "Ajouter ce contrôle");
    sees(w, &["La matière n’est pas choisie."]);
    choose(w, "Maths");
    write(w, "Date du contrôle", "28/12");
    w.simulate_keystrokes("enter");
    sees(w, &["La date du contrôle s’écrit JJ/MM/AAAA"]);
    write(w, "Date du contrôle", "/2026");
    w.simulate_keystrokes("enter");
    sees(w, &["Aucun chapitre n'est choisi."]);
    assert!(exams_of(&session).is_empty());

    choose(w, "Fractions");
    choose(w, "Ajouter ce contrôle");
    choose(w, "Refuser, ne rien changer");
    sees(w, &["Contrôle · Maths : Fractions"]);
    misses(w, "Préparation · ");
    assert!(prepared(&session).is_empty());
    // La même proposition revient à la demande.
    choose(w, "Préparations proposées");
    sees(w, &["Préparation le dimanche 27 décembre 2026, nouvelle."]);
}

#[gpui::test]
async fn an_outdated_preparation_proposal_is_shown_again(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let session = folder.session();
    add_exam(&folder, &session, "2026-12-28");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "3");
    choose(w, "Préparations proposées");
    sees(w, &["Préparation le dimanche 27 décembre 2026"]);
    set_limits(&session, &[(Weekday::Sun, Some(0))]);
    choose(w, "Accepter cette proposition");
    sees(
        w,
        &[
            "Voici la nouvelle proposition.",
            "Préparation le samedi 26 décembre 2026",
        ],
    );
    assert!(prepared(&session).is_empty());
    // Le clavier a quitté le bouton d'accord.
    assert!(!focused(w).unwrap_or_default().starts_with("Accepter"));
    choose(w, "Accepter cette proposition");
    assert_eq!(prepared(&session), [day("2026-12-26")]);
}

#[gpui::test]
async fn a_change_that_removes_preparations_waits_for_an_agreement(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let session = folder.session();
    prepare_exam(&folder, &session, "2026-12-28");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "3");
    choose(w, "Modifier : ");
    replace(w, "Date du contrôle", "15/01/2027");
    w.simulate_keystrokes("enter");
    sees(
        w,
        &[
            "Des préparations seront retirées",
            "1 préparation sera retirée. Aucun cours ni J ne change.",
            "Fractions : à faire le dimanche 27 décembre 2026.",
        ],
    );
    choose(w, "Ne rien changer");
    assert_eq!(exams_of(&session)[0].0.details.date, day("2026-12-28"));
    assert_eq!(prepared(&session), [day("2026-12-27")]);

    choose(w, "Modifier : ");
    replace(w, "Date du contrôle", "15/01/2027");
    w.simulate_keystrokes("enter");
    sees(
        w,
        &["Modification de : Contrôle · Maths : Fractions, lundi 28 décembre 2026."],
    );
    choose(w, "Enregistrer la modification");
    assert_eq!(exams_of(&session)[0].0.details.date, day("2027-01-15"));
    assert!(prepared(&session).is_empty());
    // De nouveaux jours sont proposés, sans rien ajouter.
    sees(w, &["Contrôle modifié.", "Préparations proposées"]);
}

#[gpui::test]
async fn a_cancelled_exam_stays_listed_and_can_be_restored(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let session = folder.session();
    prepare_exam(&folder, &session, "2026-12-28");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "3");
    choose(w, "Annuler ce contrôle");
    sees(
        w,
        &[
            "Annulation de : Contrôle · Maths : Fractions",
            "1 préparation sera retirée.",
        ],
    );
    assert_eq!(exams_of(&session)[0].0.details.state, ExamState::Planned);
    choose(w, "Annuler le contrôle");
    sees(
        w,
        &["Contrôle annulé.", "Contrôle · Maths : Fractions · annulé"],
    );
    assert!(prepared(&session).is_empty());
    choose(w, "Rétablir");
    sees(w, &["Contrôle rétabli."]);
    assert_eq!(exams_of(&session)[0].0.details.state, ExamState::Planned);
}

#[gpui::test]
async fn todays_preparation_is_shown_and_marked_done(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let session = folder.session();
    // Contrôle le lendemain : la préparation rejoint le J d'aujourd'hui.
    prepare_exam(&folder, &session, "2026-12-24");
    pass_bubble(&session, 100);
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    sees(
        w,
        &[
            "Tous les J du jour sont terminés. 1 préparation reste à faire.",
            "Préparations du jour",
            "Préparation · Maths · Fractions · contrôle du 24/12/2026.",
        ],
    );
    misses(w, "Rien à faire");
    // Le J terminé n'est plus dit à faire.
    misses(w, "reste à faire : lui seul");
    choose(w, "Marquer faite : Maths, Fractions");
    sees(
        w,
        &[
            "Préparation faite.",
            "Faite : préparation · Maths · Fractions",
        ],
    );
    misses(w, "reste à faire");
    misses(w, "Marquer faite");
    assert!(exams_of(&session)[0].1[0].done.is_some());
    command(w, "2");
    sees(w, &["Faite : préparation · Maths · Fractions"]);
}

#[gpui::test]
async fn a_day_left_with_a_preparation_is_not_announced_empty(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2027-01-12", "");
    let session = folder.session();
    prepare_exam(&folder, &session, "2026-12-24");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    sees(w, &["Aucun J aujourd’hui. 1 préparation reste à faire."]);
    misses(w, "Rien à faire");
    command(w, "2");
    sees(
        w,
        &[
            "1 préparation à faire, sans limite.",
            "Préparation · Maths · Fractions · contrôle du 24/12/2026.",
        ],
    );
    command(w, "3");
    choose(w, "Marquer faite : Fractions");
    command(w, "1");
    sees(w, &["Les préparations du jour sont faites."]);
}

#[gpui::test]
async fn a_day_overloaded_by_preparations_alone_lists_no_review(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2027-01-12", "");
    let session = folder.session();
    prepare_exam(&folder, &session, "2026-12-24");
    set_limits(&session, &WEEK.map(|d| (d, Some(0))));
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "2");
    choose(w, "Voir ce qui est à trancher");
    sees(
        w,
        &[
            "aucun J n’y est à déplacer",
            "Aucun J à déplacer ce jour : des préparations le remplissent.",
        ],
    );
    misses(w, "ci-dessous");
}

#[gpui::test]
async fn a_review_is_moved_and_the_move_undone_without_a_mouse(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let session = folder.session();
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "2");
    choose(w, "Déplacer : Maths, Fractions");
    sees(w, &["Déplacer un J", "Prévu le mercredi 23 décembre 2026."]);
    misses(w, "Annuler le déplacement");
    write(w, "Nouvelle date", "26/12/2026");
    w.simulate_keystrokes("enter");
    sees(
        w,
        &["Du mercredi 23 décembre 2026 au samedi 26 décembre 2026"],
    );
    assert_eq!(planned(&session, "Fractions").0, day("2026-12-23"));
    choose(w, "Déplacer au samedi 26 décembre 2026");
    sees(w, &["J déplacé au samedi 26 décembre 2026."]);
    assert_eq!(planned(&session, "Fractions").0, day("2026-12-26"));

    choose(w, "Déplacer : Maths, Fractions");
    sees(
        w,
        &[
            "Date que tu as choisie : samedi 26 décembre 2026. Memora avait prévu le mercredi 23 décembre 2026.",
        ],
    );
    choose(w, "Annuler le déplacement : revenir au mercredi 23");
    sees(w, &["Déplacement annulé"]);
    assert_eq!(planned(&session, "Fractions"), (day("2026-12-23"), None));
}

/// Revenu à la date de Memora, le J n'est pas dit reporté d'un jour au même.
#[gpui::test]
async fn a_review_back_on_its_date_is_not_said_postponed(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let session = folder.session();
    for date in ["2026-12-26", "2026-12-23"] {
        let cycle = session.agenda().unwrap();
        let card = cycle.upcoming.first().map_or_else(
            || cycle.groups[0].items[0].card.clone(),
            |d| d.entries[0].card.clone(),
        );
        let preview = session.preview_move(&card.cycle_id, day(date)).unwrap();
        let moved = session.confirm_move(&preview, false).unwrap();
        assert_eq!(moved, reschedule::Outcome::Moved);
    }
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "2");
    choose(w, "Déplacer : Maths, Fractions");
    sees(
        w,
        &["mercredi 23 décembre 2026, celle que Memora avait prévue."],
    );
    misses(w, "Memora avait prévu le");
}

#[gpui::test]
async fn conflicts_are_shown_and_overruled_only_on_purpose(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let session = folder.session();
    set_limits(&session, &[(Weekday::Sat, Some(0))]);
    add_exam(&folder, &session, "2026-12-30");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "2");
    choose(w, "Déplacer : Maths, Fractions");
    write(w, "Nouvelle date", "26/12/2026");
    w.simulate_keystrokes("enter");
    sees(
        w,
        &[
            "Ce jour est indisponible.",
            "Voir plutôt le dimanche 27 décembre 2026",
            "Déplacer quand même au samedi 26",
        ],
    );
    // Une autre date saisie retire l'aperçu, et son accord avec.
    replace(w, "Nouvelle date", "31/12/2026");
    misses(w, "Déplacer quand même");
    w.simulate_keystrokes("enter");
    sees(w, &["avant le contrôle du mercredi 30 décembre 2026."]);

    replace(w, "Nouvelle date", "26/12/2026");
    w.simulate_keystrokes("enter");
    // Le premier jour libre n'est qu'une proposition.
    choose(w, "Voir plutôt le dimanche 27");
    sees(
        w,
        &["Du mercredi 23 décembre 2026 au dimanche 27 décembre 2026"],
    );
    assert_eq!(planned(&session, "Fractions").0, day("2026-12-23"));
    replace(w, "Nouvelle date", "26/12/2026");
    w.simulate_keystrokes("enter");
    choose(w, "Déplacer quand même");
    assert_eq!(planned(&session, "Fractions").0, day("2026-12-26"));
}

#[gpui::test]
async fn an_outdated_move_writes_nothing_and_shows_the_new_preview(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let session = folder.session();
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "2");
    choose(w, "Déplacer : Maths, Fractions");
    write(w, "Nouvelle date", "26/12/2026");
    w.simulate_keystrokes("enter");
    set_limits(&session, &[(Weekday::Sat, Some(0))]);
    choose(w, "Déplacer au samedi 26");
    sees(
        w,
        &[
            "Voici le nouvel aperçu.",
            "Ce jour est indisponible.",
            "Déplacer quand même au samedi 26",
        ],
    );
    assert!(!focused(w).unwrap_or_default().starts_with("Déplacer quand"));
    assert_eq!(planned(&session, "Fractions"), (day("2026-12-23"), None));
}

/// Un J que la répartition ne sait pas placer se déplace depuis sa ligne.
#[gpui::test]
async fn a_review_without_room_can_be_moved_from_the_proposal(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let session = with_busy_day(&folder);
    set_limits(&session, &WEEK.map(|d| (d, Some(0))));
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "2");
    choose(w, "Voir ce qui est à trancher");
    choose(w, "Déplacer : ");
    sees(w, &["Déplacer un J", "Nouvelle date"]);
    choose(w, "Revenir au planning");
    sees(w, &["Semaine en cours"]);
}

/// Une année mal saisie se corrige encore.
#[gpui::test]
async fn a_past_exam_stays_within_reach(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let session = folder.session();
    add_exam(&folder, &session, "2026-01-05");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "3");
    sees(w, &["Aucun contrôle à venir.", "Contrôles passés"]);
    misses(w, "Préparations proposées");
    choose(w, "Modifier : ");
    replace(w, "Date du contrôle", "05/01/2027");
    w.simulate_keystrokes("enter");
    assert_eq!(exams_of(&session)[0].0.details.date, day("2027-01-05"));
}

/// Des plafonds pleins : le manque de place se dit dès l'enregistrement.
#[gpui::test]
async fn an_exam_without_room_for_its_preparations_says_so(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2027-01-12", "");
    let session = folder.session();
    set_limits(&session, &WEEK.map(|d| (d, Some(0))));
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "3");
    choose(w, "Nouveau contrôle");
    choose(w, "Maths");
    choose(w, "Fractions");
    write(w, "Date du contrôle", "28/12/2026");
    w.simulate_keystrokes("enter");
    sees(w, &["Sans place avant le contrôle : 1."]);
    misses(w, "Accepter");
}

#[gpui::test]
async fn preparations_changed_elsewhere_are_listed_again_before_writing(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let session = folder.session();
    prepare_exam(&folder, &session, "2026-12-28");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "3");
    choose(w, "Annuler ce contrôle");
    let id = exams_of(&session)[0].1[0].id.clone();
    session.complete_preparation(&id).unwrap();
    choose(w, "Annuler le contrôle");
    sees(
        w,
        &[
            "Voici la liste à jour.",
            "Fractions : faite le mercredi 23 décembre 2026.",
        ],
    );
    assert_eq!(exams_of(&session)[0].0.details.state, ExamState::Planned);
}

#[gpui::test]
async fn a_move_preview_follows_what_changed_elsewhere(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let session = folder.session();
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "2");
    choose(w, "Déplacer : Maths, Fractions");
    write(w, "Nouvelle date", "26/12/2026");
    w.simulate_keystrokes("enter");
    set_limits(&session, &[(Weekday::Sat, Some(0))]);
    come_back(w, 0);
    sees(w, &["Voici le nouvel aperçu.", "Ce jour est indisponible."]);
}

/// Le J part, mais les deux préparations dépassent encore le plafond.
#[gpui::test]
async fn a_day_whose_reviews_leave_is_not_said_without_any(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2027-01-12", "");
    let session = folder.session();
    add_course(&session, "Maths", "Aires", "2027-01-12", "");
    add_course(&session, "Latin", "Verbes", "2026-12-23", "");
    let subjects = session.subjects().unwrap();
    let subject = subjects.iter().find(|s| s.details.name == "Maths").unwrap();
    let chapters = session.chapters(&subject.id).unwrap();
    let chapters = chapters.into_iter().map(|c| c.id).collect();
    let tomorrow = day("2026-12-24");
    let details = ExamDetails::new(subject.id.clone(), chapters, ExamKind::Test, tomorrow);
    let exam = session.create_exam(details).unwrap();
    let proposal = session.propose_preparations(&exam.id).unwrap();
    session.accept_preparations(&proposal).unwrap();
    assert_eq!(prepared(&session).len(), 2);
    set_limits(&session, &[(Weekday::Wed, Some(1))]);
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "2");
    choose(w, "Voir la répartition proposée");
    sees(
        w,
        &[
            "Déplacements proposés (1)",
            "Même avec les déplacements proposés",
            "Une fois ses J déplacés, des préparations remplissent encore ce jour.",
        ],
    );
    misses(w, "aucun J n’y est à déplacer");
    misses(w, "Aucun J à déplacer");
}

#[gpui::test]
async fn exams_and_moves_stay_visible_when_zoomed_in_a_small_window(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let session = folder.session();
    prepare_exam(&folder, &session, "2026-12-28");
    set_limits(&session, &[(Weekday::Sat, Some(0))]);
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
    command(w, "3");
    tour(w, 16);
    choose(w, "Nouveau contrôle");
    choose(w, "Maths");
    tour(w, 16);
    command(w, "2");
    choose(w, "Déplacer : ");
    write(w, "Nouvelle date", "26/12/2026");
    w.simulate_keystrokes("enter");
    tour(w, 16);
}

/// Un J réactivé après son dernier palier (#45) suit les mêmes écrans que les autres.
#[gpui::test]
async fn a_maintenance_review_is_prepared_moved_and_scored(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let session = folder.session();
    let cycle = first_bubble(&session).sections[0]
        .session
        .review
        .cycle_id
        .clone();
    // Tous les paliers, jusqu'au J fini.
    loop {
        let agenda = session.agenda().unwrap();
        if !agenda.groups.is_empty() {
            pass_bubble(&session, 100);
        } else if let Some(next) = agenda.upcoming.first() {
            pass_days((next.date - agenda.today).num_days());
        } else {
            break;
        }
    }
    pass_days(1);
    let store = Store::open(folder.0.join(FILE)).unwrap();
    let owner = &session.current().unwrap().id;
    let request = archives::prepare_reactivation(&store, owner, &cycle).unwrap();
    maintenance::reactivate(&store, owner, &request, clock()).unwrap();
    let today = session.today().unwrap();
    let later = |days| today + chrono::Days::new(days);
    // Contrôle le lendemain : la préparation rejoint le J1 d'entretien.
    prepare_exam(&folder, &session, &later(1).to_string());

    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    sees(
        w,
        &[
            "Le J1 d’entretien prévu ce jour reste à faire",
            "0 J terminé sur 1",
        ],
    );
    command(w, "2");
    choose(w, "Déplacer : Maths, Fractions");
    write(w, "Nouvelle date", &crate::labels::short_date(later(3)));
    w.simulate_keystrokes("enter");
    choose(w, "Déplacer quand même");
    assert_eq!(planned(&session, "Fractions").0, later(3));
    choose(w, "Déplacer : Maths, Fractions");
    choose(w, "Annuler le déplacement");
    assert_eq!(planned(&session, "Fractions"), (today, None));

    command(w, "1");
    choose(w, "J1 d’entretien · Maths · Fractions");
    w.simulate_keystrokes("end");
    choose(w, "Confirmer 100 %");
    choose(w, "J terminé");
    sees(
        w,
        &[
            "J1 d’entretien terminé",
            "Score : 100 %.",
            "J3 d’entretien, ",
        ],
    );
}
