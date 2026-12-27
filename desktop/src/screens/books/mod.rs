//! Mes cours. La sélection est locale à la vue du profil.
mod art;
mod editor;
mod reading;
use super::{Section, invite, row, subjects, unreadable};
use crate::{
    session::{
        Catalog,
        books::{Cover, Reading, year},
    },
    state::{AppState, Loaded},
    ui::{
        controls::{Button, focus_on, heading, panel, paragraph},
        palette::{Palette, paint},
    },
};
use gpui::{
    ClickEvent, Context, Div, Entity, FocusHandle, Subscription, Task, Window, div, prelude::*,
    rems,
};
use memora::domain::{
    course::{Chapter, ChapterId},
    cycle::Cycle,
    subject::{Subject, SubjectId},
};
use std::collections::{BTreeSet, HashMap};

pub const SECTION: Section = Section {
    id: "ecran-bibliotheque",
    title: "Bibliothèque",
    order: 920,
    build: |state, _, cx| cx.new(|cx| Books::new(state, cx)).into(),
};

struct Shelf {
    catalog: Catalog,
    summaries: HashMap<ChapterId, (chrono::NaiveDate, Vec<Cycle>)>,
    years: BTreeSet<i32>,
    covers: Vec<Cover>,
    selected: i32,
}
fn load(state: &AppState, selected: Option<i32>) -> Loaded<Shelf> {
    state.load_with(|s| {
        let mut catalog = s.catalog()?;
        let mut summaries = HashMap::new();
        let current = year(s.today()?);
        let selected = selected.unwrap_or(current);
        let mut years = BTreeSet::from([current, selected]);
        let mut covers = Vec::new();
        for (i, (subject, chapters)) in catalog.iter_mut().enumerate() {
            for (chapter, courses) in chapters.iter_mut() {
                let mut dates = Vec::new();
                let mut cycles = Vec::new();
                for cycle in s.chapter_cycles(chapter)? {
                    dates.push(cycle.start);
                    if year(cycle.start) == selected {
                        cycles.push(cycle)
                    }
                }
                dates.extend(courses.iter().map(|c| c.details.date));
                if dates.is_empty()
                    && let Some(t) = chrono::DateTime::from_timestamp(chapter.created_utc, 0)
                {
                    dates.push(t.date_naive())
                }
                years.extend(dates.iter().copied().map(year));
                courses.retain(|c| year(c.details.date) == selected);
                if let Some(first) = dates.into_iter().filter(|d| year(*d) == selected).min() {
                    for course in courses.iter() {
                        cycles.extend(s.course_cycles(course)?)
                    }
                    summaries.insert(chapter.id.clone(), (first, cycles));
                }
            }
            chapters.retain(|(ch, _)| summaries.contains_key(&ch.id));
            chapters.sort_by_key(|(ch, _)| summaries[&ch.id].0);
            covers.push(
                s.cover(&subject.id, selected)
                    .ok()
                    .flatten()
                    .filter(|d| d.motif < art::DESIGNS.len())
                    .unwrap_or_else(|| art::default_cover(subject, i)),
            );
        }
        Ok(Shelf {
            catalog,
            summaries,
            years,
            covers,
            selected,
        })
    })
}

