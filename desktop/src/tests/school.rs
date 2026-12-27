//! Emploi du temps, suggestions du jour et saisie groupée. Le jour courant est le mercredi
//! 23 décembre 2026.
use super::*;
use memora::domain::{
    capacity::Weekday as Day,
    exam::{Exam, ExamState},
    timetable::{Change, Hours, Rhythm, Slot, SlotDetails, Status, WeekLetter},
};

fn day(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

/// Deux matières avec chacune un cours du jour, donc un J0 saisi à la main.
fn with_subjects(folder: &Folder) -> Session {
    with_course(folder, "2026-12-23", "");
    let session = folder.session();
    add_course(&session, "Français", "Poésie", "2026-12-23", "");
    session
}

fn add_slot(session: &Session, subject: &str, rhythm: Rhythm, start: &str, end: &str) -> Slot {
    let subjects = session.subjects().unwrap();
    let subject = subjects.iter().find(|s| s.details.name == subject).unwrap();
    let hours = Hours::new(start.parse().unwrap(), end.parse().unwrap()).unwrap();
    let mut details = SlotDetails::new(subject.id.clone(), Day::Wed, hours, day("2026-12-01"));
    details.rhythm = rhythm;
    session.save_slot(None, details).unwrap()
}

fn slots(session: &Session) -> Vec<Slot> {
    session.timetable(true, None).unwrap().slots
}

#[gpui::test]
async fn home_and_agenda_keep_each_lesson_without_adding_reviews(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let mut session = folder.session();
    session.create(details("Alix")).unwrap();
    session
        .add_subject(SubjectDetails::new("Maths", PALETTE[0]))
        .unwrap();
    add_slot(&session, "Maths", Rhythm::Weekly, "14:00", "15:00");
    add_slot(&session, "Maths", Rhythm::Weekly, "08:00", "09:00");
    let before = reviews(&session);
    let (_, mut window) = launch(&folder, cx).await;
    let expected = ["08:00 – 09:00 · Maths", "14:00 – 15:00 · Maths"];
    sees(&mut window, &expected);
    sees(&mut window, &["Nouveau J", "Qu’a précisé ton professeur ?"]);
    misses(&mut window, "Commencer");
    choose(&mut window, "Écho");
    sees(&mut window, &["Maj + Tab"]);
    choose(&mut window, "Agenda");
    sees(&mut window, &expected);
    misses(&mut window, "Maj + Tab");
    assert_eq!(before, reviews(&session));
}

fn statuses(session: &Session, date: &str) -> Vec<Status> {
    let board = session.timetable(false, Some(day(date))).unwrap();
    board.days[0].entries.iter().map(|e| e.status).collect()
}

fn courses(session: &Session, chapter: &str) -> usize {
    let catalog = session
        .archive_board(&Default::default(), false)
        .unwrap()
        .catalog;
    let chapters = catalog.iter().flat_map(|(_, chapters)| chapters);
    chapters
        .filter(|(found, _)| found.details.title == chapter)
        .map(|(_, courses)| courses.len())
        .sum()
}

/// Les J à faire aujourd'hui et ensuite, tels quels.
fn reviews(session: &Session) -> String {
    let agenda = session.agenda().unwrap();
    format!("{:?}{:?}", agenda.groups, agenda.upcoming)
}

fn replace(cx: &mut VisualTestContext, field: &str, text: &str) {
    reach(cx, field);
    command(cx, "a");
    cx.simulate_input(text);
}

#[gpui::test]
async fn a_lesson_is_entered_and_read_by_day_and_by_week_without_a_mouse(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let session = with_subjects(&folder);
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "4");
    sees(w, &["Emploi du temps", "Aucun cours."]);
    choose(w, "Ajouter un cours");
    choose(w, "Maths");
    write(w, "Début", "8h");
    write(w, "Fin", "09:00");
    write(w, "Lieu", "salle 12");
    w.simulate_keystrokes("enter");

    let line = "08:00–09:00 · Maths · salle 12";
    sees(
        w,
        &[
            "Créneau ajouté.",
            "Mercredi 23 décembre 2026 · aujourd’hui",
            line,
        ],
    );
    assert_eq!(slots(&session).len(), 1);
    choose(w, "Jour =");
    sees(w, &["Mercredi 23 décembre 2026 · aujourd’hui", line]);
    choose(w, "Jour suivant");
    sees(w, &["Aucun cours."]);
    misses(w, line);
    choose(w, "Semaine =");
    sees(w, &[line]);
}

