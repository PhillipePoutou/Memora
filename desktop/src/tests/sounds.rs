//! Sons facultatifs (#37). La sortie des tests note les sons et n'en joue aucun.
use super::*;
use crate::audio::{Outlet, Output, Sound};
use memora::domain::sound::{SoundSettings, Volume};
use std::{cell::RefCell, rc::Rc};

type Heard = Rc<RefCell<Vec<(Sound, u8)>>>;

struct Recorder(Heard);

impl Output for Recorder {
    fn play(&self, sound: Sound, volume: Volume) {
        self.0.borrow_mut().push((sound, volume.percent()));
    }
}

fn listen(cx: &mut TestAppContext) -> Heard {
    let heard = Heard::default();
    let recorder = Recorder(heard.clone());
    cx.update(|cx| cx.set_global(Outlet(Box::new(recorder))));
    heard
}

fn ready() -> Folder {
    let folder = Folder::new();
    folder.session().create(details("Alix")).unwrap();
    folder
}

fn settings(folder: &Folder) -> (bool, u8) {
    let SoundSettings { enabled, volume } = folder.session().sounds().unwrap();
    (enabled, volume.percent())
}

fn enable(folder: &Folder) {
    let on = SoundSettings {
        enabled: true,
        ..Default::default()
    };
    folder.session().set_sounds(on).unwrap();
}

#[gpui::test]
async fn sounds_are_off_at_first_and_each_profile_keeps_its_own(cx: &mut TestAppContext) {
    let folder = ready();
    let heard = listen(cx);
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    open_in(w, "Réglages", "Sons");
    sees(
        w,
        &[
            "Sons activés = False",
            "40 % = True",
            "Memora ne sait pas si un mode « Ne pas déranger »",
        ],
    );
    assert_eq!(settings(&folder), (false, 40));
    choose(w, "Sons activés");
    choose(w, "80 %");
    sees(w, &["Sons activés = True", "80 % = True", "Volume : 80 %."]);
    assert_eq!(settings(&folder), (true, 80));
    assert!(heard.borrow().is_empty(), "régler ne fait pas de bruit");

    let mut session = folder.session();
    session.create(details("Noé")).unwrap();
    drop(session);
    assert_eq!(settings(&folder), (false, 40));
}

#[gpui::test]
async fn a_preview_plays_even_when_off_and_changes_nothing(cx: &mut TestAppContext) {
    let folder = ready();
    super::gallery::fill(&folder);
    let heard = listen(cx);
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    open_in(w, "Réglages", "Sons");
    let data = || {
        let store = Store::open(folder.0.join(FILE)).unwrap();
        let file = folder.0.join("avant.memora");
        let _ = fs::remove_file(&file);
        let session = folder.session();
        let owner = session.current().unwrap().id.clone();
        memora::usecases::backup::export(
            &store,
            &owner,
            NOON,
            memora::domain::backup::Pictures::Included,
            &file,
        )
        .unwrap();
        fs::read(file).unwrap()
    };
    let before = data();
    choose(w, "Écouter le son « Validation d’un J »");
    choose(w, "Écouter le son « Fin de journée »");
    assert_eq!(
        *heard.borrow(),
        [(Sound::Validation, 40), (Sound::DayEnd, 40)]
    );
    assert!(before == data(), "un aperçu a écrit quelque chose");
}

/// Note et termine tous les J proposés, au clavier.
fn finish_one(w: &mut VisualTestContext) {
    reach(w, "Part du cours restituée");
    w.simulate_keystrokes("end");
    choose(w, "Confirmer 100 %");
    choose(w, "J terminé");
}

fn two_due(folder: &Folder) {
    let session = folder.session();
    for name in ["Fractions", "Verbes"] {
        add_course(&session, name, name, "2026-12-23", "");
    }
}

#[gpui::test]
async fn a_validation_sounds_once_and_the_last_one_ends_the_day(cx: &mut TestAppContext) {
    let folder = ready();
    two_due(&folder);
    enable(&folder);
    let heard = listen(cx);
    let (state, mut window) = launch(&folder, cx).await;
    let w = &mut window;

    choose(w, "Commencer");
    finish_one(w);
    assert_eq!(*heard.borrow(), [(Sound::Validation, 40)]);
    choose(w, "Revenir à Aujourd’hui");
    choose(w, "Commencer");
    finish_one(w);
    assert_eq!(
        *heard.borrow(),
        [(Sound::Validation, 40), (Sound::DayEnd, 40)]
    );
    assert!(folder.session().nothing_due().unwrap());

    // Le même événement redit ne sonne pas de nouveau.
    let review = memora::domain::review::ReviewId::new("redit");
    let day = folder.session().today().unwrap();
    for _ in 0..2 {
        w.update(|_, cx| state.update(cx, |s, cx| s.chime(&review, day, cx)));
    }
    assert_eq!(heard.borrow().len(), 3);
}

/// Sons coupés comme sortie absente : tout s'enregistre pareil.
#[gpui::test]
async fn everything_works_in_silence(cx: &mut TestAppContext) {
    let folder = ready();
    two_due(&folder);
    let heard = listen(cx);
    let (_, mut window) = launch(&folder, cx).await;
    let w = &mut window;
    choose(w, "Commencer");
    finish_one(w);
    assert!(heard.borrow().is_empty(), "coupés au départ");

    // Activés, mais aucune sortie.
    enable(&folder);
    w.update(|_, cx| {
        cx.remove_global::<Outlet>();
    });
    choose(w, "Revenir à Aujourd’hui");
    choose(w, "Commencer");
    finish_one(w);
    assert!(folder.session().nothing_due().unwrap());
    assert!(heard.borrow().is_empty());
}
