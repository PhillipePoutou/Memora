use super::*;
use crate::session::books::{Cover, year};

#[gpui::test]
async fn opening_an_archive_keeps_it_finished(cx: &mut TestAppContext) {
    let folder = Folder::new();
    let session = super::records::with_archive(&folder);
    let before = session
        .archive_board(&Default::default(), false)
        .unwrap()
        .entries;
    assert_eq!(before.len(), 1);
    pass_days(365);
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    open_in(w, "Mes cours", "Bibliothèque");
    choose(w, "Ouvrir Maths");
    choose(w, "2026 – 2027");
    choose(w, "01   Fractions");
    sees(w, &["Terminé", "J100", "Somme", "Voir les J finis"]);
    assert_eq!(
        session
            .archive_board(&Default::default(), false)
            .unwrap()
            .entries,
        before
    );
    assert!(session.agenda().unwrap().groups.is_empty());
}

#[gpui::test]
async fn books_show_linked_material_without_revealing_answers(cx: &mut TestAppContext) {
    let folder = Folder::new();
    super::gallery::fill(&folder);
    let (_, mut w) = launch(&folder, cx).await;
    w.simulate_resize(size(px(1180.), px(900.)));
    open_in(&mut w, "Mes cours", "Bibliothèque");
    w.run_until_parked();
    let first = w.debug_bounds("livre-0").unwrap();
    let third = w.debug_bounds("livre-2").unwrap();
    assert_eq!(first.top(), third.top());
    assert!(third.left() > first.right());
    w.simulate_resize(size(px(1000.), px(900.)));
    w.run_until_parked();
    assert!(w.debug_bounds("livre-2").unwrap().top() > w.debug_bounds("livre-0").unwrap().top());
    choose(&mut w, "Ouvrir Mathématiques");
    choose(&mut w, "01   Théorème de Thalès");
    sees(
        &mut w,
        &[
            "Que dit le théorème de Thalès",
            "Thalès en une page",
            "Réciproque",
        ],
    );
    misses(&mut w, "Des droites parallèles…");
}
#[test]
fn school_year_starts_in_august() {
    assert_eq!(year("2026-07-31".parse().unwrap()), 2025);
    assert_eq!(year("2026-08-01".parse().unwrap()), 2026);
}
#[test]
fn covers_are_local_to_a_profile_subject_and_year() {
    let folder = Folder::new();
    with_course(&folder, "2026-12-23", "");
    let mut s = folder.session();
    let owner = s.current().unwrap().id.clone();
    let id = s.subjects().unwrap()[0].id.clone();
    let cover = Cover {
        tint: PALETTE[2],
        motif: 5,
        photo: Some(
            crate::pictures::prepare(&crate::pictures::tests::noise(
                32,
                24,
                image::ImageFormat::Png,
            ))
            .unwrap(),
        ),
    };
    s.save_cover(&id, 2025, &cover).unwrap();
    assert_eq!(
        folder.session().cover(&id, 2025).unwrap(),
        Some(cover.clone())
    );
    assert_eq!(s.cover(&id, 2026).unwrap(), None);
    let other = s
        .add_subject(SubjectDetails::new("SVT", PALETTE[3]))
        .unwrap();
    assert_eq!(s.cover(&other.id, 2025).unwrap(), None);
    s.create(details("Sam")).unwrap();
    assert!(s.catalog().unwrap().is_empty());
    assert!(s.cover(&id, 2025).unwrap().is_none());
    assert!(s.save_cover(&id, 2025, &cover).is_err());
    s.switch(&owner).unwrap();
    assert_eq!(s.cover(&id, 2025).unwrap(), Some(cover));
}
#[gpui::test]
async fn keyboard_books_keep_homonyms_separate(cx: &mut TestAppContext) {
    let folder = Folder::new();
    with_course(&folder, "2024-12-23", "Ancienne notion");
    let session = folder.session();
    let id = session.subjects().unwrap()[0].id.clone();
    memora::usecases::mock_exams::set_hints(
        &Store::open(folder.0.join(FILE)).unwrap(),
        &session.current().unwrap().id,
        &id,
        memora::domain::exam_format::Hints {
            minutes: Some(45),
            ..Default::default()
        },
        clock(),
    )
    .unwrap();
    add_course(
        &session,
        "Maths",
        "Fractions",
        "2026-12-23",
        "Nouvelle notion",
    );
    add_course(&session, "SVT", "Cellule", "2025-12-23", "");
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    open_in(w, "Mes cours", "Bibliothèque");
    sees(
        w,
        &["Ouvrir Maths", "2024 – 2025", "2025 – 2026", "2026 – 2027"],
    );
    choose(w, "Ouvrir Maths");
    choose(w, "01   Fractions");
    sees(w, &["Nouvelle notion", "Historique des J", "45 min"]);
    misses(w, "Ancienne notion");
    choose(w, "Retour au sommaire");
    choose(w, "2025 – 2026");
    sees(w, &["Aucun chapitre"]);
    choose(w, "2024 – 2025");
    choose(w, "01   Fractions");
    sees(w, &["Ancienne notion", "23/12/2024"]);
    misses(w, "Nouvelle notion");
    misses(w, "45 min");
    choose(w, "← Mes cours");
    choose(w, "Personnaliser Maths");
    choose(w, "Oméga");
    choose(w, "Enregistrer la couverture");
    assert_eq!(session.cover(&id, 2024).unwrap().unwrap().motif, 11);
    assert!(session.cover(&id, 2026).unwrap().is_none());
}
