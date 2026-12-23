//! Lecture des cartes et des fiches, une à la fois. Ce qu'une carte cache n'est demandé au
//! cœur qu'à l'activation : avant, ni l'écran ni son arbre d'accessibilité ne l'ont.
use super::{review::is_first, row, sheet_view::Shown};
use crate::{
    labels,
    state::AppState,
    ui::{
        controls::{Button, PageScroll, back_to_top, heading, panel, paragraph},
        palette::Palette,
    },
    window::page_size,
};
use gpui::{
    Animation, AnimationExt, ClickEvent, Context, Div, Entity, EventEmitter, FocusHandle,
    HighlightStyle, Role, SharedString, Stateful, StyledText, Subscription, Window, div,
    prelude::*, rems,
};
use memora::domain::support::{Answer, Face, Segment, Support, SupportId};
use std::{ops::Range, time::Duration};

const FLIP: Duration = Duration::from_millis(260);
/// Largeur d'une carte, en rem, quand la page le permet.
const WIDEST: f32 = 40.;

/// L'élève revient à ce qu'il faisait. Rien n'a été validé.
pub struct Left;

impl EventEmitter<Left> for CardViewer {}

pub struct CardViewer {
    state: Entity<AppState>,
    supports: Vec<Support>,
    rank: usize,
    /// Verso ou solutions, seulement pendant qu'ils sont montrés.
    answer: Option<Answer>,
    /// Retournements de la carte affichée, pour les animer.
    flips: usize,
    back: &'static str,
    flip: FocusHandle,
    leave: FocusHandle,
    /// Blocs de la fiche affichée, ou pourquoi ils ne se lisent pas.
    sheet: Option<Result<Shown, SharedString>>,
    revision: u64,
    _changes: Subscription,
}

impl CardViewer {
    /// `supports` n'est pas vide. `back` nomme le bouton de retour.
    pub fn new(
        state: Entity<AppState>,
        supports: Vec<Support>,
        rank: usize,
        back: &'static str,
        cx: &mut Context<Self>,
    ) -> Self {
        let changes = cx.observe(&state, |this, state, cx| {
            let revision = state.read(cx).revision();
            if this.revision != revision {
                this.revision = revision;
                this.reload(cx);
            }
        });
        let mut viewer = Self {
            sheet: None,
            revision: state.read(cx).revision(),
            rank: rank.min(supports.len().saturating_sub(1)),
            state,
            supports,
            answer: None,
            flips: 0,
            back,
            flip: cx.focus_handle().tab_stop(true),
            leave: cx.focus_handle().tab_stop(true),
            _changes: changes,
        };
        viewer.open_sheet(cx);
        cx.on_release(|this, cx| {
            if let Some(Ok(shown)) = this.sheet.take() {
                shown.forget(cx);
            }
        })
        .detach();
        viewer
    }

    fn open_sheet(&mut self, cx: &mut Context<Self>) {
        if let Some(Ok(shown)) = self.sheet.take() {
            shown.forget(cx);
        }
        let sheet = self.support().filter(|support| !hides(support));
        self.sheet = sheet.map(|support| {
            let state = self.state.read(cx);
            let opened = state.load_with(|s| s.open_sheet(&support.id));
            opened.map(|opened| Shown::new(opened.sheet))
        });
    }

    /// Ce qui se lit, et le rang de ce qui est affiché.
    pub fn position(&self) -> (Vec<Support>, usize) {
        (self.supports.clone(), self.rank)
    }

    pub fn support(&self) -> Option<&Support> {
        self.supports.get(self.rank)
    }

    /// Le clavier attend sur la carte sans que la page le rejoigne : une longue fiche
    /// s'ouvre à son début.
    pub fn focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let hides = self.support().is_some_and(hides);
        let control = if hides { &self.flip } else { &self.leave };
        control.focus(window, cx);
        cx.default_global::<PageScroll>().follow_focus = false;
        back_to_top(cx);
    }

    /// Modifiée ailleurs, la carte revient masquée.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        let Some(shown) = self.support() else { return };
        let state = self.state.read(cx);
        let Ok(latest) = state.load_with(|s| s.support(&shown.id)) else {
            return;
        };
        if latest != *shown {
            let rewritten = latest.version != shown.version;
            self.supports[self.rank] = latest;
            if rewritten {
                self.hide();
                self.open_sheet(cx);
            }
        }
        cx.notify();
    }

    fn hide(&mut self) {
        self.answer = None;
        self.flips = 0;
    }

    /// Retourne la carte. Rien n'est écrit.
    fn turn(&mut self, id: &SupportId, window: &mut Window, cx: &mut Context<Self>) {
        if self.answer.take().is_none() {
            let id = id.clone();
            let found = self.state.update(cx, |state, cx| {
                state.consult(cx, |session| session.reveal(&id))
            });
            let Ok(answer) = found else { return };
            self.answer = Some(answer);
        }
        self.flips += 1;
        self.focus(window, cx);
        cx.notify();
    }

    fn step(&mut self, forward: bool, cx: &mut Context<Self>) {
        let count = self.supports.len();
        self.rank = (self.rank + if forward { 1 } else { count - 1 }) % count;
        self.hide();
        self.open_sheet(cx);
        self.reload(cx);
        back_to_top(cx);
        cx.notify();
    }

    fn face(&self, support: &Support, colors: Palette) -> Vec<gpui::AnyElement> {
        let side = |id: &'static str, text: &'static str| {
            paragraph(id, text)
                .text_color(colors.muted)
                .into_any_element()
        };
        match (&support.face, &self.answer) {
            (Face::Card { .. }, Some(Answer::Back(back))) => vec![
                side("cote", "Verso"),
                paragraph("verso", back.clone()).into_any_element(),
            ],
            (Face::Card { front }, _) => vec![
                side("cote", "Recto"),
                paragraph("recto", front.clone()).into_any_element(),
            ],
            (Face::Cloze { .. }, Some(Answer::Cloze(segments))) => {
                vec![side("cote", "Solutions montrées"), solved(segments, colors)]
            }
            (Face::Cloze { pieces }, _) => vec![
                side("cote", "Texte à trous"),
                paragraph("trous", labels::pieces(pieces)).into_any_element(),
            ],
            (Face::Sheet { title, body }, _) => match &self.sheet {
                Some(Ok(shown)) => shown.render(colors),
                // Sans ses blocs, la fiche reste lisible en texte.
                other => {
                    let cause = other.as_ref().and_then(|sheet| sheet.as_ref().err());
                    let cause = cause.map(|cause| {
                        paragraph("illisible", cause.clone())
                            .text_color(colors.danger)
                            .into_any_element()
                    });
                    cause
                        .into_iter()
                        .chain([
                            heading("titre-fiche", 2, title.clone()).into_any_element(),
                            paragraph("texte-fiche", body.clone()).into_any_element(),
                        ])
                        .collect()
                }
            },
        }
    }
}

