//! Plafonds : combien de J et de préparations au plus chaque jour de la semaine. Un jour laissé vide n'a pas
//! de limite, un jour à zéro est indisponible.
use super::{
    FORM, Section, Submit, invite, planning, review::is_deliberate, row, today::plural, unreadable,
};
use crate::{
    labels,
    session::Limits,
    state::{AppState, Loaded},
    ui::{
        controls::{Button, focus_on, heading, panel, paragraph},
        palette::Palette,
        text_field::TextField,
    },
};
use gpui::{
    AppContext, ClickEvent, Context, Div, Entity, FocusHandle, Focusable, Role, Subscription,
    Window, div, prelude::*, rems,
};
use memora::{
    domain::capacity::{Capacity, InvalidCapacity, Limit, Weekday, impact},
    usecases,
};

pub const SECTION: Section = Section {
    id: "ecran-plafonds",
    title: "Plafonds",
    order: 350,
    build: |state, window, cx| cx.new(|cx| Form::new(state, window, cx)).into(),
};

const WEEK: [(Weekday, &str); 7] = [
    (Weekday::Mon, "Lundi"),
    (Weekday::Tue, "Mardi"),
    (Weekday::Wed, "Mercredi"),
    (Weekday::Thu, "Jeudi"),
    (Weekday::Fri, "Vendredi"),
    (Weekday::Sat, "Samedi"),
    (Weekday::Sun, "Dimanche"),
];

const SAVED: &str = "Plafonds enregistrés.";
const CHANGED: &str = "tes plafonds ont changé dans une autre fenêtre. Ta saisie n’est pas \
                       enregistrée : compare-la à ce qui l’est, puis enregistre de nouveau";

/// Jours trop chargés affichés, au plus.
const SHOWN: usize = 10;

struct Form {
    state: Entity<AppState>,
    limits: Loaded<Limits>,
    /// Derniers plafonds lus : un champ qui en diffère a été modifié par l'élève.
    known: Capacity,
    /// Du lundi au dimanche.
    fields: [Entity<TextField>; 7],
    /// Le formulaire, où attend le clavier quand la saisie est à comparer.
    area: FocusHandle,
    revision: u64,
    /// Un jour modifié ici l'a aussi été ailleurs, sans enregistrement depuis.
    changed: bool,
    /// Augmente avec chaque changement venu d'ailleurs : un clic commencé avant n'enregistre
    /// pas.
    round: usize,
    _changes: Vec<Subscription>,
}

/// Un champ vide retire la limite, sans rendre le jour indisponible.
fn parse(text: &str) -> Result<Option<Limit>, InvalidCapacity> {
    match text.trim() {
        "" => Ok(None),
        text => text.parse().map(Some),
    }
}

fn written(limit: Option<Limit>) -> String {
    limit.map_or(String::new(), |limit| limit.revisions().to_string())
}

fn meaning(limit: Option<Limit>) -> String {
    match limit.map(Limit::revisions) {
        None => "sans limite".into(),
        Some(0) => "indisponible, ni J ni préparation ce jour-là".into(),
        Some(count) => format!("{count} au plus, J et préparations comptés"),
    }
}

