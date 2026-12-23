//! État partagé par les écrans : la session, le dernier message, l'écran demandé et le
//! zoom.
mod desk;
pub use desk::{Asked, Desk, Work};

use crate::{
    audio::{self, Sound},
    labels::sentence,
    reminders,
    session::{Clock, OpenError, Problem, Session},
    ui::{
        mascot::{Mascot, mascot},
        palette::{Palette, palette},
    },
};
use chrono::NaiveDate;
use gpui::{Context, SharedString};
use memora::{
    domain::{
        color::Color,
        course::ChapterId,
        mascot::{Situation, mood},
        preferences::{Preferences, Theme},
        profile::{Profile, ProfileDetails, ProfileId},
        review::ReviewId,
        support::Filter,
    },
    storage::StoreError,
};
use std::{
    cell::Cell,
    collections::HashSet,
    path::{Path, PathBuf},
};

const BLOCKED: &str =
    "Sauvegarde ou restauration en cours : rien ne s’enregistre avant la fin. Réessaie ensuite.";

/// Pourcentages proposés.
const ZOOMS: [u16; 8] = [80, 90, 100, 110, 125, 150, 175, 200];
const USUAL_ZOOM: usize = 2;

/// Message affiché au-dessus de l'écran.
#[derive(Clone)]
pub struct Notice {
    pub text: SharedString,
    /// Faux pour un refus ou un échec.
    pub good: bool,
}

impl Notice {
    fn bad(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            good: false,
        }
    }
}

/// Données lues pour un écran, ou la cause à afficher à leur place : un échec de
/// lecture ne doit jamais passer pour une liste vide.
pub type Loaded<T> = Result<T, SharedString>;

/// Bulle dont la séance est ouverte, et ses J terminés dont l'arrivée reste à montrer. Ils
/// sont déjà enregistrés.
pub struct Landing {
    pub chapter: ChapterId,
    pub color: Color,
    /// Places autour du centre à son départ. Elle n'y est pas si elle vient de la liste.
    pub places: Vec<Option<ChapterId>>,
    /// Nombre de J terminés, et leur jour.
    pub finished: Option<(NaiveDate, usize)>,
}

pub struct AppState {
    folder: Option<PathBuf>,
    clock: Clock,
    session: Result<Session, OpenError>,
    notice: Option<Notice>,
    /// Augmente quand les données ont pu changer : les écrans relisent alors les leurs.
    revision: u64,
    /// Nombre de retours dans la fenêtre : une autre a pu changer la séance affichée.
    returns: u64,
    /// Écran qu'un autre écran demande d'afficher.
    destination: Option<&'static str>,
    zoom: usize,
    /// Séances dont l'aide a été fermée, oubliées avec l'application.
    closed_help: HashSet<ReviewId>,
    /// Écrans où une saisie est en cours : ils ne se rouvrent pas sur leur liste.
    held: HashSet<&'static str>,
    landing: Option<Landing>,
    on_screen: &'static str,
    /// Filtre commun aux deux bibliothèques, tant qu'on reste entre elles.
    pub shelf: Filter,
    /// Événements déjà sonnés (#37).
    chimes: audio::Chimes,
    /// Mascotte montrée ou masquée (#34), relue quand `revision` a changé.
    mascot_shown: Cell<(u64, bool)>,
    /// Où en sont les envois de rappels, inconnu sans service.
    delivery: Option<reminders::Status>,
    desk: Desk,
}

impl AppState {
    pub fn open(folder: Option<PathBuf>, clock: Clock) -> Self {
        let mut state = Self {
            session: Err(OpenError::NoHome),
            folder,
            clock,
            notice: None,
            revision: 0,
            returns: 0,
            destination: None,
            zoom: USUAL_ZOOM,
            closed_help: HashSet::new(),
            held: HashSet::new(),
            landing: None,
            on_screen: "",
            shelf: Filter::default(),
            chimes: audio::Chimes::default(),
            mascot_shown: Cell::new((0, true)),
            delivery: None,
            desk: Desk::default(),
        };
        state.load();
        state
    }

    fn load(&mut self) {
        let opened = Session::open(self.folder.as_deref(), self.clock);
        self.revision += 1;
        self.session = opened.map(|(session, problem)| {
            self.notice = problem.map(|p| Notice::bad(message(&p)));
            session
        });
    }

    pub fn retry(&mut self, cx: &mut Context<Self>) {
        self.load();
        cx.notify();
    }

