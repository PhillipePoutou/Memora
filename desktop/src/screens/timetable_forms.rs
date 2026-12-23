//! Saisie d'un créneau et déplacement d'un seul cours. Le cœur vérifie tout.
use super::{
    FORM, Submit,
    review::is_first,
    row,
    timetable::{Mode, Timetable},
};
use crate::{
    draft, labels,
    ui::{
        controls::{Button, heading, options, panel, paragraph},
        palette::Palette,
        text_field::TextField,
    },
};
use chrono::{Datelike, NaiveDate};
use gpui::{AppContext, ClickEvent, Context, Div, Entity, Window, div, prelude::*};
use memora::domain::{
    subject::SubjectId,
    timetable::{
        Change, ClockTime, Entry, Hours, Rhythm, Slot, SlotDetails, WeekLetter, Weekday, monday_of,
    },
};

const DAYS: [Weekday; 7] = [
    Weekday::Mon,
    Weekday::Tue,
    Weekday::Wed,
    Weekday::Thu,
    Weekday::Fri,
    Weekday::Sat,
    Weekday::Sun,
];

const RHYTHMS: [(Rhythm, &str); 3] = [
    (Rhythm::Weekly, "Chaque semaine"),
    (Rhythm::Alternate(WeekLetter::A), "Semaines A"),
    (Rhythm::Alternate(WeekLetter::B), "Semaines B"),
];

pub(super) struct SlotForm {
    /// Le créneau corrigé, tel qu'il était à l'ouverture. Absent d'un nouveau.
    pub(super) slot: Option<Slot>,
    subject: Option<SubjectId>,
    weekday: Weekday,
    rhythm: Rhythm,
    start: Entity<TextField>,
    end: Entity<TextField>,
    first: Entity<TextField>,
    last: Entity<TextField>,
    place: Entity<TextField>,
}

pub(super) struct MoveForm {
    slot: Slot,
    occurrence: NaiveDate,
    subject: String,
    date: Entity<TextField>,
    start: Entity<TextField>,
    end: Entity<TextField>,
    place: Entity<TextField>,
}

fn field(label: &'static str, text: &str, cx: &mut Context<Timetable>) -> Entity<TextField> {
    cx.new(|cx| TextField::new(label, text, cx))
}

fn hours(start: &str, end: &str) -> Result<Hours, String> {
    let read = |text: &str, which: &str| -> Result<ClockTime, String> {
        draft::clock(text)
            .ok_or_else(|| format!("l’heure de {which} s’écrit HH:MM, par exemple 08:30"))
    };
    Hours::new(read(start, "début")?, read(end, "fin")?).map_err(|e| e.to_string())
}

fn day(text: &str, what: &str) -> Result<NaiveDate, String> {
    draft::date(text).ok_or_else(|| format!("{what} s’écrit JJ/MM/AAAA, par exemple 05/01/2027"))
}

impl Timetable {
    pub(super) fn new_slot(
        &mut self,
        slot: Option<Slot>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Ok(board) = &self.board else { return };
        let today = board.school.today;
        let details = slot.as_ref().map(|slot| slot.details.clone());
        let details = details.as_ref();
        let text = |read: fn(&SlotDetails) -> Option<String>| details.and_then(read);
        let start = text(|d| Some(d.hours.start().to_string())).unwrap_or_default();
        let end = text(|d| Some(d.hours.end().to_string())).unwrap_or_default();
        let first = details.map_or_else(|| monday_of(today), |d| d.first);
        let last = text(|d| d.last.map(labels::short_date)).unwrap_or_default();
        let place = text(|d| d.place.clone()).unwrap_or_default();
        let form = SlotForm {
            subject: details.map(|d| d.subject.clone()),
            weekday: details.map_or(today.weekday(), |d| d.weekday),
            rhythm: details.map_or(Rhythm::Weekly, |d| d.rhythm),
            start: field("Début (HH:MM)", &start, cx),
            end: field("Fin (HH:MM)", &end, cx),
            first: field("Premier jour (JJ/MM/AAAA)", &labels::short_date(first), cx),
            last: field("Dernier jour (JJ/MM/AAAA, facultatif)", &last, cx),
            place: field("Lieu (facultatif)", &place, cx),
            slot,
        };
        self.show(Mode::Slot(form), window, cx);
    }

