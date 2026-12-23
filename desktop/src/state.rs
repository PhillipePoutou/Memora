//! État partagé par les écrans : la session, le dernier message et le zoom.
use crate::{
    labels::sentence,
    session::{OpenError, Problem, Session},
    ui::palette::{Palette, palette},
};
use gpui::{Context, SharedString};
use memora::domain::{
    preferences::{Preferences, Theme},
    profile::{Profile, ProfileDetails, ProfileId},
};
use std::path::PathBuf;

/// Pourcentages proposés.
const ZOOMS: [u16; 8] = [80, 90, 100, 110, 125, 150, 175, 200];
const USUAL_ZOOM: usize = 2;

pub struct AppState {
    folder: Option<PathBuf>,
    session: Result<Session, OpenError>,
    notice: Option<SharedString>,
    zoom: usize,
}

impl AppState {
    pub fn open(folder: Option<PathBuf>) -> Self {
        let mut state = Self {
            session: Err(OpenError::NoHome),
            folder,
            notice: None,
            zoom: USUAL_ZOOM,
        };
        state.load();
        state
    }

    fn load(&mut self) {
        let opened = Session::open(self.folder.as_deref());
        self.session = opened.map(|(session, problem)| {
            self.notice = problem.map(|p| message(&p));
            session
        });
    }

    pub fn retry(&mut self, cx: &mut Context<Self>) {
        self.load();
        cx.notify();
    }

    pub fn session(&self) -> Result<&Session, &OpenError> {
        self.session.as_ref()
    }

    pub fn profile(&self) -> Option<&Profile> {
        self.session.as_ref().ok()?.current()
    }

    pub fn preferences(&self) -> Preferences {
        let profile = self.profile();
        profile.map_or_else(Preferences::default, |p| p.details.preferences.clone())
    }

    pub fn theme(&self) -> Theme {
        self.preferences().theme
    }

    pub fn colors(&self) -> Palette {
        palette(self.theme())
    }

    pub fn notice(&self) -> Option<&SharedString> {
        self.notice.as_ref()
    }

    pub fn dismiss(&mut self, cx: &mut Context<Self>) {
        self.notice = None;
        cx.notify();
    }

    /// Saisie refusée avant d'atteindre le cœur.
    pub fn refuse(&mut self, reason: &str, cx: &mut Context<Self>) {
        self.notice = Some(sentence(reason).into());
        cx.notify();
    }

    /// Suit les profils créés dans une autre fenêtre, sans effacer le message affiché.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if let Ok(session) = &mut self.session {
            if let Err(problem) = session.refresh() {
                self.notice = Some(message(&problem));
            }
            cx.notify();
        }
    }

    /// Vrai si le profil est créé, même s'il n'a pas pu s'ouvrir.
    pub fn create(&mut self, details: ProfileDetails, cx: &mut Context<Self>) -> bool {
        let Ok(session) = &mut self.session else {
            return false;
        };
        let result = session.create(details);
        self.notice = match &result {
            Ok(None) => None,
            Ok(Some(cause)) => {
                let cause = message(cause);
                Some(format!("Profil créé. Ouvre-le depuis la liste. {cause}").into())
            }
            Err(cause) => Some(message(cause)),
        };
        cx.notify();
        result.is_ok()
    }

    pub fn switch(&mut self, id: &ProfileId, cx: &mut Context<Self>) {
        self.run(cx, |session| session.switch(id));
    }

    pub fn set_preferences(&mut self, preferences: Preferences, cx: &mut Context<Self>) {
        self.run(cx, |session| session.set_preferences(preferences));
    }

    fn run(
        &mut self,
        cx: &mut Context<Self>,
        action: impl FnOnce(&mut Session) -> Result<(), Problem>,
    ) {
        if let Ok(session) = &mut self.session {
            self.notice = action(session).err().as_ref().map(message);
            cx.notify();
        }
    }

    pub fn zoom_percent(&self) -> u16 {
        ZOOMS[self.zoom]
    }

    pub fn zoom_in(&mut self, cx: &mut Context<Self>) {
        self.set_zoom((self.zoom + 1).min(ZOOMS.len() - 1), cx);
    }

    pub fn zoom_out(&mut self, cx: &mut Context<Self>) {
        self.set_zoom(self.zoom.saturating_sub(1), cx);
    }

    pub fn zoom_reset(&mut self, cx: &mut Context<Self>) {
        self.set_zoom(USUAL_ZOOM, cx);
    }

    fn set_zoom(&mut self, zoom: usize, cx: &mut Context<Self>) {
        self.zoom = zoom;
        cx.notify();
    }
}

fn message(problem: &Problem) -> SharedString {
    sentence(&problem.to_string()).into()
}