#[gpui::test]
async fn weeks_a_and_b_are_declared_and_alternate_without_a_mouse(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let session = with_subjects(&folder);
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "4");
    sees(
        w,
        &["Aucune lettre : les cours d’une semaine sur deux n’apparaissent pas."],
    );
    // Sans repère, le cœur refuse un cours A ou B, et la saisie reste.
    choose(w, "Ajouter un cours");
    choose(w, "Maths");
    write(w, "Début", "8:00");
    write(w, "Fin", "9:00");
    choose(w, "Semaines B");
    choose(w, "Ajouter ce créneau");
    sees_exactly(w, "Début (HH:MM) = 8:00");
    assert!(slots(&session).is_empty());
    choose(w, "Revenir sans enregistrer");

    choose(w, "Semaine B");
    sees(w, &["Lettre de la semaine enregistrée.", "· Semaine B"]);
    choose(w, "Ajouter un cours");
    choose(w, "Maths");
    write(w, "Début", "8:00");
    write(w, "Fin", "9:00");
    choose(w, "Semaines B");
    choose(w, "Ajouter ce créneau");
    sees(w, &["Créneau ajouté.", "08:00–09:00 · Maths"]);
    choose(w, "Semaine suivante");
    sees(w, &["· Semaine A"]);
    misses(w, "08:00–09:00 · Maths");
    choose(w, "Semaine suivante");
    sees(w, &["· Semaine B", "08:00–09:00 · Maths"]);
}

#[gpui::test]
async fn cancelling_a_week_b_lesson_leaves_the_next_one_and_the_reviews(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let session = with_subjects(&folder);
    session
        .set_week(day("2026-12-23"), Some(WeekLetter::B))
        .unwrap();
    add_slot(
        &session,
        "Maths",
        Rhythm::Alternate(WeekLetter::B),
        "08:00",
        "09:00",
    );
    let before = reviews(&session);
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "4");
    sees(w, &["· Semaine B", "08:00–09:00 · Maths"]);
    choose(w, "Annuler ce cours : Maths");
    // Dit en toutes lettres, pas seulement par la couleur.
    sees(w, &["Cours annulé.", "Annulé · 08:00–09:00 · Maths"]);
    assert_eq!(statuses(&session, "2026-12-23"), [Status::Cancelled]);
    assert_eq!(statuses(&session, "2027-01-06"), [Status::Planned]);
    assert_eq!(reviews(&session), before);
    choose(w, "Semaine suivante");
    misses(w, "08:00–09:00 · Maths");
    choose(w, "Semaine suivante");
    sees(w, &["08:00–09:00 · Maths"]);
    misses(w, "Annulé ·");
    choose(w, "Semaine en cours");
    choose(w, "Rétablir : Maths");
    sees(w, &["Cours rétabli."]);
    assert_eq!(statuses(&session, "2026-12-23"), [Status::Planned]);
}

