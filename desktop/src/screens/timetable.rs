//! Emploi du temps : les cours du jour ou de la semaine, à part des J. Les deux vues
//! montrent les mêmes jours, composés par le cœur. La saisie est dans `timetable_forms`.
use super::{
    Section, invite, new_course,
    review::{is_deliberate, is_first},
    row, subjects,
    timetable_forms::{MoveForm, SlotForm},
    unreadable,
};
use crate::{
    labels,
    session::{Problem, TimetableBoard},
    state::{AppState, Loaded},
    ui::{
        controls::{
            Button, back_to_top, focus_on, heading, options, panel, paragraph, reveal_on_focus,
            swatch,
        },
        palette::Palette,
    },
};
use chrono::{Days, NaiveDate};
use gpui::{
    AppContext, ClickEvent, Context, Div, Entity, FocusHandle, Role, Stateful, Subscription,
    Window, div, prelude::*, rems,
};
use memora::domain::{
    exam::ExamId,
    timetable::{Change, Day, Entry, ExamMarker, Slot, SlotId, Status, WeekLetter},
};

pub const SECTION: Section = Section {
    id: "ecran-emploi-du-temps",
    title: "Emploi du temps",
    order: 180,
    build: |state, window, cx| cx.new(|cx| Timetable::new(state, window, cx)).into(),
};

pub(super) enum Mode {
    View,
    Slot(SlotForm),
    Move(MoveForm),
    /// Retrait d'un créneau, en attente d'accord. La saisie est gardée pour le refus.
    Delete(SlotForm),
}

pub(super) struct Timetable {
    pub(super) state: Entity<AppState>,
    pub(super) board: Loaded<TimetableBoard>,
    pub(super) mode: Mode,
    week: bool,
    /// Un jour de la période affichée. Absent, elle suit le jour courant.
    date: Option<NaiveDate>,
    /// Contrôle dont le détail est ouvert.
    opened: Option<ExamId>,
    /// Cours qui vient d'être annulé ou rétabli, au jour affiché : le clavier y reste.
    chosen: Option<(NaiveDate, SlotId, NaiveDate)>,
    /// Change avec ce qui attend un accord : un appui commencé avant ne vaut plus.
    pub(super) round: usize,
    /// Ce qui vient de s'afficher : Tab repart de là.
    pub(super) landing: FocusHandle,
    revision: u64,
    _changes: Subscription,
}