/// Vrai pour ce qui a une face à découvrir.
fn hides(support: &Support) -> bool {
    !matches!(support.face, Face::Sheet { .. })
}

/// Texte entier, solutions surlignées et soulignées, et répétées en clair pour qui ne les
/// voit pas.
fn solved(segments: &[Segment], colors: Palette) -> gpui::AnyElement {
    let mut text = String::new();
    let mut marks: Vec<(Range<usize>, HighlightStyle)> = Vec::new();
    let mut words = Vec::new();
    let style = HighlightStyle {
        background_color: Some(colors.accent.opacity(0.2)),
        underline: Some(gpui::UnderlineStyle {
            thickness: gpui::px(2.),
            ..Default::default()
        }),
        ..Default::default()
    };
    for segment in segments {
        match segment {
            Segment::Text(part) => text.push_str(part),
            Segment::Hidden(part) => {
                marks.push((text.len()..text.len() + part.len(), style));
                text.push_str(part);
                words.push(part.as_str());
            }
        }
    }
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .id("solutions")
                .role(Role::Paragraph)
                .aria_label(text.clone())
                .child(StyledText::new(text).with_highlights(marks)),
        )
        .child(paragraph(
            "liste-solutions",
            format!("Solutions : {}.", words.join(" ; ")),
        ))
        .into_any_element()
}

impl Render for CardViewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = self.state.read(cx).colors();
        let page = div().flex().flex_col().gap_4();
        let leave = cx.listener(|_, event: &ClickEvent, _, cx| {
            if is_first(event) {
                cx.emit(Left);
            }
        });
        let leave = Button::new("retour-support", self.back, colors, leave).tracked(&self.leave);
        let Some(support) = self.support() else {
            return page.child(row().child(leave));
        };
        // En rem : la place offerte est donnée avant zoom.
        let room = page_size(window, cx).width / 16.;
        let width = if room > 0. { room.min(WIDEST) } else { WIDEST };
        let card: Stateful<Div> = panel(colors)
            .id("carte")
            .role(Role::Group)
            .aria_label(match support.face {
                Face::Sheet { .. } => "Fiche",
                _ => "Carte",
            })
            .flex_none()
            .w(rems(width))
            .children(self.face(support, colors));
        // Une rotation n'existant pas ici, la carte se déplie depuis son milieu. Rien ne
        // bouge quand l'élève demande moins d'animations.
        let card = if self.flips == 0 || cx.reduce_motion() {
            card.into_any_element()
        } else {
            div()
                .flex()
                .justify_center()
                .overflow_hidden()
                .debug_selector(|| "retournement".into())
                .child(card)
                .with_animation(
                    ("retournement", self.flips),
                    Animation::new(FLIP),
                    move |el, time| el.w(rems(width * time.max(0.02))),
                )
                .into_any_element()
        };
        let turn = hides(support).then(|| {
            let id = support.id.clone();
            let turn = cx.listener(move |this, event: &ClickEvent, window, cx| {
                if is_first(event) {
                    this.turn(&id, window, cx);
                }
            });
            let label = match (&support.face, &self.answer) {
                (Face::Cloze { .. }, None) => "Montrer les solutions",
                (Face::Cloze { .. }, Some(_)) => "Masquer les solutions",
                (_, None) => "Retourner la carte",
                (_, Some(_)) => "Revenir au recto",
            };
            Button::new("retourner", label, colors, turn)
                .primary()
                .tracked(&self.flip)
        });
        let count = self.supports.len();
        let around = (count > 1).then(|| {
            let previous = cx.listener(|this, event: &ClickEvent, _, cx| {
                if is_first(event) {
                    this.step(false, cx);
                }
            });
            let next = cx.listener(|this, event: &ClickEvent, _, cx| {
                if is_first(event) {
                    this.step(true, cx);
                }
            });
            row()
                .child(paragraph(
                    "rang-support",
                    format!("{} sur {count}", self.rank + 1),
                ))
                .child(Button::new("precedente", "Précédente", colors, previous))
                .child(Button::new("suivante", "Suivante", colors, next))
        });
        // Au-dessus : une longue lecture s'ouvre à son début, le clavier en vue.
        page.child(row().children(turn).child(leave))
            .child(card)
            .children(around)
    }
}
