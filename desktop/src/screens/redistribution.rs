//! Proposition de redistribution : ce qui changerait et pourquoi, puis ce qui reste à
//! trancher. Affichée par l'écran Planning, qui porte l'accord et le refus.
use super::{limits, row, today::line_of};
use crate::{
    labels,
    state::AppState,
    ui::{
        controls::{Button, heading, panel, paragraph},
        palette::Palette,
    },
};
use gpui::{App, Div, Entity, Window, div, prelude::*};
use memora::domain::redistribution::{DayPlan, Proposal};

/// Ce que dit la proposition, sans ses boutons de réponse.
pub fn contents(proposal: &Proposal, state: &Entity<AppState>, colors: Palette) -> Div {
    let Proposal {
        days,
        moves,
        conflicts,
        ..
    } = proposal;
    let page = div().flex().flex_col().gap_5();
    if proposal.is_empty() {
        return page.child(panel(colors).child(paragraph(
            "plus-rien",
            "Plus aucun jour trop chargé : il n’y a rien à déplacer.",
        )));
    }
    let moved = (!moves.is_empty()).then(|| {
        let lines = moves.iter().enumerate().map(|(rank, change)| {
            let color = change.item.card.subject_color;
            line_of(("deplacement", rank), color, labels::moved(change), colors)
        });
        panel(colors)
            .child(heading(
                "titre-deplacements",
                2,
                format!("Déplacements proposés ({})", moves.len()),
            ))
            .children(lines)
    });
    let conflicts = (!conflicts.is_empty()).then(|| {
        let days = conflicts.iter().enumerate().map(|(rank, conflict)| {
            let choices = conflict.choices.iter().enumerate();
            let choices = choices.map(|(rank, choice)| {
                let color = choice.item.card.subject_color;
                line_of(("a-trancher", rank), color, labels::choice(choice), colors)
            });
            div()
                .id(("conflit", rank))
                .flex()
                .flex_col()
                .gap_2()
                .child(heading("titre-conflit", 3, labels::conflict(conflict)))
                .children(choices)
        });
        let state = state.clone();
        let change = move |_: &_, _: &mut Window, cx: &mut App| {
            state.update(cx, |state, cx| state.visit(limits::SECTION.id, cx));
        };
        panel(colors)
            .child(heading(
                "titre-conflits",
                2,
                "Sans place : à toi de trancher",
            ))
            .child(paragraph(
                "aide-conflits",
                "Memora ne peut pas alléger assez ces jours. Les J ci-dessous y restent prévus. \
                 Tu peux les garder ainsi, ou modifier tes plafonds.",
            ))
            .children(days)
            .child(row().child(Button::new(
                "vers-plafonds",
                "Modifier les plafonds",
                colors,
                change,
            )))
    });
    let busy = |plan: &&DayPlan| plan.before + plan.after > 0;
    let days = days.iter().filter(busy).enumerate();
    let days = days.map(|(rank, plan)| paragraph(("jour", rank), labels::day_plan(plan)));
    page.children(moved).children(conflicts).child(
        panel(colors)
            .child(heading("titre-charge", 2, "Charge avant et après"))
            .children(days),
    )
}