impl Form {
    fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let fields = WEEK.map(|(_, name)| cx.new(|cx| TextField::new(name, "", cx)));
        let mut changes = vec![cx.observe_in(&state, window, |this, state, window, cx| {
            let revision = state.read(cx).revision();
            if this.revision != revision && this.reload(false, cx) {
                this.warn(window, cx);
            }
            cx.notify();
        })];
        // Le sens de chaque valeur et l'effet du changement suivent la saisie.
        changes.extend(fields.each_ref().map(|field| {
            cx.observe(field, |this, _, cx| {
                if this.changed && !this.differs(cx) {
                    this.settle(cx);
                }
                cx.notify();
            })
        }));
        let mut form = Self {
            limits: Err("".into()),
            known: Capacity::default(),
            fields,
            area: cx.focus_handle(),
            revision: 0,
            changed: false,
            round: 0,
            _changes: changes,
            state,
        };
        form.reload(true, cx);
        form
    }

    /// La saisie n'est pas ce qui est enregistré.
    fn differs(&self, cx: &Context<Self>) -> bool {
        self.proposed(cx).as_ref() != Ok(&self.known)
    }

    /// Plus rien à comparer : le message du haut n'a plus lieu d'être.
    fn settle(&mut self, cx: &mut Context<Self>) {
        self.changed = false;
        let notice = self.state.read(cx).notice();
        if notice.is_some_and(|notice| notice.text == labels::sentence(CHANGED)) {
            self.state.update(cx, AppState::dismiss);
        }
    }

    /// Le clavier quitte le champ ou le bouton : Entrée n'enregistre pas ce que l'élève n'a
    /// pas comparé. Le message du haut reste visible où que soit la page, mais ne s'affiche
    /// pas sur un autre écran.
    fn warn(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.changed = true;
        self.round += 1;
        if self.area.contains_focused(window, cx) {
            self.area.focus(window, cx);
            self.state.update(cx, |state, cx| state.refuse(CHANGED, cx));
        }
        cx.notify();
    }

    /// Relit les plafonds. Sauf `all`, un champ modifié par l'élève garde sa saisie.
    /// Vrai si l'un d'eux a aussi été changé ailleurs.
    fn reload(&mut self, all: bool, cx: &mut Context<Self>) -> bool {
        let state = self.state.read(cx);
        self.revision = state.revision();
        self.limits = state.load_with(|session| session.limits());
        let Ok(limits) = &self.limits else {
            return false;
        };
        let latest = &limits.settings.capacity;
        let mut clash = false;
        for ((day, _), field) in WEEK.into_iter().zip(&self.fields) {
            let (typed, before) = (parse(&field.read(cx).text()), self.known.weekly(day));
            if !all && typed != Ok(before) {
                clash |= latest.weekly(day) != before && typed != Ok(latest.weekly(day));
            } else {
                let text = written(latest.weekly(day));
                field.update(cx, |field, cx| field.set_text(&text, cx));
            }
        }
        self.known = latest.clone();
        clash
    }

    /// Les plafonds saisis, ou le rang du premier jour illisible.
    fn proposed(&self, cx: &Context<Self>) -> Result<Capacity, (usize, InvalidCapacity)> {
        let mut capacity = self.known.clone();
        for (rank, ((day, _), field)) in WEEK.into_iter().zip(&self.fields).enumerate() {
            let limit = parse(&field.read(cx).text()).map_err(|cause| (rank, cause))?;
            capacity.set_weekly(day, limit);
        }
        Ok(capacity)
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(limits) = &self.limits else { return };
        let version = limits.settings.version;
        let capacity = match self.proposed(cx) {
            Ok(capacity) => capacity,
            Err((rank, cause)) => {
                let reason = format!("{} : {cause}", WEEK[rank].1);
                self.state.update(cx, |state, cx| state.refuse(&reason, cx));
                let field = self.fields[rank].read(cx).focus_handle(cx);
                return focus_on(&field, window, cx);
            }
        };
        let saved = self.state.update(cx, |state, cx| {
            let saved = state.run(cx, |session| session.save_limits(version, &capacity));
            if saved.is_ok() {
                state.announce(SAVED.into(), None, cx);
            }
            saved
        });
        match saved {
            Ok(()) => {
                self.changed = false;
                self.reload(true, cx);
            }
            // La saisie reste, à côté de ce qui est enregistré.
            Err(usecases::Error::Conflict) => {
                self.reload(false, cx);
                if self.differs(cx) {
                    self.warn(window, cx);
                } else {
                    // L'autre fenêtre a enregistré la même chose.
                    self.state
                        .update(cx, |state, cx| state.announce(SAVED.into(), None, cx));
                }
            }
            Err(_) => {}
        }
    }

    fn day(&self, rank: usize, colors: Palette, cx: &Context<Self>) -> Div {
        let (name, field) = (WEEK[rank].1, &self.fields[rank]);
        let (text, ink) = match parse(&field.read(cx).text()) {
            Ok(limit) => (meaning(limit), colors.text),
            Err(cause) => (cause.to_string(), colors.danger),
        };
        let saved = self.known.weekly(WEEK[rank].0);
        let text = if parse(&field.read(cx).text()) == Ok(saved) {
            format!("{name} : {text}.")
        } else {
            format!("{name} : {text}. Enregistré : {}.", meaning(saved))
        };
        row()
            .items_end()
            .child(div().w(rems(12.)).max_w_full().child(field.clone()))
            .child(
                paragraph(("sens", rank), text)
                    .min_w_0()
                    .py_2()
                    .text_color(ink),
            )
    }

    /// Ce que changeraient les plafonds saisis, avant de les enregistrer.
    fn effect(&self, limits: &Limits, colors: Palette, cx: &Context<Self>) -> Option<Div> {
        let proposed = self.proposed(cx).ok()?;
        let saved = &limits.settings.capacity;
        if proposed == *saved {
            return None;
        }
        let impacts = impact(saved, &proposed, &limits.tasks, limits.today);
        let mut over: Vec<_> = impacts.into_iter().map(|impact| impact.day).collect();
        over.retain(|day| day.excess() > 0);
        let more = over.len().saturating_sub(SHOWN);
        let days = over.iter().take(SHOWN).enumerate().map(|(rank, day)| {
            let date = labels::day_from(limits.today, day.date);
            let text = labels::sentence(&format!("{date} : {}", labels::load(day)));
            paragraph(("effet", rank), text)
        });
        Some(
            panel(colors)
                .child(heading("titre-effet", 2, "Avec ces plafonds"))
                .when(over.is_empty(), |el| {
                    let text = "Aucun des jours modifiés ne serait trop chargé.";
                    el.child(paragraph("sans-effet", text))
                })
                .children(days)
                .when(more > 0, |el| {
                    let s = plural(more);
                    let text = format!("Et {more} autre{s} jour{s} trop chargé{s} ensuite.");
                    el.child(paragraph("autres-effets", text))
                })
                .child(
                    paragraph(
                        "rappel-effet",
                        "Enregistrer ne déplace ni J ni préparation.",
                    )
                    .text_color(colors.muted),
                ),
        )
    }
}