impl Timetable {
    fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let changes = cx.observe_in(&state, window, |this, state, _, cx| {
            if this.revision != state.read(cx).revision() {
                this.reload(cx);
            }
            cx.notify();
        });
        let mut timetable = Self {
            board: Err("".into()),
            mode: Mode::View,
            week: true,
            date: None,
            opened: None,
            chosen: None,
            round: 0,
            landing: cx.focus_handle(),
            revision: 0,
            _changes: changes,
            state,
        };
        timetable.reload(cx);
        timetable
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        self.revision = state.revision();
        self.board = state.load_with(|session| session.timetable(self.week, self.date));
        cx.notify();
    }

    fn display(&mut self, week: bool, date: Option<NaiveDate>, cx: &mut Context<Self>) {
        (self.week, self.date, self.chosen) = (week, date, None);
        self.reload(cx);
    }

    /// Jour ou semaine suivante ou précédente.
    fn turn(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Ok(board) = &self.board else { return };
        let date = self.date.unwrap_or(board.school.today);
        let step = Days::new(if self.week { 7 } else { 1 });
        let next = if forward {
            date.checked_add_days(step)
        } else {
            date.checked_sub_days(step)
        };
        if let Some(next) = next {
            self.display(self.week, Some(next), cx);
        }
    }

    /// Change de contenu : le clavier repart du début, loin de tout bouton d'accord.
    pub(super) fn show(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        let typing = matches!(mode, Mode::Slot(_) | Mode::Move(_));
        self.state
            .update(cx, |state, _| state.hold(SECTION.id, typing));
        (self.mode, self.chosen) = (mode, None);
        self.round += 1;
        back_to_top(cx);
        self.landing.focus(window, cx);
        cx.notify();
    }

    pub(super) fn refuse(&mut self, reason: &str, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| state.refuse(reason, cx));
    }

    /// Écrit, confirme et revient à l'emploi du temps. Un créneau modifié ou retiré
    /// ailleurs y revient aussi, avec ce qui est enregistré.
    pub(super) fn apply(
        &mut self,
        done: impl Into<String>,
        action: impl FnOnce(&mut crate::session::Session) -> Result<(), Problem>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let result = self.state.update(cx, |state, cx| {
            let result = state.run(cx, action);
            if result.is_ok() {
                state.announce(done.into(), None, cx);
            }
            result
        });
        match result {
            Ok(()) | Err(Problem::Conflict | Problem::NotFound) => {
                self.show(Mode::View, window, cx);
            }
            Err(_) => {}
        }
    }

    pub(super) fn slot(&self, id: &SlotId) -> Option<Slot> {
        let board = self.board.as_ref().ok()?;
        board.slots.iter().find(|slot| slot.id == *id).cloned()
    }

    fn set_week(&mut self, letter: Option<WeekLetter>, cx: &mut Context<Self>) {
        let Ok(board) = &self.board else { return };
        let date = self.date.unwrap_or(board.school.today);
        let done = match letter {
            Some(_) => "Lettre de la semaine enregistrée.",
            None => "Repère retiré.",
        };
        self.state.update(cx, |state, cx| {
            if state
                .run(cx, |session| session.set_week(date, letter))
                .is_ok()
            {
                state.announce(done.into(), None, cx);
            }
        });
    }

    /// Annule le cours d'une date, ou le rétablit, sans quitter sa place dans la page.
    fn toggle_lesson(
        &mut self,
        (date, id, occurrence): (NaiveDate, &SlotId, NaiveDate),
        cancel: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(slot) = self.slot(id) else { return };
        let done = match cancel {
            // Un cours déplacé s'annule à sa date prévue : il quitte le jour affiché.
            true if date != occurrence => format!(
                "Cours annulé. Il est noté à sa date prévue, {}.",
                labels::long_date(occurrence)
            ),
            true => "Cours annulé.".into(),
            false => "Cours rétabli.".into(),
        };
        let result = self.state.update(cx, |state, cx| {
            let result = state.run(cx, |session| {
                if cancel {
                    let change = Change::Cancelled;
                    session.change_lesson(&slot.id, slot.version, occurrence, change)
                } else {
                    session.restore_lesson(&slot.id, slot.version, occurrence)
                }
            });
            if result.is_ok() {
                state.announce(done, None, cx);
            }
            result
        });
        if result.is_ok() {
            self.chosen = Some((date, slot.id, occurrence));
            focus_on(&self.landing, window, cx);
            cx.notify();
        }
    }

    /// Le cours choisi est-il encore affiché ?
    fn shows_chosen(&self) -> bool {
        let (Some((date, slot, occurrence)), Ok(board)) = (&self.chosen, &self.board) else {
            return false;
        };
        let days = board.days.iter().filter(|day| day.date == *date);
        days.flat_map(|day| &day.entries)
            .any(|e| e.slot == *slot && e.occurrence == *occurrence)
    }

    fn controls(&self, board: &TimetableBoard, colors: Palette, cx: &mut Context<Self>) -> Div {
        let views = [(false, "Jour"), (true, "Semaine")];
        let views = views.into_iter().enumerate().map(|(rank, (week, name))| {
            let show = cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.display(week, this.date, cx);
            });
            Button::new(("vue", rank), name, colors, show).option(self.week == week)
        });
        let views: Vec<_> = views.collect();
        let [before, now, after] = if self.week {
            ["Semaine précédente", "Semaine en cours", "Semaine suivante"]
        } else {
            ["Jour précédent", "Aujourd’hui", "Jour suivant"]
        };
        let back = cx.listener(|this, _: &ClickEvent, _, cx| this.turn(false, cx));
        let reset = cx.listener(|this, _: &ClickEvent, _, cx| this.display(this.week, None, cx));
        let forward = cx.listener(|this, _: &ClickEvent, _, cx| this.turn(true, cx));
        let add = cx.listener(|this, event: &ClickEvent, window, cx| {
            if is_first(event) {
                this.new_slot(None, window, cx);
            }
        });
        let week = board.days.first().and_then(|day| day.week);
        let marked = board.marked;
        let letters = [WeekLetter::A, WeekLetter::B].into_iter().enumerate();
        let letters = letters.map(|(rank, letter)| {
            let choose = cx.listener(move |this, event: &ClickEvent, _, cx| {
                // Une lettre héritée de l'alternance peut recevoir son propre repère.
                if is_first(event) && !(marked && week == Some(letter)) {
                    this.set_week(Some(letter), cx);
                }
            });
            Button::new(
                ("lettre", rank),
                labels::week_letter(letter),
                colors,
                choose,
            )
            .option(week == Some(letter))
        });
        let letters: Vec<_> = letters.collect();
        let unmark = board.marked.then(|| {
            let remove = cx.listener(|this, event: &ClickEvent, _, cx| {
                if is_deliberate(event) {
                    this.set_week(None, cx);
                }
            });
            Button::new("retirer-repere", "Retirer ce repère", colors, remove)
        });
        let explained = match week {
            Some(_) => "La lettre alterne ensuite chaque semaine, vacances comprises.",
            None => "Aucune lettre : les cours d’une semaine sur deux n’apparaissent pas.",
        };
        panel(colors)
            .child(
                row()
                    .items_end()
                    .justify_between()
                    .gap_3()
                    .child(options("vues", "Afficher", colors, views))
                    .child(
                        row()
                            .min_w_0()
                            .child(Button::new("avant", before, colors, back))
                            .child(Button::new("maintenant", now, colors, reset))
                            .child(Button::new("apres", after, colors, forward)),
                    ),
            )
            .child(div().child(options("lettres", "Cette semaine est une", colors, letters)))
            .child(paragraph("alternance", explained).text_color(colors.muted))
            .child(
                row()
                    .children(unmark)
                    .child(Button::new("ajouter-cours", "Ajouter un cours", colors, add).primary()),
            )
    }

    fn toggle(
        entry: &Entry,
        date: NaiveDate,
        cancel: bool,
        cx: &mut Context<Self>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static {
        let (id, occurrence) = (entry.slot.clone(), entry.occurrence);
        cx.listener(move |this, event: &ClickEvent, window, cx| {
            if is_deliberate(event) {
                this.toggle_lesson((date, &id, occurrence), cancel, window, cx);
            }
        })
    }

    fn entry(
        &self,
        entry: &Entry,
        date: NaiveDate,
        (rank, name): (usize, &str),
        colors: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let text = labels::lesson(entry, date);
        let off = matches!(entry.status, Status::Cancelled | Status::MovedAway { .. });
        let key = format!("{}-{}", entry.slot.as_str(), entry.occurrence);
        let mut actions = Vec::new();
        if matches!(entry.status, Status::Planned | Status::Moved { .. }) {
            let cancel = Self::toggle(entry, date, true, cx);
            actions.push(
                Button::new(format!("annuler-{key}"), "Annuler ce cours", colors, cancel)
                    .quiet()
                    .spoken(format!("Annuler ce cours : {name}")),
            );
            let id = entry.slot.clone();
            let entry = entry.clone();
            let shift = cx.listener(move |this, event: &ClickEvent, window, cx| {
                if is_first(event)
                    && let Some(slot) = this.slot(&id)
                {
                    this.move_lesson(slot, &entry, date, window, cx);
                }
            });
            actions.push(
                Button::new(
                    format!("deplacer-{key}"),
                    "Déplacer ce cours",
                    colors,
                    shift,
                )
                .quiet()
                .spoken(format!("Déplacer ce cours : {name}")),
            );
        }
        if !matches!(entry.status, Status::Planned) {
            let restore = Self::toggle(entry, date, false, cx);
            actions.push(
                Button::new(format!("retablir-{key}"), "Rétablir", colors, restore)
                    .quiet()
                    .spoken(format!("Rétablir : {name}")),
            );
        }
        let id = entry.slot.clone();
        let edit = cx.listener(move |this, event: &ClickEvent, window, cx| {
            if is_first(event)
                && let Some(slot) = this.slot(&id)
            {
                this.new_slot(Some(slot), window, cx);
            }
        });
        actions.push(
            Button::new(
                format!("modifier-{key}"),
                "Modifier le créneau",
                colors,
                edit,
            )
            .quiet()
            .spoken(format!("Modifier le créneau : {name}")),
        );
        let chosen = self.chosen.as_ref().is_some_and(|(day, slot, occurrence)| {
            *day == date && *slot == entry.slot && *occurrence == entry.occurrence
        });
        div()
            .id(("cours", rank))
            .role(Role::Group)
            .aria_label(text.clone())
            .flex()
            .flex_col()
            .gap_2()
            .gap_1()
            .p_3()
            .rounded(rems(0.75))
            .border_1()
            .border_color(colors.line)
            // Un trait discontinu et « Annulé » ou « Reporté » en toutes lettres.
            .when(off, |el| el.border_color(colors.border).border_dashed())
            .child(
                row()
                    .flex_nowrap()
                    .child(swatch(entry.color, colors))
                    .child(
                        paragraph("texte", text)
                            .min_w_0()
                            .when(off, |el| el.text_color(colors.muted)),
                    ),
            )
            .child(row().gap_1().children(actions))
            .when(chosen, |el| {
                el.relative()
                    .track_focus(&self.landing)
                    .focus(|style| style.border_color(colors.focus))
                    .child(reveal_on_focus(self.landing.clone(), window))
            })
    }

    /// Pictogramme d'un contrôle, qui ouvre son détail.
    fn marker(
        &self,
        board: &TimetableBoard,
        marker: &ExamMarker,
        name: &str,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let open = self.opened.as_ref() == Some(&marker.exam);
        let id = marker.exam.clone();
        let toggle = cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.opened = (this.opened.as_ref() != Some(&id)).then(|| id.clone());
            cx.notify();
        });
        let kind = labels::exam_kind(marker.kind);
        let label = format!("◆ {kind} · {}", marker.subject_name);
        let key = format!("controle-{}", marker.exam.as_str());
        let exam = board.school.exams.iter().map(|(exam, _)| exam);
        let detail = exam
            .filter(|exam| open && exam.id == marker.exam)
            .map(|exam| {
                let chapters = board
                    .school
                    .subjects
                    .iter()
                    .flat_map(|(_, chapters)| chapters);
                let chapters: Vec<_> = chapters
                    .filter(|c| exam.details.chapters.contains(&c.id))
                    .map(|c| c.details.title.as_str())
                    .collect();
                let mut lines = vec![
                    labels::exam(exam, &marker.subject_name, &chapters),
                    labels::sentence(&labels::long_date(exam.details.date)),
                ];
                if let Some(teacher) = &exam.details.teacher {
                    lines.push(format!("Enseignant : {teacher}"));
                }
                let marks = labels::exam_marks(&exam.details);
                if !marks.is_empty() {
                    lines.push(marks);
                }
                lines
            });
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                row()
                    .flex_nowrap()
                    .child(swatch(marker.color, colors))
                    .child(
                        Button::new(key, label, colors, toggle).spoken(format!("Détail : {name}")),
                    ),
            )
            .children(
                detail
                    .into_iter()
                    .flatten()
                    .enumerate()
                    .map(|(rank, line)| paragraph(("detail", rank), line)),
            )
    }

    fn day(
        &self,
        board: &TimetableBoard,
        (rank, day): (usize, &Day),
        colors: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let today = board.school.today;
        let mut title = labels::capitalized(&labels::long_date(day.date));
        if day.date == today {
            title += " · aujourd’hui";
        }
        if let Some(letter) = day.week {
            title = format!("{title} · {}", labels::week_letter(letter));
        }
        let date = labels::long_date(day.date);
        let spoken = day.exams.iter().map(|marker| {
            let kind = labels::exam_kind(marker.kind);
            format!("{kind}, {}, {date}", marker.subject_name)
        });
        let spoken = labels::distinct(spoken.collect());
        let markers = day.exams.iter().zip(&spoken);
        let markers: Vec<_> = markers
            .map(|(marker, name)| self.marker(board, marker, name, colors, cx))
            .collect();
        let names = day
            .entries
            .iter()
            .map(|entry| format!("{}, {date} à {}", entry.subject_name, entry.hours.start()));
        let names = labels::distinct(names.collect());
        let entries = day.entries.iter().zip(&names).enumerate();
        let entries: Vec<_> = entries
            .map(|(rank, (entry, name))| {
                self.entry(entry, day.date, (rank, name), colors, window, cx)
            })
            .collect();
        let lessons = !day.lessons().is_empty();
        // Les suggestions viennent des cours du jour.
        let suggest = (day.date == today && lessons).then(|| {
            let state = self.state.clone();
            let go = move |_: &_, _: &mut Window, cx: &mut gpui::App| {
                state.update(cx, |state, cx| state.visit(new_course::SECTION.id, cx));
            };
            row().child(Button::new(
                "vers-suggestions",
                "Saisir les cours d’aujourd’hui",
                colors,
                go,
            ))
        });
        let empty = day.entries.is_empty();
        panel(colors)
            .id(("jour", rank))
            .role(Role::Group)
            .aria_label(title.clone())
            .child(heading("titre-jour", 2, title))
            .children(markers)
            .when(empty, |el| {
                el.child(paragraph("libre", "Aucun cours.").text_color(colors.muted))
            })
            .children(entries)
            .children(suggest)
    }

    /// Retrait d'un créneau : toutes ses semaines partent.
    fn delete(&self, slot: &Slot, colors: Palette, cx: &mut Context<Self>) -> Stateful<Div> {
        let round = self.round;
        let target = self.board.as_ref().ok().and_then(|board| {
            let mut subjects = board.school.subjects.iter();
            let (subject, _) = subjects.find(|(s, _)| s.id == slot.details.subject)?;
            Some(format!(
                "{}, le {} de {} à {}.",
                subject.details.name,
                labels::weekday(slot.details.weekday),
                slot.details.hours.start(),
                slot.details.hours.end()
            ))
        });
        let confirm = {
            let (id, version) = (slot.id.clone(), slot.version);
            cx.listener(move |this, event: &ClickEvent, window, cx| {
                if is_deliberate(event) && this.round == round {
                    let id = id.clone();
                    this.apply(
                        "Créneau retiré.",
                        |session| session.delete_slot(&id, version),
                        window,
                        cx,
                    );
                }
            })
        };
        let back = cx.listener(|this, event: &ClickEvent, window, cx| {
            if is_first(event) {
                this.keep_slot(window, cx);
            }
        });
        div()
            .id("confirmation")
            .role(Role::Group)
            .aria_label("Confirmation")
            .track_focus(&self.landing)
            .flex()
            .flex_col()
            .gap_5()
            .child(heading("titre", 1, "Retirer ce créneau"))
            .children(target.map(|target| paragraph("vise", target)))
            .child(paragraph(
                "effets",
                "Toutes ses semaines partent, passées comprises, avec leurs annulations et \
                 déplacements. Aucun cours à réviser, J ni contrôle ne change. Pour arrêter à \
                 partir d’un jour, donne plutôt un dernier jour au créneau.",
            ))
            .child(
                row()
                    .child(
                        Button::new(("confirmer", round), "Retirer le créneau", colors, confirm)
                            .primary(),
                    )
                    .child(Button::new("renoncer", "Ne rien changer", colors, back)),
            )
    }

    /// Refus du retrait : la saisie revient telle qu'elle était.
    fn keep_slot(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match std::mem::replace(&mut self.mode, Mode::View) {
            Mode::Delete(form) => self.show(Mode::Slot(form), window, cx),
            other => self.mode = other,
        }
    }

    fn view(&self, colors: Palette, window: &Window, cx: &mut Context<Self>) -> Div {
        let page = div()
            .flex()
            .flex_col()
            .gap_5()
            .when(!self.shows_chosen(), |el| el.track_focus(&self.landing))
            .child(heading("titre", 1, SECTION.title));
        let board = match &self.board {
            Ok(board) => board,
            Err(cause) => return page.child(unreadable(cause.clone(), &self.state, colors)),
        };
        if board.school.subjects.is_empty() {
            return page.child(invite(
                "Un cours appartient à une matière. Ajoutes-en une d’abord.",
                ("vers-matieres", "Ajouter une matière"),
                subjects::SECTION.id,
                &self.state,
                colors,
            ));
        }
        let period = match (board.days.first(), board.days.last()) {
            (Some(first), Some(_)) if !self.week => {
                labels::sentence(&labels::long_date(first.date))
            }
            (Some(first), Some(last)) => format!(
                "Semaine du {} au {}",
                labels::long_date(first.date),
                labels::long_date(last.date)
            ),
            _ => String::new(),
        };
        let days = board.days.iter().enumerate();
        let days: Vec<_> = days
            .map(|day| self.day(board, day, colors, window, cx))
            .collect();
        page.child(self.controls(board, colors, cx))
            .child(heading("titre-periode", 2, period))
            .children(days)
    }
}

impl Render for Timetable {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = self.state.read(cx).colors();
        match &self.mode {
            Mode::View => self.view(colors, window, cx),
            Mode::Slot(form) => self.slot_form(form, colors, cx),
            Mode::Move(form) => self.move_form(form, colors, cx),
            Mode::Delete(form) => {
                let slot = form.slot.as_ref();
                div().children(slot.map(|slot| self.delete(slot, colors, cx)))
            }
        }
    }
}
