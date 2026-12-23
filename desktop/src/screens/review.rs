//! Séance d'un J : la fiche, l'auto-évaluation, la checklist, puis la suite. Affichée par
//! l'écran Aujourd'hui.
use super::row;
use crate::{
    labels,
    session::Problem,
    state::AppState,
    ui::{
        controls::{Button, back_to_top, focus_on, heading, panel, paragraph, swatch},
        palette::Palette,
        slider::Slider,
    },
};
use chrono::NaiveDate;
use gpui::{
    AppContext, ClickEvent, Context, Div, Entity, EventEmitter, FocusHandle, Focusable,
    Subscription, Window, div, prelude::*,
};
use memora::domain::{
    course::NotionId,
    engine::Score,
    profile::Invalid,
    review::{Finished, Item, Review, Session, Status},
};

/// L'élève revient à la liste, séance terminée ou non.
pub struct Closed;

impl EventEmitter<Closed> for ReviewView {}

pub struct ReviewView {
    state: Entity<AppState>,
    session: Session,
    slider: Entity<Slider>,
    finished: Option<Finished>,
    /// Premier contrôle de l'étape en cours, une fois le score confirmé.
    main: FocusHandle,
    _slider: Subscription,
}

impl ReviewView {
    pub fn new(state: Entity<AppState>, session: Session, cx: &mut Context<Self>) -> Self {
        let slider = cx.new(|cx| Slider::new("Part du cours restituée de mémoire", cx));
        Self {
            _slider: cx.observe(&slider, |_, _, cx| cx.notify()),
            state,
            session,
            slider,
            finished: None,
            main: cx.focus_handle().tab_stop(true),
        }
    }