struct Books {
    tint: Entity<crate::ui::text_field::TextField>,
    state: Entity<AppState>,
    shelf: Loaded<Shelf>,
    subject: Option<SubjectId>,
    expanded: Option<(ChapterId, Loaded<Reading>)>,
    editing: Option<(usize, Cover)>,
    pending: Option<Task<()>>,
    error: Option<String>,
    back: FocusHandle,
    opener: FocusHandle,
    last: Option<usize>,
    revision: u64,
    _changes: Subscription,
}
impl Books {
    fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let changes = cx.observe(&state, |_, _, cx| cx.notify());
        Self {
            tint: cx.new(|cx| {
                crate::ui::text_field::TextField::new("Couleur personnalisée (#RRGGBB)", "", cx)
            }),
            shelf: load(state.read(cx), None),
            revision: state.read(cx).revision(),
            state,
            subject: None,
            expanded: None,
            editing: None,
            pending: None,
            error: None,
            last: None,
            back: cx.focus_handle().tab_stop(true),
            opener: cx.focus_handle().tab_stop(true),
            _changes: changes,
        }
    }
    fn edit_button(&self, i: usize, s: &Subject, c: Palette, cx: &Context<Self>) -> Button {
        Button::new(
            ("peindre", i),
            "Couverture",
            c,
            cx.listener(move |this, _: &ClickEvent, w, cx| {
                if let Ok(shelf) = &this.shelf {
                    this.tint.update(cx, |field, cx| {
                        field.set_text(&shelf.covers[i].tint.to_string(), cx)
                    });
                    this.editing = Some((i, shelf.covers[i].clone()));
                    this.last = Some(i);
                    focus_on(&this.back, w, cx);
                    cx.notify()
                }
            }),
        )
        .spoken(format!("Personnaliser {}", s.details.name))
        .quiet()
    }
    fn grid(&self, shelf: &Shelf, c: Palette, window: &Window, cx: &Context<Self>) -> Div {
        let count: usize = shelf.catalog.iter().map(|(_, list)| list.len()).sum();
        let mut page = div().flex().flex_col().gap_5().child(
            paragraph(
                "total",
                format!(
                    "{} matière{} · {}",
                    shelf.catalog.len(),
                    if shelf.catalog.len() == 1 { "" } else { "s" },
                    total(count)
                ),
            )
            .text_color(c.muted),
        );
        if shelf.catalog.is_empty() {
            return page.child(invite(
                "Ajoute une matière pour créer ton premier livre.",
                ("matieres", "Ajouter une matière"),
                subjects::SECTION.id,
                &self.state,
                c,
            ));
        }
        // Laisser une marge à l'arrondi des tiers avant le retour à la ligne.
        // Le minimum en rem permet de descendre à une colonne au zoom.
        let fraction = if window.viewport_size().width > gpui::px(1120.) {
            0.33
        } else {
            0.49
        };
        let mut grid = div().flex().flex_wrap().gap_y_6();
        for (i, (s, list)) in shelf.catalog.iter().enumerate() {
            let id = s.id.clone();
            let mut open = Button::new(
                ("livre", i),
                "",
                c,
                cx.listener(move |this, _: &ClickEvent, w, cx| {
                    this.subject = Some(id.clone());
                    this.last = Some(i);
                    focus_on(&this.back, w, cx);
                    cx.notify()
                }),
            )
            .spoken(format!("Ouvrir {}", s.details.name))
            .quiet()
            .before(art::binder(s, i, &shelf.covers[i]));
            if self.last == Some(i) {
                open = open.tracked(&self.opener)
            }
            grid = grid.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .debug_selector(move || format!("livre-{i}"))
                    .w(gpui::relative(fraction))
                    .min_w(rems(13.))
                    .max_w_full()
                    .when(window.viewport_size().width < gpui::px(600.), |el| {
                        el.flex_grow(1.)
                    })
                    .px_2()
                    .child(open)
                    .child(
                        row()
                            .justify_between()
                            .px_2()
                            .child(
                                paragraph(("compte", i), total(list.len()))
                                    .text_sm()
                                    .text_color(c.muted),
                            )
                            .child(self.edit_button(i, s, c, cx)),
                    ),
            );
        }
        page = page.child(grid);
        page
    }
    fn toggle(&mut self, chapter: ChapterId, cx: &mut Context<Self>) {
        if self.expanded.as_ref().is_some_and(|(id, _)| id == &chapter) {
            self.expanded = None
        } else if let Ok(shelf) = &self.shelf
            && let Some((ch, courses)) = shelf
                .catalog
                .iter()
                .flat_map(|(_, list)| list)
                .find(|(ch, _)| ch.id == chapter)
        {
            let details = self.state.read(cx).load_with(|s| {
                s.reading(ch, courses, shelf.selected, &shelf.summaries[&chapter].1)
            });
            self.expanded = Some((chapter, details))
        }
        cx.notify()
    }
}
fn total(n: usize) -> String {
    format!("{n} chapitre{}", if n == 1 { "" } else { "s" })
}
impl Render for Books {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Une rubrique masquée n'a pas à relire le catalogue à chaque saisie.
        let state = self.state.read(cx);
        let c = state.colors();
        if self.revision != state.revision() {
            self.revision = state.revision();
            self.shelf = load(state, self.shelf.as_ref().ok().map(|s| s.selected));
            self.expanded = None;
            self.cancel_edit();
        }
        let mut page = div().flex().flex_col().gap_5();
        let shelf = match &self.shelf {
            Ok(s) => s,
            Err(e) => return page.child(unreadable(e.clone(), &self.state, c)),
        };
        if let Some((i, d)) = &self.editing {
            self.tint.update(cx, |field, cx| field.set_colors(c, cx));
            return page.child(self.editor(*i, d, shelf, c, cx));
        }
        let book = shelf
            .catalog
            .iter()
            .enumerate()
            .find(|(_, (s, _))| Some(&s.id) == self.subject.as_ref());
        if book.is_some() {
            page = page.child(
                row().child(
                    Button::new(
                        "retour-livres",
                        "← Mes cours",
                        c,
                        cx.listener(|this, _: &ClickEvent, w, cx| {
                            this.subject = None;
                            this.expanded = None;
                            focus_on(&this.opener, w, cx);
                            cx.notify()
                        }),
                    )
                    .tracked(&self.back),
                ),
            )
        }
        if book.is_none() {
            page = page.child(paragraph("fil", SECTION.title).text_color(c.muted))
        }
        let title = book.map_or("Mes cours", |(_, (s, _))| s.details.name.as_str());
        let mut header = row().justify_between().child(
            row()
                .when_some(book, |el, (i, _)| {
                    el.child(crate::ui::drawing::colored(
                        art::DESIGNS[shelf.covers[i].motif].1,
                        2.,
                    ))
                })
                .child(heading("titre", 1, title.to_owned())),
        );
        let mut years = row();
        for (rank, &y) in shelf.years.iter().rev().enumerate() {
            years = years.child(
                Button::new(
                    ("annee", rank),
                    format!("{y} – {}", y + 1),
                    c,
                    cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.shelf = load(this.state.read(cx), Some(y));
                        this.expanded = None;
                        cx.notify()
                    }),
                )
                .option(y == shelf.selected),
            )
        }
        header = header.child(years);
        if let Some((i, (s, list))) = book {
            page = page
                .child(header.child(self.edit_button(i, s, c, cx).primary()))
                .child(heading(
                    "sommaire",
                    2,
                    format!("Sommaire · {} – {}", shelf.selected, shelf.selected + 1),
                ));
            let mut empty = true;
            for (rank, (chapter, _)) in list.iter().enumerate() {
                empty = false;
                let id = chapter.id.clone();
                let opened = self.expanded.as_ref().filter(|(key, _)| key == &id);
                let (date, cycles) = &shelf.summaries[&chapter.id];
                let status = cycles
                    .iter()
                    .filter(|c| c.due.is_some())
                    .min_by_key(|c| c.due)
                    .map(|c| crate::labels::step(c.step))
                    .unwrap_or_else(|| {
                        if cycles.is_empty() {
                            "Sans J".into()
                        } else {
                            "Terminé".into()
                        }
                    });
                let title = format!("{:02}   {}", rank + 1, chapter.details.title);
                let detail = format!(
                    "{}    {status}    {}",
                    crate::labels::short_date(*date),
                    if opened.is_some() { "▴" } else { "▾" }
                );
                let mut sheet = panel(c).child(
                    Button::new(
                        ("chapitre", rank),
                        format!("{title} · {detail}"),
                        c,
                        cx.listener(move |this, _: &ClickEvent, _, cx| this.toggle(id.clone(), cx)),
                    )
                    .lines(title, detail)
                    .quiet(),
                );
                if let Some((_, data)) = opened {
                    sheet = match data {
                        Ok(data) => sheet.child(self.details(chapter, data, c, cx)),
                        Err(e) => sheet.child(unreadable(e.clone(), &self.state, c)),
                    };
                }
                page = page.child(sheet)
            }
            if empty {
                page = page.child(paragraph(
                    "vide",
                    "Aucun chapitre pour cette année scolaire.",
                ))
            }
            page
        } else {
            page.child(header).child(self.grid(shelf, c, window, cx))
        }
    }
}