#[gpui::test]
async fn a_lesson_is_moved_and_a_slot_corrected_then_removed_on_agreement(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let session = with_subjects(&folder);
    add_slot(&session, "Maths", Rhythm::Weekly, "08:00", "09:00");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "4");
    choose(w, "Déplacer ce cours : Maths");
    replace(w, "Nouveau jour", "24/12/2026");
    replace(w, "Début", "10:00");
    replace(w, "Fin", "11:00");
    w.simulate_keystrokes("enter");
    sees(
        w,
        &[
            "Cours déplacé.",
            "Reporté · 08:00–09:00 · Maths : a lieu le jeudi 24 décembre 2026 à 10:00–11:00",
            "Déplacé · 10:00–11:00 · Maths : prévu le mercredi 23 décembre 2026 à 08:00–09:00",
        ],
    );
    // Une modification que l'exception ne supporte pas est refusée, la saisie gardée.
    choose(w, "Modifier le créneau : Maths");
    choose(w, "Jeudi");
    choose(w, "Enregistrer le créneau");
    sees_exactly(w, "Début (HH:MM) = 08:00");
    assert_eq!(slots(&session)[0].details.weekday, Day::Wed);
    choose(w, "Mercredi");
    replace(w, "Lieu", "salle 3");
    w.simulate_keystrokes("enter");
    sees(w, &["Créneau modifié.", "Maths · salle 3"]);

    choose(w, "Modifier le créneau : Maths");
    replace(w, "Lieu", "salle 9");
    choose(w, "Retirer ce créneau…");
    sees(w, &["Aucun cours à réviser, J ni contrôle ne change."]);
    choose(w, "Ne rien changer");
    assert_eq!(slots(&session).len(), 1);
    sees_exactly(w, "Lieu (facultatif) = salle 9");
    choose(w, "Retirer ce créneau…");
    let before = reviews(&session);
    choose(w, "Retirer le créneau");
    sees(w, &["Créneau retiré.", "Aucun cours."]);
    assert!(slots(&session).is_empty());
    assert_eq!(reviews(&session), before);
}

#[gpui::test]
async fn a_moved_exam_leaves_no_old_pictogram(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let session = with_subjects(&folder);
    let subject = session.subjects().unwrap()[0].id.clone();
    let chapter = session.chapters(&subject).unwrap()[0].id.clone();
    let mut details = ExamDetails::new(subject, vec![chapter], ExamKind::Test, day("2026-12-23"));
    details.teacher = Some("Mme Test".into());
    let exam: Exam = session.create_exam(details.clone()).unwrap();
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "4");
    choose(w, "Jour =");
    sees(w, &["Détail : Contrôle, Maths, mercredi 23 décembre 2026"]);
    misses(w, "Mme Test");
    choose(w, "Détail : Contrôle, Maths");
    sees(
        w,
        &["Contrôle · Maths : Fractions", "Enseignant : Mme Test"],
    );

    details.date = day("2026-12-24");
    session
        .update_exam(&exam.id, exam.version, details.clone(), &[])
        .unwrap();
    come_back(w, 0);
    misses(w, "Détail : Contrôle");
    choose(w, "Jour suivant");
    sees(w, &["Détail : Contrôle, Maths, jeudi 24 décembre 2026"]);
    choose(w, "Semaine =");
    sees(w, &["Détail : Contrôle, Maths, jeudi 24 décembre 2026"]);
    misses(w, "Contrôle, Maths, mercredi 23");
    choose(w, "Jour =");
    // Annulé, il n'a plus de pictogramme nulle part.
    let exam = session.exam_board().unwrap().exams.remove(0).0;
    details.state = ExamState::Cancelled;
    session
        .update_exam(&exam.id, exam.version, details, &[])
        .unwrap();
    come_back(w, 0);
    choose(w, "Semaine =");
    misses(w, "Détail : Contrôle");
}

