//! Séances des J d'un chapitre : la fiche, un score par J, puis une liste et une fin par J.
//! Rien du contenu ne s'affiche avant le dernier score. Affichées par l'écran Aujourd'hui.
use super::{
    card::{CardViewer, Left},
    row,
};
use crate::{
    labels,
    session::{Bubble, Problem, Section, Session},
    state::{AppState, message},
    ui::{
        controls::{Button, back_to_top, focus_on, heading, panel, paragraph, swatch},
        mascot::Mascot,
        palette::Palette,
        slider::Slider,
    },
};
use chrono::NaiveDate;
use gpui::{
    AppContext, ClickEvent, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, Role,
    SharedString, Stateful, Subscription, Window, div, prelude::*,
};
use memora::domain::{
    course::{ChapterId, NotionId},
    cycle::CycleId,
    engine::Score,
    help::{Help, Tip},
    mascot::Situation,
    profile::Invalid,
    review::{Finished, Item, Review, ReviewId, Sheet, Status},
    support::{Face, Support, SupportId},
};
use memora::usecases::maintenance::Relearning;

/// L'élève revient aux bulles, séance terminée ou non.
pub struct Closed;

impl EventEmitter<Closed> for ReviewView {}

pub struct ReviewView {
    state: Entity<AppState>,
    chapter: ChapterId,
    /// Matière et titre, encore affichés quand tous les J sont terminés.
    sheet: Option<Sheet>,
    /// J à terminer.
    sections: Vec<Section>,
    /// J terminés ici.
    results: Vec<Outcome>,
    /// Cycles dont l'élève a écarté la reprise, oubliés en quittant la séance.
    declined: Vec<CycleId>,
    /// Curseur du J à noter. Un autre J en reçoit un neuf.
    slider: Entity<Slider>,
    scoring: Option<ReviewId>,
    /// Premier contrôle à atteindre, une fois tous les scores confirmés.
    main: FocusHandle,
    /// J qui porte `main`, au lieu du premier.
    main_in: Option<ReviewId>,
    _slider: Subscription,
    /// Cartes et fiches de chaque J de `sections`, vides avant le dernier score.
    supports: Vec<Vec<Support>>,
    /// Pourquoi les cartes et fiches n'ont pas pu être lues.
    unread: Option<SharedString>,
    /// Carte ou fiche affichée à la place de la séance, qui reste telle quelle.
    reading: Option<(Entity<CardViewer>, Subscription)>,
    /// J et support ouverts en dernier : le clavier revient sur leur bouton.
    opened: Option<(ReviewId, SupportId)>,
    opener: FocusHandle,
}

/// Un J terminé ici.
struct Outcome {
    course_date: Option<NaiveDate>,
    finished: Finished,
    /// Reprise en apprentissage encore proposée.
    offer: Option<Relearning>,
    /// L'élève l'a acceptée : la prochaine échéance annoncée ne vaut plus.
    restarted: bool,
}

fn new_slider(cx: &mut Context<ReviewView>) -> (Entity<Slider>, Subscription) {
    let slider = cx.new(|cx| Slider::new("Part du cours restituée de mémoire", cx));
    let changes = cx.observe(&slider, |_, _, cx| cx.notify());
    (slider, changes)
}

impl ReviewView {
    pub fn new(state: Entity<AppState>, bubble: Bubble, cx: &mut Context<Self>) -> Self {
        let (slider, changes) = new_slider(cx);
        let mut view = Self {
            state,
            chapter: bubble.chapter.clone(),
            sheet: None,
            sections: Vec::new(),
            results: Vec::new(),
            declined: Vec::new(),
            slider,
            scoring: None,
            main: cx.focus_handle().tab_stop(true),
            main_in: None,
            _slider: changes,
            supports: Vec::new(),
            unread: None,
            reading: None,
            opened: None,
            opener: cx.focus_handle().tab_stop(true),
        };
        view.show(bubble, cx);
        view
    }

    fn show(&mut self, bubble: Bubble, cx: &mut Context<Self>) {
        self.sections = bubble.sections;
        if let Some(section) = self.sections.first() {
            self.sheet = Some(section.session.sheet.clone());
        }
        let scoring = self.unscored().map(|s| s.session.review.id.clone());
        if self.scoring != scoring {
            // Un score choisi pour un J ne passe jamais au suivant.
            (self.slider, self._slider) = new_slider(cx);
            self.scoring = scoring;
        }
        self.load_supports(cx);
        cx.notify();
    }

