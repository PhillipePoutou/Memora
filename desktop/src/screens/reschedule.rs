//! Déplacement voulu d'un J : la date, ce qu'elle contredit, l'accord, et l'annulation.
//! Affiché par l'écran Planning.
use super::{
    FORM, Submit,
    review::{is_deliberate, is_first},
    row,
    today::line,
    unreadable,
};
use crate::{
    draft, labels,
    session::{PlannedReview, Problem},
    state::{AppState, Loaded},
    ui::{
        controls::{Button, heading, panel, paragraph},
        palette::Palette,
        text_field::TextField,
    },
};
use chrono::NaiveDate;
use gpui::{
    AppContext, ClickEvent, Context, Entity, EventEmitter, FocusHandle, Role, Subscription, Window,
    div, prelude::*,
};
use memora::{
    domain::{cycle::CycleId, reschedule::Preview},
    usecases::reschedule::Outcome,
};

const OUTDATED: &str = "ta charge, tes plafonds, un contrôle ou le jour ont changé : le J n’a pas \
                        été déplacé. Voici le nouvel aperçu";

/// Retour au planning, sur la semaine du jour où le J a été mis s'il a bougé.
pub struct Closed(pub Option<NaiveDate>);

pub struct MoveView {
    state: Entity<AppState>,
    cycle: CycleId,
    review: Loaded<Option<PlannedReview>>,
    date: Entity<TextField>,
    /// Ce que donnerait la date saisie.
    preview: Option<Preview>,
    /// Change avec l'aperçu : un appui commencé sur l'un ne confirme pas l'autre.
    round: usize,
    /// Ce qui vient de s'afficher : Tab repart de là.
    landing: FocusHandle,
    revision: u64,
    _changes: [Subscription; 2],
}

impl EventEmitter<Closed> for MoveView {}

impl MoveView {
    pub fn new(state: Entity<AppState>, cycle: CycleId, cx: &mut Context<Self>) -> Self {
        let date = cx.new(|cx| TextField::new("Nouvelle date (JJ/MM/AAAA)", "", cx));
        let changes = [
            cx.observe(&state, |this, state, cx| {
                if this.revision != state.read(cx).revision() {
                    this.reload(cx);
                    if matches!(this.review, Ok(None)) {
                        this.state.update(cx, |state, cx| {
                            state.refuse("ce J n’a plus de révision à déplacer", cx);
                        });
                        cx.emit(Closed(None));
                    } else {
                        this.follow(cx);
                    }
                }
                cx.notify();
            }),
            // Un aperçu ne reste pas sous une autre date que la sienne.
            cx.observe(&date, |this, date, cx| {
                let written = draft::date(&date.read(cx).text());
                if this.preview.as_ref().is_some_and(|p| written != Some(p.to)) {
                    this.preview = None;
                    cx.notify();
                }
            }),
        ];
        let mut view = Self {
            review: Ok(None),
            cycle,
            date,
            preview: None,
            round: 0,
            landing: cx.focus_handle(),
            revision: 0,
            _changes: changes,
            state,
        };
        view.reload(cx);
        view
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.landing.focus(window, cx);
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        self.revision = state.revision();
        self.review = state.load_with(|session| session.planned_review(&self.cycle));
    }