#[gpui::test]
async fn suggestions_skip_cancelled_lessons_and_write_nothing_alone(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let session = with_subjects(&folder);
    add_slot(&session, "Maths", Rhythm::Weekly, "08:00", "09:00");
    let french = add_slot(&session, "Français", Rhythm::Weekly, "10:00", "11:00");
    session
        .change_lesson(
            &french.id,
            french.version,
            day("2026-12-23"),
            Change::Cancelled,
        )
        .unwrap();
    let before = reviews(&session);
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "4");
    choose(w, "Saisir les cours d’aujourd’hui");
    sees(w, &["Cours d’aujourd’hui", "Maths · 08:00–09:00"]);
    misses(w, "Français · 10:00–11:00");
    choose(w, "Fermer les suggestions");
    misses(w, "Maths · 08:00–09:00");
    assert_eq!(reviews(&session), before);
    choose(w, "Revoir les suggestions");
    choose(w, "Préparer ces cours");
    sees(
        w,
        &[
            "Ligne 1",
            "Date du cours, ligne 1 (JJ/MM/AAAA) = 23/12/2026",
            "Maths, ligne 1 = True",
            "Créer les J confirmés (0)",
        ],
    );
    // Un second appui ne double pas la ligne.
    choose(w, "Préparer ces cours");
    misses(w, "Ligne 2");
    choose(w, "Créer les J confirmés");
    sees(w, &["Aucune ligne n’est confirmée"]);
    assert_eq!(reviews(&session), before);
}

#[gpui::test]
async fn without_a_timetable_the_free_entry_stays(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_subjects(&folder);
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "5");
    sees(w, &["Un cours", "Plusieurs cours", "Créer le J0"]);
    misses(w, "Cours d’aujourd’hui");
}

#[gpui::test]
async fn a_failed_line_keeps_the_others_and_only_it_is_sent_again(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let session = with_subjects(&folder);
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "5");
    choose(w, "Plusieurs cours");
    choose(w, "Maths, ligne 1");
    write(w, "Chapitre, ligne 1", "Aires");
    choose(w, "Ajouter une ligne");
    choose(w, "Français, ligne 2");
    write(w, "Chapitre, ligne 2", "Roman");
    replace(w, "Date du cours, ligne 2", "demain");
    choose(w, "Ajouter une ligne");
    choose(w, "Maths, ligne 3");
    write(w, "Chapitre, ligne 3", "Volumes");

    // Vérifiées avant l'envoi, sans rien écrire.
    choose(w, "Vérifier les lignes");
    sees(w, &["Ligne 2 : La date du cours s’écrit JJ/MM/AAAA"]);
    assert_eq!(courses(&session, "Aires"), 0);
    choose(w, "Confirmer la ligne 1");
    choose(w, "Confirmer la ligne 2");
    choose(w, "Créer les J confirmés (2)");
    sees(
        w,
        &[
            "1 J créé. 1 ligne est à corriger",
            "Ligne 1 · créée : Maths · Aires",
            "Ligne 2 : La date du cours",
            "Chapitre, ligne 2 = Roman",
            "Chapitre, ligne 3 = Volumes",
        ],
    );
    // Créée : verrouillée. Non confirmée : intacte et pas créée.
    misses(w, "Chapitre, ligne 1");
    misses(w, "Confirmer la ligne 1");
    assert_eq!(courses(&session, "Aires"), 1);
    assert_eq!(courses(&session, "Roman") + courses(&session, "Volumes"), 0);

    replace(w, "Date du cours, ligne 2", "22/12/2026");
    misses(w, "Ligne 2 : La date");
    choose(w, "Créer les J confirmés (1)");
    sees(w, &["1 J créé.", "Ligne 2 · créée : Français · Roman"]);
    assert_eq!(courses(&session, "Aires"), 1);
    assert_eq!(courses(&session, "Roman"), 1);
    assert_eq!(courses(&session, "Volumes"), 0);
}