    pub(super) fn move_lesson(
        &mut self,
        slot: Slot,
        entry: &Entry,
        date: NaiveDate,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Déjà déplacé, le cours se saisit depuis ce qui est affiché.
        let place = entry.place.clone().unwrap_or_default();
        let form = MoveForm {
            occurrence: entry.occurrence,
            subject: entry.subject_name.clone(),
            date: field("Nouveau jour (JJ/MM/AAAA)", &labels::short_date(date), cx),
            start: field("Début (HH:MM)", &entry.hours.start().to_string(), cx),
            end: field("Fin (HH:MM)", &entry.hours.end().to_string(), cx),
            place: field("Lieu (facultatif)", &place, cx),
            slot,
        };
        self.show(Mode::Move(form), window, cx);
    }

    fn slot_details(&self, form: &SlotForm, cx: &Context<Self>) -> Result<SlotDetails, String> {
        let text = |field: &Entity<TextField>| field.read(cx).text().trim().to_owned();
        let subject = form.subject.clone().ok_or("la matière n’est pas choisie")?;
        let hours = hours(&text(&form.start), &text(&form.end))?;
        let first = day(&text(&form.first), "le premier jour")?;
        let last = text(&form.last);
        let last = match last.as_str() {
            "" => None,
            last => Some(day(last, "le dernier jour")?),
        };
        let mut details = SlotDetails::new(subject, form.weekday, hours, first);
        details.rhythm = form.rhythm;
        details.last = last;
        details.place = Some(text(&form.place)).filter(|p| !p.is_empty());
        Ok(details)
    }

