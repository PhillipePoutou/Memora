use super::*;
use crate::labels;
use memora::domain::{
    cycle::CycleState,
    exam_format::QuestionKind,
    support::{Face, Piece},
};
impl Books {
    pub(super) fn details(
        &self,
        ch: &Chapter,
        data: &Reading,
        c: Palette,
        cx: &Context<Self>,
    ) -> Div {
        let mut body = div().flex().flex_col().gap_3();
        if let Some(text) = &ch.details.description {
            body = body.child(paragraph("description", text.clone()))
        }
        for (i, (course, notions)) in data.lessons.iter().enumerate() {
            let d = &course.details;
            body = body.child(
                paragraph(
                    ("cours", i),
                    format!(
                        "{} · {}",
                        labels::short_date(d.date),
                        d.title_in(&ch.details)
                    ),
                )
                .font_weight(gpui::FontWeight::BOLD),
            );
            if let Some(text) = &d.description {
                body = body.child(paragraph(("notes", i), text.clone()))
            }
            if let Some(date) = d.deadline {
                body = body.child(paragraph(
                    ("echeance", i),
                    format!("À savoir pour le {}", labels::short_date(date)),
                ))
            }
            let names = notions
                .iter()
                .map(|n| {
                    format!(
                        "{}{}",
                        n.details.title,
                        if n.details.difficult {
                            " (difficile)"
                        } else {
                            ""
                        }
                    )
                })
                .collect::<Vec<_>>();
            body = body.child(paragraph(
                ("notions", i),
                if names.is_empty() {
                    "Aucune notion renseignée.".into()
                } else {
                    format!("Notions · {}", names.join(" · "))
                },
            ))
        }
        let hints = &data.hints;
        let mut info = hints
            .kinds
            .iter()
            .map(|kind| {
                match kind {
                    QuestionKind::Choice => "QCM",
                    QuestionKind::TrueFalse => "Vrai ou faux",
                    QuestionKind::Recall => "Questions de cours",
                    QuestionKind::Exercise => "Exercices",
                    QuestionKind::Essay => "Rédaction",
                }
                .to_string()
            })
            .collect::<Vec<_>>();
        if let Some(n) = hints.questions {
            info.push(format!("{n} questions"))
        }
        if let Some(n) = hints.minutes {
            info.push(format!("{n} min"))
        }
        if let Some(n) = hints.total {
            info.push(format!("Sur {}", n.hundredths() as f32 / 100.))
        }
        if info.is_empty() {
            info.push("Aucune indication enregistrée.".into())
        }
        body = body
            .child(heading("prof", 3, "Indications du professeur"))
            .child(paragraph("consignes", info.join(" · ")))
            .child(heading("supports", 3, "Supports"));
        if data.supports.is_empty() {
            body = body.child(paragraph("aucun", "Aucun support lié."))
        }
        for (i, face) in data.supports.iter().enumerate() {
            let text = match face {
                Face::Sheet { title, body } => format!("Fiche · {title}\n{body}"),
                Face::Card { front } => format!("Carte · {front}"),
                Face::Cloze { pieces } => format!(
                    "Texte à trous · {}",
                    pieces
                        .iter()
                        .map(|p| match p {
                            Piece::Text(s) => s.as_str(),
                            Piece::Gap => "[…]",
                        })
                        .collect::<String>()
                ),
            };
            body = body.child(paragraph(("support", i), text))
        }
        body = body.child(heading("historique", 3, "Historique des J"));
        if data.entries.is_empty() {
            body = body.child(paragraph("sans-j", "Aucune séance enregistrée."))
        }
        let mut timeline = row();
        for (i, e) in data.entries.iter().enumerate() {
            timeline = timeline.child(
                paragraph(
                    ("essai", i),
                    format!(
                        "{}\n{}",
                        labels::short_date(e.attempt.date),
                        labels::attempt(&e.attempt)
                    ),
                )
                .rounded_lg()
                .p_2()
                .bg(c.soft),
            )
        }
        for (i, cycle) in data.cycles.iter().enumerate() {
            if let Some(date) = cycle.due {
                timeline = timeline.child(
                    paragraph(
                        ("prochain", i),
                        format!(
                            "{} · {}",
                            labels::step(cycle.step),
                            labels::short_date(date)
                        ),
                    )
                    .rounded_lg()
                    .p_2()
                    .bg(c.accent)
                    .text_color(c.on_accent),
                )
            }
        }
        body = body.child(timeline);
        if data
            .cycles
            .iter()
            .any(|cycle| cycle.state == CycleState::Archived)
        {
            body = body.child(invite(
                "Cycle terminé. Pour le réactiver, confirme ton choix dans J finis.",
                ("archives", "Voir les J finis"),
                super::super::archives::SECTION.id,
                &self.state,
                c,
            ))
        }
        let id = ch.id.clone();
        body.child(row().child(Button::new(
            "replier",
            "Retour au sommaire",
            c,
            cx.listener(move |this, _: &ClickEvent, w, cx| {
                this.toggle(id.clone(), cx);
                focus_on(&this.back, w, cx)
            }),
        )))
    }
}