#[gpui::test]
async fn the_same_course_twice_is_told_and_created_once(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let session = with_subjects(&folder);
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "5");
    choose(w, "Plusieurs cours");
    choose(w, "Maths, ligne 1");
    write(w, "Chapitre, ligne 1", "Aires");
    choose(w, "Ajouter une ligne");
    choose(w, "Maths, ligne 2");
    write(w, "Chapitre, ligne 2", "aires");
    w.simulate_keystrokes("enter");
    sees(w, &["Ligne 2 : Même cours que la ligne 1."]);
    assert_eq!(courses(&session, "Aires"), 0);
    choose(w, "Confirmer la ligne 1");
    choose(w, "Confirmer la ligne 2");
    choose(w, "Créer les J confirmés (2)");
    sees(
        w,
        &[
            "1 J créé. 1 ligne est à corriger",
            "Chapitre, ligne 2 = aires",
        ],
    );
    assert_eq!(courses(&session, "Aires"), 1);
}

#[gpui::test]
async fn blank_lines_follow_the_day_and_stale_warnings_leave(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let session = with_subjects(&folder);
    add_slot(&session, "Français", Rhythm::Weekly, "10:00", "11:00");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "5");
    choose(w, "Plusieurs cours");
    // Une ligne dont seule la date a été corrigée n'est pas jetée.
    replace(w, "Date du cours, ligne 1", "21/12/2026");
    choose(w, "Préparer ces cours");
    sees(
        w,
        &[
            "Date du cours, ligne 1 (JJ/MM/AAAA) = 21/12/2026",
            "Ligne 2",
        ],
    );
    choose(w, "Ajouter une ligne");
    come_back(w, 1);
    sees(
        w,
        &[
            "Date du cours, ligne 1 (JJ/MM/AAAA) = 21/12/2026",
            "Date du cours, ligne 2 (JJ/MM/AAAA) = 23/12/2026",
            "Date du cours, ligne 3 (JJ/MM/AAAA) = 24/12/2026",
        ],
    );
    choose(w, "Maths, ligne 1");
    write(w, "Chapitre, ligne 1", "Aires");
    choose(w, "Maths, ligne 3");
    write(w, "Chapitre, ligne 3", "Aires");
    replace(w, "Date du cours, ligne 3", "21/12/2026");
    choose(w, "Vérifier les lignes");
    sees(w, &["Ligne 3 : Même cours que la ligne 1."]);
    // Créer une autre ligne n'efface pas l'avertissement d'une ligne non confirmée.
    choose(w, "Français, ligne 2");
    write(w, "Chapitre, ligne 2", "Roman");
    choose(w, "Confirmer la ligne 2");
    choose(w, "Créer les J confirmés (1)");
    sees(w, &["1 J créé.", "Ligne 3 : Même cours que la ligne 1."]);
    choose(w, "Retirer la ligne 1");
    misses(w, "Même cours");
    assert_eq!(courses(&session, "Aires"), 0);
}

#[gpui::test]
async fn an_unfinished_input_survives_a_change_of_screen(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let session = with_subjects(&folder);
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "3");
    choose(w, "Nouveau contrôle");
    write(w, "Date du contrôle", "28/12/2026");
    command(w, "4");
    choose(w, "Ajouter un cours");
    write(w, "Lieu", "salle 7");
    command(w, "5");
    write(w, "Chapitre", "Angles");
    choose(w, "Plusieurs cours");
    write(w, "Chapitre, ligne 1", "Cercles");
    command(w, "1");
    command(w, "3");
    sees_exactly(w, "Date du contrôle (JJ/MM/AAAA) = 28/12/2026");
    command(w, "4");
    sees_exactly(w, "Lieu (facultatif) = salle 7");
    command(w, "5");
    sees_exactly(w, "Chapitre, ligne 1 = Cercles");
    choose(w, "Un cours");
    sees_exactly(w, "Chapitre = Angles");
    assert!(session.exam_board().unwrap().exams.is_empty());
    assert!(slots(&session).is_empty());
    assert_eq!(
        courses(&session, "Angles") + courses(&session, "Cercles"),
        0
    );

    // Une saisie quittée volontairement ne revient pas.
    command(w, "3");
    choose(w, "Revenir à la liste");
    command(w, "1");
    command(w, "3");
    sees(w, &["Aucun contrôle à venir."]);
    command(w, "4");
    choose(w, "Revenir sans enregistrer");
    command(w, "1");
    command(w, "4");
    sees(w, &["Ajouter un cours"]);
}