    /// Un J redevenu sans score les masque de nouveau, même celui qu'on lisait.
    fn load_supports(&mut self, cx: &mut Context<Self>) {
        if self.unscored().is_some() {
            self.supports.clear();
            self.reading = None;
            return;
        }
        self.unread = None;
        let Ok(session) = self.state.read(cx).session() else {
            return;
        };
        let supports = self.sections.iter().map(|section| {
            match session.review_supports(&section.session.review.id) {
                Ok(found) => found,
                // Illisibles, ils ne passent pas pour absents : la liste à cocher reste.
                Err(problem @ Problem::Storage(_)) => {
                    self.unread = Some(message(&problem));
                    Vec::new()
                }
                // Un J du chapitre devenu dû les retient, comme le cœur le demande.
                Err(_) => Vec::new(),
            }
        });
        self.supports = supports.collect();
    }

    fn read(&mut self, review: ReviewId, rank: usize, window: &mut Window, cx: &mut Context<Self>) {
        let found = self
            .sections
            .iter()
            .position(|s| s.session.review.id == review);
        let Some(supports) = found.and_then(|at| self.supports.get(at)).cloned() else {
            return;
        };
        let Some(support) = supports.get(rank) else {
            return;
        };
        self.opened = Some((review, support.id.clone()));
        let state = self.state.clone();
        let back = "Revenir à la séance";
        let viewer = cx.new(|cx| CardViewer::new(state, supports, rank, back, cx));
        let closed = cx.subscribe_in(&viewer, window, |this, _, _: &Left, window, cx| {
            this.reading = None;
            back_to_top(cx);
            focus_on(&this.opener, window, cx);
            cx.notify();
        });
        back_to_top(cx);
        viewer.update(cx, |viewer, cx| viewer.focus(window, cx));
        self.reading = Some((viewer, closed));
        cx.notify();
    }

    /// Premier J sans score. Tant qu'il y en a un, aucune liste n'est affichée.
    fn unscored(&self) -> Option<&Section> {
        let mut sections = self.sections.iter();
        sections.find(|section| section.session.review.score.is_none())
    }