    /// Place le clavier sur ce qu'il y a à faire.
    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        let control = match self.session.review.score {
            Some(_) => self.main.clone(),
            None => self.slider.read(cx).focus_handle(cx),
        };
        focus_on(&control, window, cx);
    }

    /// Met la fiche au jour `today`. Faux si la séance n'a plus lieu d'être affichée : son
    /// résultat date d'un autre jour, ou le J a avancé dans une autre fenêtre.
    pub fn follow(&mut self, today: NaiveDate, cx: &mut Context<Self>) -> bool {
        if let Some(finished) = &self.finished {
            return finished.attempt.date == today;
        }
        let review = &self.session.review;
        let Ok(session) = self.state.read(cx).session() else {
            return true;
        };
        let current = match session.open_review(&review.cycle_id) {
            Ok(current) => current,
            // Illisible pour l'instant : la séance affichée reste utilisable.
            Err(Problem::Storage(_)) => return true,
            Err(_) => return false,
        };
        let same = current.review.id == review.id;
        if same {
            self.session.sheet = current.sheet;
            cx.notify();
        }
        same
    }

    /// Après un conflit, repart de ce qui est enregistré. Si le J a avancé ailleurs, il n'y
    /// a plus rien à montrer ici : le message reste affiché sur la liste, et le score choisi
    /// pour ce J ne passe pas au suivant.
    fn recover(&mut self, problem: &Problem, cx: &mut Context<Self>) {
        let outdated = matches!(
            problem,
            Problem::Conflict | Problem::NotFound | Problem::Invalid(Invalid::ConfirmedScore)
        );
        if !outdated {
            return;
        }
        let cycle = &self.session.review.cycle_id;
        let current = self.state.read(cx).load_with(|s| s.open_review(cycle));
        match current {
            Ok(session) if session.review.id == self.session.review.id => {
                self.session = session;
            }
            _ => cx.emit(Closed),
        }
        cx.notify();
    }

    fn change(
        &mut self,
        action: impl FnOnce(&crate::session::Session) -> Result<Review, Problem>,
        cx: &mut Context<Self>,
    ) {
        let state = &self.state;
        match state.update(cx, |state, cx| state.run(cx, |session| action(session))) {
            Ok(review) => {
                self.session.review = review;
                cx.notify();
            }
            Err(problem) => self.recover(&problem, cx),
        }
    }

    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let percent = self.slider.read(cx).percent();
        let score = percent.and_then(|percent| Score::new(percent.into()).ok());
        let Some(score) = score else {
            let reason = "choisis d’abord ton score, même s’il est de 0\u{a0}%";
            self.state.update(cx, |state, cx| state.refuse(reason, cx));
            return self.focus(window, cx);
        };
        let id = self.session.review.id.clone();
        self.change(|session| session.confirm_score(&id, score), cx);
        // Confirmé ici ou dans une autre fenêtre : la suite est la checklist.
        if self.session.review.score.is_some() {
            self.focus(window, cx);
        }
    }

    fn check(&mut self, notion: &NotionId, on: bool, cx: &mut Context<Self>) {
        let id = self.session.review.id.clone();
        self.change(|session| session.check(&id, notion, on), cx);
    }

    fn flag(&mut self, notion: &NotionId, on: bool, cx: &mut Context<Self>) {
        let id = self.session.review.id.clone();
        self.change(|session| session.flag_difficult(&id, notion, on), cx);
    }

    /// En cas de panne, la même clé resservira : la séance ne compte qu'une fois.
    fn finish(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = &self.state;
        let session = &self.session;
        match state.update(cx, |state, cx| state.run(cx, |s| s.finish_review(session))) {
            Ok(finished) => {
                self.finished = Some(finished);
                back_to_top(cx);
                focus_on(&self.main, window, cx);
                cx.notify();
            }
            Err(problem) => self.recover(&problem, cx),
        }
    }

    fn sheet(&self, colors: Palette) -> Div {
        let sheet = &self.session.sheet;
        let status = match sheet.status {
            Status::Due => "prévu aujourd’hui".into(),
            Status::Late { days } => format!("en retard de {}", labels::days(days)),
        };
        let recovering = if sheet.recovering { " · reprise" } else { "" };
        panel(colors)
            .child(
                row()
                    .flex_nowrap()
                    .child(swatch(sheet.subject_color, colors))
                    .child(paragraph("matiere", sheet.subject_name.clone()).min_w_0()),
            )
            .child(heading("titre", 1, sheet.chapter_title.clone()))
            .child(paragraph(
                "statut",
                format!("J{} · {status}{recovering}", sheet.step.day()),
            ))
            .children(
                sheet
                    .description
                    .clone()
                    .map(|text| paragraph("description", text)),
            )
    }

    fn evaluation(&self, colors: Palette, cx: &mut Context<Self>) -> Div {
        let label = match self.slider.read(cx).percent() {
            Some(percent) => format!("Confirmer {percent}\u{a0}%"),
            None => "Confirmer mon score".into(),
        };
        let confirm = cx.listener(|this, _: &ClickEvent, window, cx| this.confirm(window, cx));
        panel(colors)
            .child(heading("titre-score", 2, "De quoi te souviens-tu ?"))
            .child(paragraph(
                "consigne",
                "Restitue le cours de mémoire, puis indique la part retrouvée. Les flèches \
                 changent le score de 1\u{a0}%, avec Maj de 10\u{a0}%. Une fois confirmé, il ne \
                 se corrige plus.",
            ))
            .child(self.slider.clone())
            .child(row().child(Button::new("confirmer", label, colors, confirm).primary()))
    }

    fn notion(&self, rank: usize, item: &Item, colors: Palette, cx: &mut Context<Self>) -> Div {
        let Item {
            title,
            checked,
            difficult,
            ..
        } = item;
        let (id, on) = (item.notion_id.clone(), !checked);
        let check = cx.listener(move |this, _: &ClickEvent, _, cx| this.check(&id, on, cx));
        let (id, on) = (item.notion_id.clone(), !difficult);
        let flag = cx.listener(move |this, _: &ClickEvent, _, cx| this.flag(&id, on, cx));
        let check = Button::new(("notion", rank), title.clone(), colors, check).check(*checked);
        row()
            .child(if rank == 0 {
                check.tracked(&self.main)
            } else {
                check
            })
            .child(
                Button::new(("difficile", rank), "Difficile", colors, flag)
                    .spoken(format!("{title} : difficile"))
                    .check(*difficult),
            )
    }

    fn checklist(&self, score: Score, colors: Palette, cx: &mut Context<Self>) -> Div {
        let review = &self.session.review;
        let finish = cx.listener(|this, _: &ClickEvent, window, cx| this.finish(window, cx));
        let finish = Button::new("terminer", "J terminé", colors, finish).primary();
        let targeted = review.targeted();
        let targeted = (!targeted.is_empty()).then(|| {
            let titles: Vec<_> = targeted.iter().map(|item| item.title.as_str()).collect();
            paragraph(
                "reprise",
                format!("À reprendre d’abord : {}.", titles.join(", ")),
            )
        });
        let mut notions = Vec::new();
        for (rank, item) in review.items.iter().enumerate() {
            notions.push(self.notion(rank, item, colors, cx));
        }
        let empty = notions.is_empty();
        panel(colors)
            .child(heading(
                "titre-liste",
                2,
                "Révise, puis coche ce que tu as revu",
            ))
            .child(paragraph(
                "score",
                format!("Score confirmé : {}\u{a0}%.", score.percent()),
            ))
            .children(notions)
            .child(match review.progress() {
                Some(percent) => paragraph(
                    "avancement",
                    format!("Avancement : {percent}\u{a0}%. Tu peux terminer sans tout cocher."),
                ),
                None => paragraph("sans-notion", "Ce cours n’a pas de notion à cocher."),
            })
            .children(targeted)
            .child(row().child(if empty {
                finish.tracked(&self.main)
            } else {
                finish
            }))
    }

    fn result(&self, finished: &Finished, colors: Palette, cx: &mut Context<Self>) -> Div {
        let Finished {
            attempt,
            reason,
            next,
            ..
        } = finished;
        let (step, score) = (attempt.step.day(), attempt.score.percent());
        let close = cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(Closed));
        panel(colors)
            .child(heading("titre-fin", 2, format!("J{step} terminé")))
            .child(paragraph("score", format!("Score : {score}\u{a0}%.")))
            .child(paragraph("motif", labels::reason(*reason, attempt)))
            .child(paragraph(
                "prochaine",
                labels::next_review(attempt.date, *next),
            ))
            .child(
                row().child(
                    Button::new("revenir", "Revenir à Aujourd’hui", colors, close)
                        .primary()
                        .tracked(&self.main),
                ),
            )
    }
}

impl Render for ReviewView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = self.state.read(cx).colors();
        self.slider
            .update(cx, |slider, cx| slider.set_colors(colors, cx));
        let page = div().flex().flex_col().gap_5().child(self.sheet(colors));
        if let Some(finished) = &self.finished {
            return page.child(self.result(finished, colors, cx));
        }
        let leave = cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(Closed));
        let (step, pause) = match self.session.review.score {
            None => (
                self.evaluation(colors, cx),
                "Quitter maintenant ne valide rien.",
            ),
            Some(score) => (
                self.checklist(score, colors, cx),
                "Quitter maintenant ne valide rien : tu retrouveras ton score et tes cases.",
            ),
        };
        page.child(step).child(
            row()
                .child(Button::new("quitter", "Quitter la séance", colors, leave))
                .child(paragraph("pause", pause).text_color(colors.muted).min_w_0()),
        )
    }
}