#[gpui::test]
async fn a_move_is_kept_but_a_pending_agreement_is_dropped(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let session = with_subjects(&folder);
    add_slot(&session, "Maths", Rhythm::Weekly, "08:00", "09:00");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "4");
    choose(w, "Déplacer ce cours : Maths");
    replace(w, "Nouveau jour", "24/12/2026");
    command(w, "1");
    command(w, "4");
    sees_exactly(w, "Nouveau jour (JJ/MM/AAAA) = 24/12/2026");
    choose(w, "Revenir sans enregistrer");
    choose(w, "Modifier le créneau : Maths");
    choose(w, "Retirer ce créneau…");
    command(w, "1");
    command(w, "4");
    misses(w, "Retirer ce créneau");
    sees(w, &["Ajouter un cours"]);
    assert_eq!(slots(&session).len(), 1);
}

#[gpui::test]
async fn another_profile_never_receives_an_unfinished_input(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let mut session = with_subjects(&folder);
    let first = session.current().unwrap().id.clone();
    session.create(details("Noé")).unwrap();
    let second = session.current().unwrap().id.clone();
    session.switch(&first).unwrap();
    let (state, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "3");
    choose(w, "Nouveau contrôle");
    write(w, "Date du contrôle", "28/12/2026");
    state.update(w, |state, cx| state.switch(&second, cx));
    w.run_until_parked();
    state.update(w, |state, cx| state.switch(&first, cx));
    command(w, "3");
    sees(w, &["Aucun contrôle à venir."]);
}

#[gpui::test]
async fn an_inherited_letter_can_be_marked_and_a_moved_lesson_cancelled(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let session = with_subjects(&folder);
    session
        .set_week(day("2026-12-16"), Some(WeekLetter::A))
        .unwrap();
    let slot = add_slot(&session, "Maths", Rhythm::Weekly, "08:00", "09:00");
    let hours = Hours::new("10:00".parse().unwrap(), "11:00".parse().unwrap()).unwrap();
    let change = Change::Moved {
        date: day("2026-12-24"),
        hours,
        place: None,
    };
    session
        .change_lesson(&slot.id, slot.version, day("2026-12-23"), change)
        .unwrap();
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    command(w, "4");
    misses(w, "Retirer ce repère");
    choose(w, "Semaine B");
    sees(w, &["Retirer ce repère"]);
    choose(w, "Annuler ce cours : Maths, jeudi 24");
    sees(
        w,
        &["Cours annulé. Il est noté à sa date prévue, mercredi 23 décembre 2026."],
    );
    assert_eq!(statuses(&session, "2026-12-23"), [Status::Cancelled]);
    // Le clavier reste près du cours rétabli, sans repartir du menu.
    choose(w, "Rétablir : Maths");
    tabs(w, 1);
    assert_eq!(
        focused(w).as_deref(),
        Some("Annuler ce cours : Maths, mercredi 23 décembre 2026 à 08:00")
    );
}

#[gpui::test]
async fn the_timetable_stays_within_reach_in_a_small_window(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let session = with_subjects(&folder);
    add_slot(&session, "Maths", Rhythm::Weekly, "08:00", "09:00");
    let (_, mut window) = launch(&folder, cx).await;
    window.simulate_resize(size(px(420.), px(420.)));
    command(&mut window, "4");
    for _ in 0..8 {
        command(&mut window, "=");
    }
    for _ in 0..40 {
        tabs(&mut window, 1);
        window.run_until_parked();
        let focused = window.debug_bounds("focus").expect("contrôle atteint");
        assert!(
            focused.top() >= px(0.) && focused.bottom() <= px(420.) && focused.right() <= px(420.),
            "{focused:?}"
        );
    }
}