    /// Écran à l'affichage : un travail terminé ailleurs ne prend pas le clavier.
    pub fn on_screen(&self) -> &'static str {
        self.on_screen
    }

    pub fn set_on_screen(&mut self, section: &'static str) {
        self.on_screen = section;
    }

    /// Dossier des données, absent si le système n'en indique aucun.
    pub fn data_folder(&self) -> Option<&Path> {
        self.folder.as_deref()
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

    pub fn notice(&self) -> Option<&Notice> {
        self.notice.as_ref()
    }

    pub fn dismiss(&mut self, cx: &mut Context<Self>) {
        self.notice = None;
        cx.notify();
    }

    /// Saisie refusée avant d'atteindre le cœur.
    pub fn refuse(&mut self, reason: &str, cx: &mut Context<Self>) {
        self.notice = Some(Notice::bad(sentence(reason)));
        cx.notify();
    }

    /// Confirme une action réussie, puis affiche au besoin un autre écran.
    pub fn announce(
        &mut self,
        text: String,
        destination: Option<&'static str>,
        cx: &mut Context<Self>,
    ) {
        self.notice = Some(Notice {
            text: text.into(),
            good: true,
        });
        self.destination = destination;
        cx.notify();
    }

    pub fn visit(&mut self, section: &'static str, cx: &mut Context<Self>) {
        self.notice = None;
        self.destination = Some(section);
        self.revision += 1;
        cx.notify();
    }

    pub fn take_destination(&mut self) -> Option<&'static str> {
        self.destination.take()
    }

    pub fn delivery(&self) -> Option<&reminders::Status> {
        self.delivery.as_ref()
    }

    /// Ne change pas `revision` : aucune donnée n'a changé.
    pub fn set_delivery(&mut self, status: reminders::Status, cx: &mut Context<Self>) {
        if self.delivery.as_ref() != Some(&status) {
            self.delivery = Some(status);
            cx.notify();
        }
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn returns(&self) -> u64 {
        self.returns
    }

    /// Suit ce qui a changé dans une autre fenêtre, ou le passage au jour suivant, sans
    /// effacer le message affiché.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if let Ok(session) = &mut self.session {
            if let Err(problem) = session.refresh() {
                self.notice = Some(Notice::bad(message(&problem)));
            }
            self.revision += 1;
            self.returns += 1;
            cx.notify();
        }
    }

    /// Vrai si le profil est créé, même s'il n'a pas pu s'ouvrir.
    pub fn create(&mut self, details: ProfileDetails, cx: &mut Context<Self>) -> bool {
        if self.writes_blocked(cx) {
            return false;
        }
        let Ok(session) = &mut self.session else {
            return false;
        };
        let result = session.create(details);
        if result.is_ok() {
            self.landing = None;
            self.shelf = Filter::default();
            self.mascot_shown.set((0, true));
        }
        self.revision += 1;
        self.notice = match &result {
            Ok(None) => None,
            Ok(Some(cause)) => {
                let cause = message(cause);
                let text = format!("Profil créé. Ouvre-le depuis la liste. {cause}");
                Some(Notice::bad(text))
            }
            Err(cause) => Some(Notice::bad(message(cause))),
        };
        cx.notify();
        result.is_ok()
    }

    pub fn switch(&mut self, id: &ProfileId, cx: &mut Context<Self>) {
        if self.run(cx, |session| session.switch(id)).is_ok() {
            self.landing = None;
            self.shelf = Filter::default();
            self.mascot_shown.set((0, true));
        }
    }

    pub fn set_preferences(&mut self, preferences: Preferences, cx: &mut Context<Self>) {
        let _ = self.run(cx, |session| session.set_preferences(preferences));
    }

    /// Lit des données pour un écran, sans toucher au message affiché.
    pub fn load_with<T>(&self, read: impl FnOnce(&Session) -> Result<T, Problem>) -> Loaded<T> {
        match &self.session {
            Ok(session) => read(session).map_err(|problem| message(&problem)),
            Err(cause) => Err(cause.to_string().into()),
        }
    }

    /// Pendant une sauvegarde, dit pourquoi rien ne s'enregistre.
    pub fn writes_blocked(&mut self, cx: &mut Context<Self>) -> bool {
        let blocked = self.desk.blocks_writes();
        if blocked {
            self.notice = Some(Notice::bad(BLOCKED));
            cx.notify();
        }
        blocked
    }

    /// Agit sur la session. Un échec remplace le message affiché, une réussite l'efface.
    /// Refusé pendant une sauvegarde : l'écran garde alors sa saisie, comme quand la base
    /// ne répond pas.
    pub fn run<T>(
        &mut self,
        cx: &mut Context<Self>,
        action: impl FnOnce(&mut Session) -> Result<T, Problem>,
    ) -> Result<T, Problem> {
        if self.writes_blocked(cx) {
            return Err(Problem::Storage(StoreError::Unreadable(BLOCKED)));
        }
        self.consult(cx, action)
    }

    /// Comme [`Self::run`], pour ce qui ne fait que lire : permis pendant une sauvegarde.
    pub fn consult<T>(
        &mut self,
        cx: &mut Context<Self>,
        action: impl FnOnce(&mut Session) -> Result<T, Problem>,
    ) -> Result<T, Problem> {
        let session = self.session.as_mut().map_err(|_| Problem::NotFound)?;
        let result = action(session);
        self.notice = result.as_ref().err().map(|p| Notice::bad(message(p)));
        self.revision += 1;
        cx.notify();
        result
    }

    /// Une séance s'ouvre depuis Aujourd'hui.
    pub fn depart(&mut self, landing: Landing) {
        self.landing = Some(landing);
    }

    /// Un J de la séance ouverte vient d'être terminé le jour `date`.
    pub fn count_finished(&mut self, date: NaiveDate) {
        if let Some(landing) = &mut self.landing {
            let same_day = landing.finished.filter(|(day, _)| *day == date);
            landing.finished = Some((date, same_day.map_or(0, |(_, count)| count) + 1));
        }
    }

    /// Rendue une seule fois : quel que soit le chemin du retour, l'arrivée ne se rejoue pas.
    pub fn take_landing(&mut self) -> Option<Landing> {
        self.landing.take()
    }

    /// Retient, ou relâche, la saisie en cours d'un écran. Rien n'est redessiné.
    pub fn hold(&mut self, section: &'static str, held: bool) {
        if held {
            self.held.insert(section);
        } else {
            self.held.remove(section);
        }
    }

    pub fn holds(&self, section: &str) -> bool {
        self.held.contains(section)
    }

    /// Les saisies d'un profil ne passent pas au suivant.
    pub fn release_all(&mut self) {
        self.held.clear();
    }

    /// Un J vient d'être enregistré le jour `date` : son son, ou celui de fin de journée
    /// s'il était le dernier. Rien ne remonte : un réglage illisible laisse le silence.
    pub fn chime(&mut self, review: &ReviewId, date: NaiveDate, cx: &mut Context<Self>) {
        let Some(owner) = self.profile().map(|p| p.id.clone()) else {
            return;
        };
        let Ok(session) = &self.session else { return };
        let Ok(settings) = session.sounds() else {
            return;
        };
        let day_done = session.nothing_due().unwrap_or(false);
        let day = day_done.then_some((owner, date));
        let sound = self.chimes.validated(review.clone(), day);
        if let Some(sound) = sound.filter(|_| settings.enabled) {
            audio::play(sound, settings.volume, cx);
        }
    }

    /// Aperçu demandé par l'élève, même sons coupés. N'écrit rien.
    pub fn preview(&self, sound: Sound, cx: &mut Context<Self>) {
        let Ok(session) = &self.session else { return };
        let volume = session.sounds().map(|s| s.volume).unwrap_or_default();
        audio::play(sound, volume, cx);
    }

    /// Illisible, le choix reste le dernier connu de ce profil.
    pub fn shows_mascot(&self) -> bool {
        let (revision, known) = self.mascot_shown.get();
        if revision == self.revision {
            return known;
        }
        let session = self.session.as_ref().ok();
        let shown = session.and_then(|session| session.mascot_shown().ok());
        let shown = shown.unwrap_or(known);
        self.mascot_shown.set((self.revision, shown));
        shown
    }

    /// La mascotte pour ce que vit l'élève. `None`, masquée comprise : l'écran ne lui garde
    /// aucune place.
    pub fn mascot(&self, situation: Situation) -> Option<Mascot> {
        let mood = mood(situation)?;
        self.shows_mascot().then(|| mascot(mood, self.theme()))
    }

    pub fn close_help(&mut self, review: ReviewId, cx: &mut Context<Self>) {
        self.closed_help.insert(review);
        cx.notify();
    }

    pub fn offers_help(&self, review: &ReviewId) -> bool {
        !self.closed_help.contains(review)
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

/// Ce qu'un problème du cœur se dit à l'élève.
pub fn message(problem: &Problem) -> SharedString {
    match problem {
        Problem::Invalid(cause) => sentence(&cause.to_string()).into(),
        Problem::NotFound => "Cet élément n’existe plus dans ce profil.".into(),
        Problem::Conflict => {
            "Modifié entre-temps, peut-être dans une autre fenêtre. Voici ce qui est enregistré."
                .into()
        }
        Problem::Storage(cause) => format!(
            "Memora n’a pas pu lire ou enregistrer tes données. Réessaie. Détail technique : {}",
            sentence(&cause.to_string())
        )
        .into(),
    }
}