    fn submit_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match &self.mode {
            Mode::Slot(form) => {
                let details = match self.slot_details(form, cx) {
                    Ok(details) => details,
                    Err(reason) => return self.refuse(&reason, cx),
                };
                let existing = form.slot.as_ref().map(|s| (s.id.clone(), s.version));
                let done = match existing {
                    Some(_) => "Créneau modifié.",
                    None => "Créneau ajouté.",
                };
                self.apply(
                    done,
                    |session| {
                        let existing = existing.as_ref().map(|(id, v)| (id, *v));
                        session.save_slot(existing, details).map(drop)
                    },
                    window,
                    cx,
                );
            }
            Mode::Move(form) => {
                let text = |field: &Entity<TextField>| field.read(cx).text().trim().to_owned();
                let read = day(&text(&form.date), "le nouveau jour")
                    .and_then(|date| Ok((date, hours(&text(&form.start), &text(&form.end))?)));
                let (date, hours) = match read {
                    Ok(read) => read,
                    Err(reason) => return self.refuse(&reason, cx),
                };
                // Le lieu habituel n'est pas recopié : il suit le créneau.
                let place = Some(text(&form.place))
                    .filter(|p| !p.is_empty() && Some(p) != form.slot.details.place.as_ref());
                let (id, version) = (form.slot.id.clone(), form.slot.version);
                let occurrence = form.occurrence;
                let change = Change::Moved { date, hours, place };
                self.apply(
                    "Cours déplacé.",
                    |session| session.change_lesson(&id, version, occurrence, change),
                    window,
                    cx,
                );
            }
            Mode::View | Mode::Delete(_) => {}
        }
    }

    fn ask_removal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match std::mem::replace(&mut self.mode, Mode::View) {
            Mode::Slot(form) => self.show(Mode::Delete(form), window, cx),
            other => self.mode = other,
        }
    }

    /// Enregistrer et revenir, sous les champs.
    fn actions(&self, label: &'static str, colors: Palette, cx: &mut Context<Self>) -> Div {
        let submit = cx.listener(|this, event: &ClickEvent, window, cx| {
            if is_first(event) {
                this.submit_form(window, cx);
            }
        });
        let back = cx.listener(|this, event: &ClickEvent, window, cx| {
            if is_first(event) {
                this.show(Mode::View, window, cx);
            }
        });
        row()
            .child(Button::new("enregistrer", label, colors, submit).primary())
            .child(Button::new(
                "revenir",
                "Revenir sans enregistrer",
                colors,
                back,
            ))
    }

    fn page(&self, title: &'static str, fields: Div) -> Div {
        div()
            .flex()
            .flex_col()
            .gap_5()
            .track_focus(&self.landing)
            .child(heading("titre", 1, title))
            .child(fields)
    }

    pub(super) fn slot_form(
        &self,
        form: &SlotForm,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        for field in [&form.start, &form.end, &form.first, &form.last, &form.place] {
            field.update(cx, |field, cx| field.set_colors(colors, cx));
        }
        let subjects = self.board.as_ref().map(|b| b.school.subjects.as_slice());
        let subjects = subjects.unwrap_or_default().iter().enumerate();
        let subjects: Vec<_> = subjects
            .map(|(rank, (subject, _))| {
                let id = subject.id.clone();
                let choose = cx.listener(move |this, _: &ClickEvent, _, cx| {
                    if let Mode::Slot(form) = &mut this.mode {
                        form.subject = Some(id.clone());
                        cx.notify();
                    }
                });
                let name = subject.details.name.clone();
                Button::new(("matiere", rank), name, colors, choose)
                    .option(form.subject.as_ref() == Some(&subject.id))
                    .swatch(subject.details.color)
            })
            .collect();
        let days = DAYS.into_iter().enumerate();
        let days: Vec<_> = days
            .map(|(rank, weekday)| {
                let choose = cx.listener(move |this, _: &ClickEvent, _, cx| {
                    if let Mode::Slot(form) = &mut this.mode {
                        form.weekday = weekday;
                        cx.notify();
                    }
                });
                let name = labels::capitalized(labels::weekday(weekday));
                Button::new(("jour-semaine", rank), name, colors, choose)
                    .option(form.weekday == weekday)
            })
            .collect();
        let rhythms = RHYTHMS.into_iter().enumerate();
        let rhythms: Vec<_> = rhythms
            .map(|(rank, (rhythm, name))| {
                let choose = cx.listener(move |this, _: &ClickEvent, _, cx| {
                    if let Mode::Slot(form) = &mut this.mode {
                        form.rhythm = rhythm;
                        cx.notify();
                    }
                });
                Button::new(("rythme", rank), name, colors, choose).option(form.rhythm == rhythm)
            })
            .collect();
        let (title, label) = match form.slot {
            Some(_) => ("Modifier le créneau", "Enregistrer le créneau"),
            None => ("Nouveau cours à l’emploi du temps", "Ajouter ce créneau"),
        };
        let remove = form.slot.is_some().then(|| {
            let remove = cx.listener(|this, event: &ClickEvent, window, cx| {
                if is_first(event) {
                    this.ask_removal(window, cx);
                }
            });
            row().child(Button::new(
                "retirer",
                "Retirer ce créneau…",
                colors,
                remove,
            ))
        });
        let fields = panel(colors)
            .key_context(FORM)
            .on_action(cx.listener(|this, _: &Submit, window, cx| this.submit_form(window, cx)))
            .when(form.slot.is_some(), |el| {
                el.child(paragraph(
                    "portee",
                    "La modification vaut pour toutes les semaines, passées comprises.",
                ))
            })
            .child(div().child(options("matieres", "Matière", colors, subjects)))
            .child(div().child(options("jours", "Jour", colors, days)))
            .child(form.start.clone())
            .child(form.end.clone())
            .child(div().child(options("rythmes", "Rythme", colors, rhythms)))
            .child(form.first.clone())
            .child(form.last.clone())
            .child(form.place.clone())
            .child(self.actions(label, colors, cx))
            .children(remove);
        self.page(title, fields)
    }

    pub(super) fn move_form(
        &self,
        form: &MoveForm,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        for field in [&form.date, &form.start, &form.end, &form.place] {
            field.update(cx, |field, cx| field.set_colors(colors, cx));
        }
        let target = format!(
            "{}, prévu le {}. Seule cette date change.",
            form.subject,
            labels::long_date(form.occurrence)
        );
        let fields = panel(colors)
            .key_context(FORM)
            .on_action(cx.listener(|this, _: &Submit, window, cx| this.submit_form(window, cx)))
            .child(paragraph("vise", target))
            .child(form.date.clone())
            .child(form.start.clone())
            .child(form.end.clone())
            .child(form.place.clone())
            .child(self.actions("Déplacer le cours", colors, cx));
        self.page("Déplacer un cours", fields)
    }
}