    /// Place le clavier sur ce qu'il y a à faire.
    pub fn focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.main_in = None;
        if let Some((viewer, _)) = &self.reading {
            return viewer.update(cx, |viewer, cx| viewer.focus(window, cx));
        }
        let control = match self.unscored() {
            Some(_) => self.slider.read(cx).focus_handle(cx),
            None => self.main.clone(),
        };
        focus_on(&control, window, cx);
    }

    /// Repart de ce qui est enregistré. Illisible pour l'instant, la bulle affichée reste.
    fn reload(&mut self, cx: &mut Context<Self>) {
        // Ouvrir une bulle peut écrire : pendant une sauvegarde, celle affichée reste.
        if self.state.read(cx).desk().blocks_writes() {
            return;
        }
        let Ok(session) = self.state.read(cx).session() else {
            return;
        };
        match session.open_bubble(&self.chapter) {
            Ok(bubble) => self.show(bubble, cx),
            Err(Problem::Storage(_)) => {}
            // Plus aucun J à faire dans ce chapitre.
            Err(_) => self.sections.clear(),
        }
        cx.notify();
    }

    /// Une reprise proposée sous un résultat a pu être acceptée ou perdre sa raison
    /// ailleurs : elle est relue. Illisible pour l'instant, elle reste affichée.
    fn refresh_offers(&mut self, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        for result in &mut self.results {
            let Some(offer) = &result.offer else { continue };
            if let Ok(current) = state.load_with(|s| s.relearning(&offer.cycle_id)) {
                result.offer = current;
            }
        }
    }

    fn is_empty(&self) -> bool {
        self.sections.is_empty() && self.results.is_empty()
    }

    /// Met la bulle au jour `today`. Faux s'il n'y a plus rien à y montrer.
    pub fn follow(&mut self, today: NaiveDate, cx: &mut Context<Self>) -> bool {
        self.results.retain(|r| r.finished.attempt.date == today);
        self.refresh_offers(cx);
        if !self.sections.is_empty() {
            self.reload(cx);
        }
        !self.is_empty()
    }

    /// Après un conflit, montre l'état enregistré. Si tout a été terminé ailleurs, le
    /// message reste affiché sur la liste.
    fn recover(&mut self, problem: &Problem, window: &mut Window, cx: &mut Context<Self>) {
        let outdated = matches!(
            problem,
            Problem::Conflict | Problem::NotFound | Problem::Invalid(Invalid::ConfirmedScore)
        );
        if !outdated {
            return;
        }
        self.refresh_offers(cx);
        self.reload(cx);
        if self.is_empty() {
            cx.emit(Closed);
        } else {
            self.focus(window, cx);
        }
    }

    fn change(
        &mut self,
        action: impl FnOnce(&Session) -> Result<Bubble, Problem>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let state = &self.state;
        match state.update(cx, |state, cx| state.run(cx, |session| action(session))) {
            Ok(bubble) => {
                self.show(bubble, cx);
                true
            }
            Err(problem) => {
                self.recover(&problem, window, cx);
                false
            }
        }
    }

    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.scoring.clone() else {
            return;
        };
        let percent = self.slider.read(cx).percent();
        let score = percent.and_then(|percent| Score::new(percent.into()).ok());
        let Some(score) = score else {
            let reason = "choisis d’abord ton score, même s’il est de 0\u{a0}%";
            self.state.update(cx, |state, cx| state.refuse(reason, cx));
            return self.focus(window, cx);
        };
        let chapter = self.chapter.clone();
        if self.change(|s| s.confirm_score(&chapter, &id, score), window, cx) {
            back_to_top(cx);
            self.focus(window, cx);
        }
    }

    /// Coche ou signale, puis relit la bulle : un J du chapitre a pu devenir dû.
    fn mark(
        &mut self,
        action: impl FnOnce(&Session) -> Result<Review, Problem>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let state = &self.state;
        match state.update(cx, |state, cx| state.run(cx, |session| action(session))) {
            // Gardé même si la relecture échoue : la case affichée est celle enregistrée.
            Ok(review) => {
                let mut sections = self.sections.iter_mut();
                if let Some(section) = sections.find(|s| s.session.review.id == review.id) {
                    section.session.review = review;
                }
            }
            Err(problem) => return self.recover(&problem, window, cx),
        }
        let chapter = self.chapter.clone();
        if self.change(|s| s.open_bubble(&chapter), window, cx) && self.unscored().is_some() {
            self.focus(window, cx);
        }
    }

    /// En cas de panne, la même clé resservira : la séance ne compte qu'une fois.
    fn finish(&mut self, id: &ReviewId, window: &mut Window, cx: &mut Context<Self>) {
        let rank = self
            .sections
            .iter()
            .position(|s| s.session.review.id == *id);
        let Some(rank) = rank else { return };
        let (state, session) = (&self.state, &self.sections[rank].session);
        let cycle = session.review.cycle_id.clone();
        match state.update(cx, |state, cx| state.run(cx, |s| s.finish_review(session))) {
            Ok(finished) => {
                // La séance est enregistrée : une proposition illisible ne la cache pas.
                let offer = state.read(cx).load_with(|s| s.relearning(&cycle));
                let date = finished.attempt.date;
                state.update(cx, |state, cx| {
                    state.count_finished(date);
                    state.chime(id, date, cx);
                });
                let section = self.sections.remove(rank);
                // Avec sa section : une relecture en échec ne les décale pas.
                if rank < self.supports.len() {
                    self.supports.remove(rank);
                }
                self.results.push(Outcome {
                    course_date: section.course_date,
                    finished,
                    offer: offer.ok().flatten(),
                    restarted: false,
                });
                self.reload(cx);
                back_to_top(cx);
                self.focus(window, cx);
            }
            Err(problem) => self.recover(&problem, window, cx),
        }
    }

    /// Accepte la reprise : l'entretien s'arrête, un J0 s'ouvre aujourd'hui.
    fn relearn(&mut self, offer: &Relearning, window: &mut Window, cx: &mut Context<Self>) {
        let done = self.state.update(cx, |state, cx| {
            let done = state.run(cx, |session| session.relearn(offer));
            if done.is_ok() {
                let text = "Reprise en apprentissage : un J0 est à faire aujourd’hui.";
                state.announce(text.into(), None, cx);
            }
            done
        });
        match done {
            Ok(()) => {
                let results = self.results.iter_mut();
                for result in results {
                    if result
                        .offer
                        .as_ref()
                        .is_some_and(|o| o.cycle_id == offer.cycle_id)
                    {
                        (result.offer, result.restarted) = (None, true);
                    }
                }
                self.reload(cx);
                back_to_top(cx);
                self.focus(window, cx);
            }
            Err(problem) => self.recover(&problem, window, cx),
        }
    }

    /// `name` dit quel J serait arrêté. `open` : sa séance en cours a déjà un score.
    fn offer(
        &self,
        name: &str,
        open: bool,
        offer: &Relearning,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        if self.declined.contains(&offer.cycle_id) {
            return None;
        }
        let cycle_key = offer.cycle_id.as_str();
        let lost = if open {
            " La séance en cours de ce J sera perdue, score confirmé et cases compris."
        } else {
            ""
        };
        let accepted = offer.clone();
        let accept = cx.listener(move |this, event: &ClickEvent, window, cx| {
            if is_deliberate(event) {
                this.relearn(&accepted, window, cx);
            }
        });
        let cycle = offer.cycle_id.clone();
        let decline = cx.listener(move |this, event: &ClickEvent, window, cx| {
            if is_first(event) {
                this.declined.push(cycle.clone());
                this.focus(window, cx);
                cx.notify();
            }
        });
        Some(
            panel(colors)
                .id(SharedString::from(format!("reprise-{cycle_key}")))
                .role(Role::Group)
                .aria_label(format!("Reprise en apprentissage proposée : {name}"))
                .border_color(colors.accent)
                .child(heading(
                    "titre-reprise",
                    2,
                    format!("{name} : plusieurs essais sous le seuil"),
                ))
                .child(paragraph(
                    "proposition",
                    format!(
                        "Tu peux reprendre ce cours en apprentissage : l’entretien s’arrête et \
                         un J0 est à faire aujourd’hui.{lost} Rien ne change sans ton accord."
                    ),
                ))
                .child(
                    row()
                        .child(
                            Button::new(
                                SharedString::from(format!("reprendre-{cycle_key}")),
                                "Reprendre en apprentissage",
                                colors,
                                accept,
                            )
                            .spoken(format!("Reprendre en apprentissage : {name}")),
                        )
                        .child(
                            Button::new(
                                SharedString::from(format!("continuer-{cycle_key}")),
                                "Continuer l’entretien",
                                colors,
                                decline,
                            )
                            .spoken(format!("Continuer l’entretien : {name}")),
                        ),
                ),
        )
    }

    /// À côté d'un titre.
    fn mascot(&self, situation: Situation, cx: &Context<Self>) -> Option<Mascot> {
        let mascot = self.state.read(cx).mascot(situation);
        mascot.map(Mascot::small)
    }

    fn header(&self, colors: Palette) -> Option<Div> {
        let sheet = self.sheet.as_ref()?;
        let subject = paragraph("matiere", sheet.subject_name.clone()).min_w_0();
        Some(
            panel(colors)
                .child(
                    row()
                        .flex_nowrap()
                        .child(swatch(sheet.subject_color, colors))
                        .child(subject),
                )
                .child(heading("titre", 1, sheet.chapter_title.clone())),
        )
    }

    fn evaluation(&self, section: &Section, colors: Palette, cx: &mut Context<Self>) -> Div {
        let label = match self.slider.read(cx).percent() {
            Some(percent) => format!("Confirmer {percent}\u{a0}%"),
            None => "Confirmer mon score".into(),
        };
        let confirm = cx.listener(|this, event: &ClickEvent, window, cx| {
            if is_first(event) {
                this.confirm(window, cx);
            }
        });
        let total = self.sections.len();
        let missing = self.sections.iter();
        let missing = missing.filter(|s| s.session.review.score.is_none()).count();
        described(panel(colors), section)
            .when(total > 1, |el| {
                let rank = total - missing + 1;
                el.child(paragraph(
                    "rang",
                    format!(
                        "Score {rank} sur {total} pour ce chapitre. Les notions s’affichent \
                         après le dernier."
                    ),
                ))
            })
            .child(
                row()
                    .gap_3()
                    .children(self.mascot(Situation::Recall, cx))
                    .child(heading("titre-score", 2, "De quoi te souviens-tu ?")),
            )
            .child(paragraph(
                "consigne",
                "Restitue le cours de mémoire, puis indique la part retrouvée. Les flèches \
                 changent le score de 1\u{a0}%, avec Maj de 10\u{a0}%. Une fois confirmé, il ne \
                 se corrige plus.",
            ))
            .child(self.slider.clone())
            .child(row().child(Button::new("confirmer", label, colors, confirm).primary()))
    }

    fn notion(
        &self,
        review: &ReviewId,
        rank: usize,
        item: &Item,
        main: bool,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let toggle = |on: bool, action: fn(&Session, &ReviewId, &NotionId, bool) -> _| {
            let (review, notion) = (review.clone(), item.notion_id.clone());
            cx.listener(move |this: &mut Self, event: &ClickEvent, window, cx| {
                if is_first(event) {
                    this.mark(|s| action(s, &review, &notion, on), window, cx);
                }
            })
        };
        let title = &item.title;
        let check = toggle(!item.checked, Session::check);
        let flag = toggle(!item.difficult, Session::flag_difficult);
        let check = Button::new(("notion", rank), title.clone(), colors, check);
        let check = check.check(item.checked);
        row()
            .child(if main {
                check.tracked(&self.main)
            } else {
                check
            })
            .child(
                Button::new(("difficile", rank), "Difficile", colors, flag)
                    .spoken(format!("{title} : difficile"))
                    .check(item.difficult),
            )
    }

    /// Cartes et fiches du J, ouvertes à la demande, sans rien valider.
    fn linked(
        &self,
        review: &ReviewId,
        supports: &[Support],
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if supports.is_empty() {
            return None;
        }
        let buttons = supports.iter().enumerate().map(|(rank, support)| {
            let id = review.clone();
            let open = cx.listener(move |this, event: &ClickEvent, window, cx| {
                if is_first(event) {
                    this.read(id.clone(), rank, window, cx);
                }
            });
            let key = format!("support-{}-{}", review.as_str(), support.id.as_str());
            let label = labels::support(&support.face);
            let button = Button::new(SharedString::from(key), label, colors, open);
            let last = self.opened.as_ref();
            if last.is_some_and(|(of, id)| of == review && *id == support.id) {
                button.tracked(&self.opener)
            } else {
                button
            }
        });
        let buttons: Vec<_> = buttons.collect();
        Some(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(heading("titre-supports", 2, "Cartes et fiches de ce cours"))
                .child(row().children(buttons)),
        )
    }

    /// Liste et fin d'un J. `first` porte le premier contrôle à atteindre.
    fn section(
        &self,
        section: &Section,
        first: bool,
        name: &str,
        supports: &[Support],
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let review = &section.session.review;
        let help = section.help.as_ref();
        let help = help.filter(|_| self.state.read(cx).offers_help(&review.id));
        let id = review.id.clone();
        let finish = cx.listener(move |this, event: &ClickEvent, window, cx| {
            if is_first(event) {
                this.finish(&id, window, cx);
            }
        });
        let label = if self.sections.len() + self.results.len() > 1 {
            let step = section.session.sheet.step;
            format!("Terminer {}", labels::step_of(step, section.course_date))
        } else {
            "J terminé".into()
        };
        let finish = Button::new("terminer", label, colors, finish).primary();
        let targeted: Vec<_> = review.targeted().iter().map(|i| i.title.as_str()).collect();
        let targeted = (!targeted.is_empty()).then(|| {
            paragraph(
                "reprise",
                format!("À reprendre d’abord : {}.", targeted.join(", ")),
            )
        });
        let mut notions = Vec::new();
        for (rank, item) in review.items.iter().enumerate() {
            let main = first && help.is_none() && rank == 0;
            notions.push(self.notion(&review.id, rank, item, main, colors, cx));
        }
        let only_finish = first && help.is_none() && notions.is_empty();
        let offer = section.relearning.as_ref();
        let offer = offer.and_then(|offer| self.offer(name, true, offer, colors, cx));
        described(panel(colors), section)
            // Une identité par séance : terminer un J ne déplace pas le clavier des autres.
            .id(SharedString::from(format!(
                "section-{}",
                review.id.as_str()
            )))
            .children(review.score.map(|score| {
                paragraph(
                    "score",
                    format!("Score confirmé : {}\u{a0}%.", score.percent()),
                )
            }))
            .children(help.map(|help| self.help(&review.id, help, first, colors, cx)))
            .child(heading(
                "titre-liste",
                2,
                "Révise, puis coche ce que tu as revu",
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
            .children(self.linked(&review.id, supports, colors, cx))
            .child(row().child(if only_finish {
                finish.tracked(&self.main)
            } else {
                finish
            }))
            .children(offer)
    }

    fn help(
        &self,
        review: &ReviewId,
        help: &Help,
        first: bool,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let id = review.clone();
        let close = cx.listener(move |this, event: &ClickEvent, window, cx| {
            if !is_first(event) {
                return;
            }
            let closed = id.clone();
            this.state
                .update(cx, |state, cx| state.close_help(closed, cx));
            // Le clavier reste dans ce J, sur sa liste.
            this.main_in = Some(id.clone());
            focus_on(&this.main, window, cx);
        });
        let close = Button::new("fermer-aide", "Fermer l’aide", colors, close);
        let tips = help.tips().into_iter().enumerate().map(|(rank, tip)| {
            let names: Vec<String> = match tip {
                Tip::FragileNotions => help.fragile.iter().map(|i| i.title.clone()).collect(),
                Tip::Cards => help
                    .cards
                    .iter()
                    .filter_map(|card| match &card.face {
                        Face::Card { front } => Some(front.clone()),
                        Face::Cloze { pieces } => Some(labels::pieces(pieces)),
                        Face::Sheet { .. } => None,
                    })
                    .collect(),
                Tip::ActiveRecall | Tip::SplitChapter => Vec::new(),
            };
            let names = if names.is_empty() {
                String::new()
            } else {
                format!(" ({})", names.join(" ; "))
            };
            paragraph(
                ("piste", rank),
                format!("{} : {}{names}", tip.title(), tip.advice()),
            )
        });
        let tips: Vec<_> = tips.collect();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded_lg()
            .border_1()
            .border_color(colors.accent)
            .child(
                row()
                    .gap_3()
                    .children(self.mascot(Situation::Scored { help: true }, cx))
                    .child(heading(
                        "titre-aide",
                        2,
                        "Trois essais sous le seuil : quelques pistes",
                    )),
            )
            .children(tips)
            .child(row().child(if first {
                close.tracked(&self.main)
            } else {
                close
            }))
    }
}

/// Vrai pour un clic qui répond à ce qui est affiché : ni le second d'un double-clic, ni celui
/// qui ramène à la fenêtre, dont le contenu a pu changer entre-temps.
pub(super) fn is_deliberate(event: &ClickEvent) -> bool {
    is_first(event) && !event.first_focus()
}

/// Faux pour le second clic d'un double-clic, qui viserait ce qui vient d'arriver sous le
/// pointeur.
pub(super) fn is_first(event: &ClickEvent) -> bool {
    event.click_count() < 2
}

/// Ajoute à la fiche ce qui distingue ce J de ceux du même chapitre.
fn described(panel: Div, section: &Section) -> Div {
    let sheet = &section.session.sheet;
    let status = match sheet.status {
        Status::Due => "prévu aujourd’hui".into(),
        Status::Late { days } => format!("en retard de {}", labels::days(days)),
    };
    let recovering = if sheet.recovering { " · reprise" } else { "" };
    let step = labels::step_of(sheet.step, section.course_date);
    let description = sheet.description.clone();
    panel
        .child(paragraph(
            "statut",
            format!("{step} · {status}{recovering}"),
        ))
        .children(description.map(|text| paragraph("description", text)))
}

fn result(rank: usize, outcome: &Outcome, colors: Palette) -> Stateful<Div> {
    let finished = &outcome.finished;
    let attempt = &finished.attempt;
    let score = attempt.score.percent();
    let next = if outcome.restarted {
        "Entretien arrêté : un J0 est à faire aujourd’hui.".into()
    } else {
        labels::next_review(attempt.date, finished.next)
    };
    panel(colors)
        .id(("resultat", rank))
        .child(heading(
            "titre-fin",
            2,
            format!("{} terminé", labels::step(attempt.step)),
        ))
        .children(
            outcome
                .course_date
                .map(|date| paragraph("cours", format!("Cours du {}.", labels::short_date(date)))),
        )
        .child(paragraph("score", format!("Score : {score}\u{a0}%.")))
        .child(paragraph("motif", labels::reason(finished)))
        .child(paragraph("prochaine", next))
}

impl Render for ReviewView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = self.state.read(cx).colors();
        if let Some((viewer, _)) = &self.reading {
            return div().child(viewer.clone());
        }
        self.slider
            .update(cx, |slider, cx| slider.set_colors(colors, cx));
        let mut results = Vec::new();
        for (rank, outcome) in self.results.iter().enumerate() {
            results.push(result(rank, outcome, colors).into_any_element());
            if let Some(offer) = &outcome.offer {
                let step = labels::step_of(outcome.finished.attempt.step, outcome.course_date);
                let offer = self.offer(&step, false, offer, colors, cx);
                results.extend(offer.map(IntoElement::into_any_element));
            }
        }
        let page = div()
            .flex()
            .flex_col()
            .gap_5()
            .children(self.header(colors))
            .children(results);
        let leave = cx.listener(|_, event: &ClickEvent, _, cx| {
            if is_first(event) {
                cx.emit(Closed);
            }
        });
        if self.sections.is_empty() {
            let back = Button::new("revenir", "Revenir à Aujourd’hui", colors, leave);
            return page.child(row().child(back.primary().tracked(&self.main)));
        }
        // Deux J d'un même chapitre ne se confondent pas.
        let names = self.sections.iter();
        let names = names.map(|s| labels::step_of(s.session.sheet.step, s.course_date));
        let names = labels::distinct(names.collect());
        let page = match self.unscored() {
            Some(section) => page.child(self.evaluation(section, colors, cx)),
            None => {
                let mut sections = Vec::new();
                let main = self.main_in.as_ref();
                let main = main.and_then(|id| {
                    let mut sections = self.sections.iter();
                    sections.position(|s| s.session.review.id == *id)
                });
                for (rank, section) in self.sections.iter().enumerate() {
                    let first = rank == main.unwrap_or(0);
                    let supports = self.supports.get(rank).map_or(&[][..], Vec::as_slice);
                    sections.push(self.section(section, first, &names[rank], supports, colors, cx));
                }
                page.children(sections)
            }
        };
        // Avant les scores, les propositions suivent la séance ; ensuite, chacune est dans
        // son J.
        let mut offers = Vec::new();
        if self.unscored().is_some() {
            for (section, name) in self.sections.iter().zip(&names) {
                let open = section.session.review.score.is_some();
                let offer = section.relearning.as_ref();
                offers.extend(offer.and_then(|o| self.offer(name, open, o, colors, cx)));
            }
        }
        let unread = self.unread.clone().filter(|_| self.unscored().is_none());
        let unread = unread.map(|cause| {
            let retry = cx.listener(|this, _: &ClickEvent, _, cx| {
                this.load_supports(cx);
                cx.notify();
            });
            panel(colors)
                .child(
                    paragraph(
                        "supports-illisibles",
                        format!("Tes cartes et fiches ne se lisent pas pour l’instant. {cause}"),
                    )
                    .text_color(colors.danger),
                )
                .child(row().child(Button::new("relire-supports", "Réessayer", colors, retry)))
        });
        let page = page.children(unread).children(offers);
        let scored = self
            .sections
            .iter()
            .any(|s| s.session.review.score.is_some());
        let pause = if scored {
            "Quitter maintenant ne valide rien : scores confirmés et cases sont gardés."
        } else {
            "Quitter maintenant ne valide rien."
        };
        page.child(
            row()
                .child(Button::new("quitter", "Quitter la séance", colors, leave))
                .child(paragraph("pause", pause).text_color(colors.muted).min_w_0()),
        )
    }
}