impl Render for Form {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = self.state.read(cx).colors();
        for field in &self.fields {
            field.update(cx, |field, cx| field.set_colors(colors, cx));
        }
        let page = div()
            .flex()
            .flex_col()
            .gap_5()
            .child(heading("titre", 1, SECTION.title));
        let limits = match &self.limits {
            Ok(limits) => limits,
            Err(cause) => return page.child(unreadable(cause.clone(), &self.state, colors)),
        };
        let effect = self.effect(limits, colors, cx);
        let round = self.round;
        let save = cx.listener(move |this, event: &ClickEvent, window, cx| {
            if is_deliberate(event) && this.round == round {
                this.submit(window, cx);
            }
        });
        let days = (0..WEEK.len()).map(|rank| self.day(rank, colors, cx));
        let days: Vec<_> = days.collect();
        page.child(
            panel(colors)
                .id("formulaire")
                .role(Role::Group)
                .aria_label("Plafonds de la semaine")
                .track_focus(&self.area)
                .key_context(FORM)
                .on_action(cx.listener(|this, _: &Submit, window, cx| this.submit(window, cx)))
                .children(self.changed.then(|| {
                    paragraph("change-ailleurs", labels::sentence(CHANGED))
                        .role(Role::Alert)
                        .text_color(colors.danger)
                }))
                .child(heading(
                    "titre-plafonds",
                    2,
                    "Nombre de J et de préparations par jour, au plus",
                ))
                .child(paragraph(
                    "aide",
                    "Chaque J et chaque préparation prend une place. Laisse un jour vide pour ne \
                     pas lui fixer de limite. Écris 0 pour un jour où tu n’es pas disponible.",
                ))
                .children(days)
                .child(
                    row().child(
                        Button::new(
                            ("enregistrer", round),
                            "Enregistrer les plafonds",
                            colors,
                            save,
                        )
                        .primary(),
                    ),
                ),
        )
        .children(effect)
        .child(invite(
            "Si aujourd’hui ou l’un des six jours suivants est trop chargé, le planning \
             propose une autre répartition. Rien ne bouge sans ton accord.",
            ("vers-planning", "Ouvrir le planning"),
            planning::SECTION.id,
            &self.state,
            colors,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_field_is_not_a_zero() {
        assert_eq!(parse("  "), Ok(None));
        assert_eq!(parse(" 0 "), Ok(Some(Limit::UNAVAILABLE)));
        assert_ne!(meaning(None), meaning(Some(Limit::UNAVAILABLE)));
        for text in ["-1", "2,5", "2.0", "+3", "six"] {
            assert_eq!(parse(text), Err(InvalidCapacity::Limit), "{text}");
        }
    }
}
