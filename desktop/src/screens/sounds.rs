//! Sons facultatifs (#37) : activer, volume et aperçu.
use super::{Section, row, unreadable};
use crate::{
    audio::Sound,
    state::{AppState, Loaded},
    ui::{
        controls::{Button, heading, options, panel, paragraph},
        palette::Palette,
    },
};
use gpui::{AppContext, ClickEvent, Context, Div, Entity, Subscription, Window, div, prelude::*};
use memora::domain::sound::{SoundSettings, Volume};

pub const SECTION: Section = Section {
    id: "ecran-sons",
    title: "Sons",
    order: 760,
    build: |state, _, cx| cx.new(|cx| Sounds::new(state, cx)).into(),
};

const CATALOGUE: [(Sound, &str, &str); 2] = [
    (
        Sound::Validation,
        "Validation d’un J",
        "Deux notes brèves quand un J est enregistré.",
    ),
    (
        Sound::DayEnd,
        "Fin de journée",
        "Quatre notes à la place, la première fois de la journée que tu n’as plus de J à faire.",
    ),
];

struct Sounds {
    state: Entity<AppState>,
    settings: Loaded<SoundSettings>,
    revision: u64,
    _changes: Subscription,
}

fn read(state: &AppState) -> Loaded<SoundSettings> {
    state.load_with(|session| session.sounds())
}

impl Sounds {
    fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let changes = cx.observe(&state, |this, state, cx| {
            let state = state.read(cx);
            if this.revision != state.revision() {
                this.revision = state.revision();
                this.settings = read(state);
            }
            cx.notify();
        });
        Self {
            settings: read(state.read(cx)),
            revision: state.read(cx).revision(),
            state,
            _changes: changes,
        }
    }

    fn save(&self, settings: SoundSettings, done: String, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            if state
                .run(cx, |session| session.set_sounds(settings))
                .is_ok()
            {
                state.announce(done, None, cx);
            }
        });
    }

    fn settings(&self, settings: SoundSettings, colors: Palette, cx: &mut Context<Self>) -> Div {
        let toggle = cx.listener(move |this, _: &ClickEvent, _, cx| {
            let enabled = !settings.enabled;
            let done = if enabled {
                "Sons activés."
            } else {
                "Sons coupés."
            };
            this.save(
                SoundSettings {
                    enabled,
                    ..settings
                },
                done.into(),
                cx,
            );
        });
        let toggle =
            Button::new("activer-sons", "Sons activés", colors, toggle).check(settings.enabled);
        let volumes = Volume::STEPS.map(|volume| {
            let choose = cx.listener(move |this, _: &ClickEvent, _, cx| {
                let done = format!("Volume : {}\u{a0}%.", volume.percent());
                this.save(SoundSettings { volume, ..settings }, done, cx);
            });
            let label = format!("{}\u{a0}%", volume.percent());
            Button::new(
                ("volume", usize::from(volume.percent())),
                label,
                colors,
                choose,
            )
            .option(volume == settings.volume)
        });
        panel(colors)
            .child(row().child(toggle))
            .child(options("volume", "Volume", colors, volumes))
    }

    fn catalogue(&self, colors: Palette, cx: &mut Context<Self>) -> Div {
        let sounds = CATALOGUE
            .into_iter()
            .enumerate()
            .map(|(rank, (sound, name, when))| {
                let listen = cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.state.update(cx, |state, cx| state.preview(sound, cx));
                });
                let listen = Button::new(("ecouter", rank), "Écouter", colors, listen)
                    .spoken(format!("Écouter le son « {name} »"));
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(paragraph(("son", rank), format!("{name}. {when}")))
                    .child(row().child(listen))
            });
        let sounds: Vec<_> = sounds.collect();
        panel(colors)
            .child(heading("titre-ecouter", 2, "Écouter"))
            .children(sounds)
            .child(
                paragraph(
                    "apercu",
                    "Écouter joue le son au volume choisi, même sons coupés. Rien n’est \
                     enregistré et ton planning ne change pas.",
                )
                .text_color(colors.muted),
            )
    }
}

impl Render for Sounds {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = self.state.read(cx).colors();
        let page = div()
            .flex()
            .flex_col()
            .gap_5()
            .child(heading("titre", 1, SECTION.title));
        let settings = match &self.settings {
            Ok(settings) => *settings,
            Err(cause) => return page.child(unreadable(cause.clone(), &self.state, colors)),
        };
        page.child(self.settings(settings, colors, cx))
            .child(self.catalogue(colors, cx))
            .child(paragraph(
                "silence",
                "Couper ou baisser le son de l’ordinateur coupe ou baisse aussi Memora. Memora \
                 ne sait pas si un mode « Ne pas déranger » ou « Concentration » est actif : \
                 pour être sûr du silence, laisse les sons coupés ici.",
            ))
    }
}
