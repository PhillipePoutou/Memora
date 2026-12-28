//! Lecture chronologique de la semaine du profil actif.
use super::{Section, unreadable};
use crate::{
    labels,
    state::{AppState, Loaded},
    ui::controls::{heading, panel, paragraph},
};
use gpui::{Context, Entity, Render, Subscription, Window, div, prelude::*};
use memora::domain::timetable::{Day, Entry, Status};

pub const SECTION: Section = Section {
    id: "ecran-agenda",
    title: "Agenda",
    order: 800,
    build: |state, _, cx| {
        cx.new(|cx| {
            let changes = cx.observe(&state, |this: &mut Week, state, cx| {
                let state = state.read(cx);
                if this.revision != state.revision() {
                    this.days = read(state);
                    this.revision = state.revision();
                }
                cx.notify();
            });
            Week {
                days: read(state.read(cx)),
                revision: state.read(cx).revision(),
                state,
                _changes: changes,
            }
        })
        .into()
    },
};

struct Week {
    state: Entity<AppState>,
    days: Loaded<Vec<Day>>,
    revision: u64,
    _changes: Subscription,
}

fn read(state: &AppState) -> Loaded<Vec<Day>> {
    state.load_with(|session| Ok(session.timetable(true, None)?.days))
}

impl Render for Week {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = self.state.read(cx).colors();
        let page = div()
            .flex()
            .flex_col()
            .gap_4()
            .child(heading("titre", 1, SECTION.title))
            .child(paragraph("semaine", "Cette semaine"));
        let days = match &self.days {
            Ok(days) => days,
            Err(error) => return page.child(unreadable(error.clone(), &self.state, colors)),
        };
        page.children(days.iter().enumerate().map(|(index, day)| {
            let mut events = day
                .exams
                .iter()
                .map(|exam| format!("{} · {}", labels::exam_kind(exam.kind), exam.subject_name))
                .collect::<Vec<_>>();
            events.extend(lessons(day).map(lesson_label));
            if events.is_empty() {
                events.push("Aucun cours ni évaluation.".into());
            }
            div().id(("jour", index)).child(
                panel(colors)
                    .child(heading(
                        "date",
                        2,
                        labels::sentence(&labels::long_date(day.date)),
                    ))
                    .children(
                        events
                            .into_iter()
                            .enumerate()
                            .map(|(i, text)| paragraph(("ligne", i), text)),
                    ),
            )
        }))
    }
}

/// Une occurrence par créneau maintenu, même si la matière revient dans la journée.
pub(super) fn lessons(day: &Day) -> impl Iterator<Item = &Entry> {
    day.entries
        .iter()
        .filter(|entry| matches!(entry.status, Status::Planned | Status::Moved { .. }))
}

pub(super) fn lesson_label(entry: &Entry) -> String {
    format!(
        "{} – {} · {}",
        entry.hours.start(),
        entry.hours.end(),
        entry.subject_name
    )
}
