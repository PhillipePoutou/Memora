//! Proposition de préparations avant un contrôle : ce qui serait ajouté, gardé ou retiré.
//! Affichée par l'écran Évaluations, qui porte l'accord et le refus.
use crate::{
    labels,
    ui::{
        controls::{heading, panel, paragraph},
        palette::Palette,
    },
};
use gpui::{Div, div, prelude::*};
use memora::domain::preparation::Proposal;

/// Ce que dit la proposition, sans ses boutons de réponse.
pub fn contents(proposal: &Proposal, colors: Palette) -> Div {
    let page = div().flex().flex_col().gap_5();
    if proposal.chapters.is_empty() {
        return page.child(panel(colors).child(paragraph(
            "aucune-preparation",
            "Aucune préparation à proposer : le contrôle est annulé, noté, ou trop proche.",
        )));
    }
    let chapters = proposal.chapters.iter().enumerate().map(|(rank, plan)| {
        let slots = plan.slots.iter().enumerate();
        let slots = slots.map(|(rank, slot)| paragraph(("creneau", rank), labels::slot(slot)));
        let removed = plan.removed.iter().enumerate().map(|(rank, preparation)| {
            let date = labels::long_date(preparation.date);
            paragraph(("retiree", rank), format!("Retirée : celle du {date}."))
        });
        let missing = (plan.missing > 0).then(|| {
            let missing = plan.missing;
            let text = format!("Sans place avant le contrôle : {missing}.");
            paragraph("sans-place", text).text_color(colors.danger)
        });
        panel(colors)
            .id(("chapitre-prepare", rank))
            .child(heading("titre-chapitre", 2, plan.title.clone()))
            .child(paragraph("besoin", labels::need(plan)).text_color(colors.muted))
            .children(slots)
            .children(removed)
            .children(missing)
    });
    page.children(chapters)
}