    /// Un aperçu affiché ne reste pas à l'écran s'il ne vaut plus.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let Some(shown) = &self.preview else { return };
        let state = self.state.read(cx);
        match state.load_with(|session| session.preview_move(&self.cycle, shown.to)) {
            Ok(latest) if latest != *shown => {
                self.state
                    .update(cx, |state, cx| state.refuse(OUTDATED, cx));
                self.preview = Some(latest);
                self.round += 1;
            }
            Ok(_) => {}
            Err(_) => self.preview = None,
        }
    }

    fn show(&mut self, preview: Preview, window: &mut Window, cx: &mut Context<Self>) {
        self.preview = Some(preview);
        self.round += 1;
        self.landing.focus(window, cx);
        cx.notify();
    }

    fn ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(to) = draft::date(&self.date.read(cx).text()) else {
            let reason = "la date s’écrit JJ/MM/AAAA, par exemple 05/01/2027";
            return self.state.update(cx, |state, cx| state.refuse(reason, cx));
        };
        let preview = self.state.update(cx, |state, cx| {
            state.consult(cx, |session| session.preview_move(&self.cycle, to))
        });
        if let Ok(preview) = preview {
            self.show(preview, window, cx);
        }
    }

    /// `overrule` n'est vrai que sous les conflits affichés avec le bouton.
    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(preview) = self.preview.clone() else {
            return;
        };
        let overrule = !preview.conflicts.is_empty();
        let outcome = self.state.update(cx, |state, cx| {
            let outcome = state.run(cx, |session| session.confirm_move(&preview, overrule));
            match &outcome {
                Ok(Outcome::Moved) => {
                    let date = labels::long_date(preview.to);
                    state.announce(format!("J déplacé au {date}."), None, cx);
                }
                Ok(Outcome::Outdated(_)) => state.refuse(OUTDATED, cx),
                Err(_) => {}
            }
            outcome
        });
        match outcome {
            Ok(Outcome::Moved) => cx.emit(Closed(Some(preview.to))),
            Ok(Outcome::Outdated(latest)) => self.show(latest, window, cx),
            Err(Problem::Conflict | Problem::NotFound) => {
                self.preview = None;
                cx.notify();
            }
            Err(_) => {}
        }
    }

    fn undo(&mut self, cx: &mut Context<Self>) {
        let Ok(Some(review)) = &self.review else {
            return;
        };
        let Some(moved) = review.moved else { return };
        let today = review.today;
        let undone = self.state.update(cx, |state, cx| {
            let undone = state.run(cx, |session| session.undo_move(&self.cycle, moved.version));
            if undone.is_ok() {
                let date = labels::long_date(moved.previous);
                let text = format!("Déplacement annulé : le J revient au {date}.");
                state.announce(text, None, cx);
            }
            undone
        });
        if undone.is_ok() {
            // Une date passée se montre aujourd'hui.
            cx.emit(Closed(Some(moved.previous.max(today))));
        }
    }

    fn outcome(
        &self,
        preview: &Preview,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let (from, to) = (
            labels::long_date(preview.from),
            labels::long_date(preview.to),
        );
        let limit = match preview.limit.map(|limit| limit.revisions()) {
            None => "sans limite".into(),
            Some(0) => "jour indisponible".into(),
            Some(limit) => format!("plafond de {limit}"),
        };
        let planned = preview.planned;
        let load = format!("Déjà prévu ce jour-là, J et préparations : {planned}, {limit}.");
        let conflicts = preview.conflicts.iter().enumerate();
        let conflicts = conflicts.map(|(rank, conflict)| {
            paragraph(("conflit", rank), labels::move_conflict(conflict)).text_color(colors.danger)
        });
        let first_free = preview.first_free.map(|day| {
            let choose = cx.listener(move |this, event: &ClickEvent, window, cx| {
                if is_first(event) {
                    let text = labels::short_date(day);
                    this.date.update(cx, |field, cx| field.set_text(&text, cx));
                    this.preview = None;
                    this.ask(window, cx);
                }
            });
            let label = format!("Voir plutôt le {}", labels::long_date(day));
            row().child(Button::new("premier-libre", label, colors, choose))
        });
        let round = self.round;
        let confirm = cx.listener(move |this, event: &ClickEvent, window, cx| {
            if is_deliberate(event) && this.round == round {
                this.confirm(window, cx);
            }
        });
        let label = if preview.conflicts.is_empty() {
            format!("Déplacer au {to}")
        } else {
            format!("Déplacer quand même au {to}")
        };
        panel(colors)
            .id("apercu")
            .role(Role::Group)
            .aria_label("Aperçu du déplacement")
            .child(heading("titre-apercu", 2, format!("Du {from} au {to}")))
            .child(paragraph("charge", load))
            .children(conflicts)
            .children(first_free)
            .child(row().child(Button::new(("confirmer", round), label, colors, confirm).primary()))
    }
}

impl Render for MoveView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = self.state.read(cx).colors();
        self.date.update(cx, |date, cx| date.set_colors(colors, cx));
        let close = cx.listener(|_, event: &ClickEvent, _, cx| {
            if is_first(event) {
                cx.emit(Closed(None));
            }
        });
        let back = row().child(Button::new("revenir", "Revenir au planning", colors, close));
        let page = div()
            .flex()
            .flex_col()
            .gap_5()
            .track_focus(&self.landing)
            .child(heading("titre", 1, "Déplacer un J"));
        let review = match &self.review {
            Ok(Some(review)) => review,
            // Le retour au planning est demandé.
            Ok(None) => return page.child(back),
            Err(cause) => {
                return page
                    .child(unreadable(cause.clone(), &self.state, colors))
                    .child(back);
            }
        };
        let due = labels::long_date(review.due);
        let moved = review.moved.map(|moved| {
            let undo = cx.listener(|this, event: &ClickEvent, _, cx| {
                if is_deliberate(event) {
                    this.undo(cx);
                }
            });
            let previous = labels::long_date(moved.previous);
            let label = format!("Annuler le déplacement : revenir au {previous}");
            panel(colors)
                .child(paragraph("deplace", labels::postponed(&moved)))
                .child(row().child(Button::new(
                    ("annuler", moved.version as usize),
                    label,
                    colors,
                    undo,
                )))
        });
        let ask = cx.listener(|this, event: &ClickEvent, window, cx| {
            if is_first(event) {
                this.ask(window, cx);
            }
        });
        let form = panel(colors)
            .key_context(FORM)
            .on_action(cx.listener(|this, _: &Submit, window, cx| this.ask(window, cx)))
            .child(self.date.clone())
            .child(row().child(Button::new("voir", "Voir ce que ça donne", colors, ask)));
        let preview = self.preview.clone();
        let preview = preview.map(|preview| self.outcome(&preview, colors, cx));
        page.child(
            panel(colors)
                .child(row().child(line(
                    ("j", 0),
                    &review.entry,
                    None,
                    labels::entry(&review.entry),
                    colors,
                )))
                .child(paragraph("prevu", format!("Prévu le {due}."))),
        )
        .children(moved)
        .child(form)
        .children(preview)
        .child(back)
    }
}
