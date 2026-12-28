//! Aujourd'hui : les bulles des J à faire autour du centre, la progression du jour, les J
//! déjà faits et les prochains.
use super::{
    Section, invite, invite_with, new_course,
    review::{ReviewView, is_deliberate, is_first},
    row,
    scene::{self, Bubble, Flight},
    subjects, unreadable,
};
use crate::{
    labels, orbit,
    session::{Agenda, DayPreparation},
    state::{AppState, Landing, Loaded},
    ui::{
        controls::{
            Button, Placed, SMALL, back_to_top, focus_on, heading, named_icon, panel, paragraph,
            tag, tile,
        },
        mascot::{Mascot, Played},
        palette::Palette,
    },
    window::page_size,
};
use chrono::NaiveDate;
use gpui::{
    AnyElement, App, AppContext, ClickEvent, Context, Div, Entity, FocusHandle, Role, SharedString,
    Stateful, Subscription, Task, Window, div, prelude::*, relative, rems,
};
use memora::domain::{
    color::Color,
    course::ChapterId,
    group::Group,
    mascot::Situation,
    planning::{Day, Entry, Mark},
    preferences::CardSize,
    preparation::PreparationId,
    subject::IconId,
    timetable::Entry as Lesson,
    today::{Surface, visible_capacity},
};

pub const SECTION: Section = Section {
    id: "ecran-aujourdhui",
    title: "Aujourd’hui",
    order: 100,
    build: |state, _, cx| cx.new(|cx| Today::new(state, cx)).into(),
};

/// Prochains J affichés, tous jours confondus.
const AHEAD: usize = 10;

struct Today {
    brain: scene::Brain,
    state: Entity<AppState>,
    agenda: Loaded<Agenda>,
    lessons: Loaded<Vec<Lesson>>,
    history: bool,
    progress: FocusHandle,
    close: FocusHandle,
    revision: u64,
    returns: u64,
    /// Séance affichée à la place des bulles.
    review: Option<(Entity<ReviewView>, Subscription)>,
    /// Chapitre de chaque place autour du centre : un J terminé laisse la sienne au suivant.
    places: Vec<Option<ChapterId>>,
    /// J terminé qui rejoint le centre. Déjà enregistré : l'interrompre ne change rien.
    arrival: Option<Arrival>,
    arrivals: usize,
    /// Le dernier J du jour vient d'être terminé ici.
    ended: bool,
    /// Mouvement de la mascotte dans le pied de la scène.
    played: Entity<Played>,
    /// « Commencer », où le clavier revient après une séance.
    start: FocusHandle,
    _changes: Subscription,
}

struct Arrival {
    place: usize,
    chapter: ChapterId,
    color: Color,
    before: f32,
    _landing: Task<()>,
}

fn read(state: &AppState) -> Loaded<Agenda> {
    state.load_with(|session| session.agenda())
}

/// J à faire de ces bulles : un chapitre peut en réunir plusieurs.
fn count(groups: &[Group]) -> usize {
    groups.iter().map(Group::cycles).sum()
}

/// Part de la journée faite, nulle pour un jour sans J.
fn share(done: usize, total: usize) -> f32 {
    if total == 0 {
        0.
    } else {
        done as f32 / total as f32
    }
}

fn lessons(state: &AppState) -> Loaded<Vec<Lesson>> {
    state.load_with(|session| {
        let board = session.timetable(false, None)?;
        Ok(board
            .days
            .iter()
            .flat_map(super::agenda::lessons)
            .cloned()
            .collect())
    })
}

impl Today {
    fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let changes = cx.observe(&state, |this, state, cx| {
            let state = state.read(cx);
            if this.revision != state.revision() {
                this.revision = state.revision();
                let before = this.agenda.as_ref().ok().map(|agenda| agenda.today);
                this.agenda = read(state);
                this.lessons = lessons(state);
                if this
                    .agenda
                    .as_ref()
                    .ok()
                    .is_none_or(|a| Some(a.today) != before || a.done.is_empty())
                {
                    this.history = false;
                }
                let agenda = this.agenda.as_ref().ok();
                let today = agenda.map(|agenda| agenda.today);
                if today != before || agenda.is_some_and(|agenda| !agenda.groups.is_empty()) {
                    this.ended = false;
                    this.brain.settle();
                }
                let back = this.returns != state.returns();
                // Pendant une sauvegarde, la séance n'est pas relue : le retour dans la
                // fenêtre reste à suivre.
                if !state.desk().blocks_writes() {
                    this.returns = state.returns();
                }
                if let Some(today) = today.filter(|_| back || today != before) {
                    this.follow(today, cx);
                }
            }
            cx.notify();
        });
        let mut view = Self {
            brain: scene::Brain::default(),
            agenda: read(state.read(cx)),
            lessons: lessons(state.read(cx)),
            history: false,
            progress: cx.focus_handle().tab_stop(true),
            close: cx.focus_handle().tab_stop(true),
            revision: state.read(cx).revision(),
            returns: state.read(cx).returns(),
            review: None,
            places: Vec::new(),
            arrival: None,
            arrivals: 0,
            ended: false,
            played: cx.new(|_| Played::default()),
            start: cx.focus_handle().tab_stop(true),
            _changes: changes,
            state,
        };
        // Séance quittée par le menu : ce qui y a été terminé reste à montrer.
        view.welcome(cx);
        view
    }

    /// Au retour dans la fenêtre ou un autre jour, la séance affichée se met à jour, ou
    /// laisse place aux bulles.
    fn follow(&mut self, today: NaiveDate, cx: &mut Context<Self>) {
        if let Some((view, _)) = &self.review
            && !view.update(cx, |view, cx| view.follow(today, cx))
        {
            self.review = None;
        }
    }

    fn open(&mut self, chapter: &ChapterId, window: &mut Window, cx: &mut Context<Self>) {
        let color = self.agenda.as_ref().ok().and_then(|agenda| {
            let group = agenda.groups.iter().find(|g| g.chapter == *chapter)?;
            Some(group.items.first()?.card.subject_color)
        });
        let opened = self.state.update(cx, |state, cx| {
            state.run(cx, |session| session.open_bubble(chapter))
        });
        let Ok(bubble) = opened else { return };
        let view = cx.new(|cx| ReviewView::new(self.state.clone(), bubble, cx));
        if let Some(color) = color {
            let landing = Landing {
                chapter: chapter.clone(),
                color,
                places: self.places.clone(),
                finished: None,
            };
            self.state.update(cx, |state, _| state.depart(landing));
        }
        let closed = cx.subscribe_in(&view, window, |this, _, _, window, cx| {
            this.review = None;
            this.welcome(cx);
            back_to_top(cx);
            let finished = this
                .agenda
                .as_ref()
                .is_ok_and(|a| a.groups.is_empty() && !a.done.is_empty());
            focus_on(
                if finished {
                    &this.progress
                } else {
                    &this.start
                },
                window,
                cx,
            );
            cx.notify();
        });
        self.arrival = None;
        self.brain.settle();
        back_to_top(cx);
        view.update(cx, |view, cx| view.focus(window, cx));
        self.review = Some((view, closed));
        cx.notify();
    }

    /// Au retour d'une séance où des J ont été terminés. Ils sont enregistrés et comptés
    /// dans l'agenda : seule leur arrivée au centre reste à montrer.
    fn welcome(&mut self, cx: &mut Context<Self>) {
        let landing = self.state.update(cx, |state, _| state.take_landing());
        let (Some(landing), Ok(agenda)) = (landing, &self.agenda) else {
            return;
        };
        if self.places.is_empty() {
            // Écran reconstruit entre-temps : les autres bulles gardent leur place.
            self.places = landing.places;
        }
        let finished = landing.finished.filter(|(day, _)| *day == agenda.today);
        let Some((_, finished)) = finished else {
            return;
        };
        let done = agenda.done.len();
        let total = done + count(&agenda.groups);
        self.ended = finished > 0 && done > 0 && agenda.groups.is_empty();
        self.played = cx.new(|_| Played::default());
        let held = |place: &Option<ChapterId>| place.as_ref() == Some(&landing.chapter);
        let place = self.places.iter().position(held);
        let Some(place) = place.filter(|_| !cx.reduce_motion()) else {
            self.after_arrival(cx);
            return;
        };
        let timer = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(scene::FLIGHT).await;
            let _ = this.update(cx, |this, cx| {
                this.after_arrival(cx);
                cx.notify();
            });
        });
        self.arrivals += 1;
        self.arrival = Some(Arrival {
            place,
            chapter: landing.chapter,
            color: landing.color,
            before: share(done.saturating_sub(finished), total),
            _landing: timer,
        });
    }

    fn after_arrival(&mut self, cx: &Context<Self>) {
        self.arrival = None;
        if self.ended && !cx.reduce_motion() {
            self.brain.immerse();
        }
    }

    /// Ouvre un J choisi. Le second clic d'un double-clic sur « Revenir » n'en ouvre pas.
    fn opener(
        chapter: &ChapterId,
        cx: &mut Context<Self>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let chapter = chapter.clone();
        cx.listener(move |this, event: &ClickEvent, window, cx| {
            if is_first(event) {
                this.open(&chapter, window, cx);
            }
        })
    }

    /// J sans place autour du centre, qui s'ouvrent aussi directement.
    fn queue(
        title: &str,
        groups: &[Group],
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let buttons = groups.iter().enumerate().map(|(rank, group)| {
            let open = Self::opener(&group.chapter, cx);
            let (title, detail) = labels::group_lines(group);
            Button::new(("a-faire", rank), labels::group(group), colors, open)
                .lines(title, detail)
                .when_some(group.items.first(), |button, item| {
                    button.icon(item.card.subject_icon.clone(), item.card.subject_color)
                })
        });
        let buttons: Vec<_> = buttons.collect();
        (!buttons.is_empty()).then(|| {
            panel(colors)
                .child(heading(
                    "titre-a-faire",
                    2,
                    format!("{title} ({})", count(groups)),
                ))
                .children(buttons)
        })
    }

    /// La mascotte de la journée (#34).
    fn mascot(&self, agenda: &Agenda, cx: &Context<Self>) -> Option<Mascot> {
        // Elle attend, comme le texte, l'arrivée du dernier J au centre.
        if self.arrival.is_some() {
            return None;
        }
        let mascot = self.state.read(cx).mascot(Situation::Day {
            done: agenda.done.len(),
            left: count(&agenda.groups),
            preparations_left: preparations_left(agenda),
        });
        // Une journée finie plus tôt ne se fête pas à chaque retour.
        let again = !self.ended && !agenda.done.is_empty();
        mascot.map(|mascot| mascot.still(again).remembered(&self.played))
    }

    /// « Commencer » précède toujours les bulles dans l’ordre de tabulation.
    fn summary(&self, agenda: &Agenda, colors: Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let done = agenda.done.len();
        let total = done + count(&agenda.groups);
        let mut content = Vec::new();
        // Un jour vide n'est pas une journée achevée, et celle-ci attend l'arrivée du
        // dernier J. Les préparations ne sont pas des J, mais restent à faire.
        let waiting = match preparations_left(agenda) {
            0 => None,
            1 => Some("1 préparation reste à faire.".to_owned()),
            count => Some(format!("{count} préparations restent à faire.")),
        };
        let rest = match agenda.groups.first() {
            Some(group) => {
                let open = Self::opener(&group.chapter, cx);
                let start = Button::new("commencer", "Commencer", colors, open);
                content.push(start.primary().tracked(&self.start).into_any_element());
                return content;
            }
            None if total == 0 => match &waiting {
                Some(waiting) => format!("Aucun J aujourd’hui. {waiting}"),
                None if !agenda.preparations.is_empty() => {
                    "Les préparations du jour sont faites.".into()
                }
                None => "Rien à faire aujourd’hui.".into(),
            },
            None if self.arrival.is_some() => return content,
            None => {
                let done = if self.ended {
                    "Bravo\u{a0}! Tous les J du jour sont terminés."
                } else {
                    "Tous les J du jour sont terminés."
                };
                match &waiting {
                    Some(waiting) => format!("{done} {waiting}"),
                    None => done.into(),
                }
            }
        };
        let rest = paragraph("repos", rest)
            .role(Role::Status)
            .line_height(relative(1.3));
        content.push(rest.into_any_element());
        content
    }

    /// Les bulles autour du centre. Tab suit les priorités, quelle que soit leur place.
    fn orbit(
        &self,
        agenda: &Agenda,
        mut surface: Surface,
        size: CardSize,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = self.state.read(cx).theme();
        let areas = orbit::place(surface, size);
        if agenda.groups.is_empty() && self.arrival.is_none() && !self.ended {
            // Rien autour : le centre seul laisse remonter les échéances.
            surface.height = surface.brain_diameter;
        }
        let arrival = self.arrival.as_ref();
        let mut links = Vec::new();
        let mut bubbles = Vec::new();
        for group in &agenda.groups {
            let held = |place: &Option<ChapterId>| place.as_ref() == Some(&group.chapter);
            let Some(place) = self.places.iter().position(held) else {
                continue;
            };
            // La place d'un J terminé se libère à son arrivée au centre.
            if arrival.is_some_and(|a| a.place == place && a.chapter != group.chapter) {
                continue;
            }
            let Some(area) = areas.get(place).copied() else {
                continue;
            };
            let open = Self::opener(&group.chapter, cx);
            bubbles.extend(Bubble::new(group, (area, size), colors, open));
            let color = group.items.first().map(|item| item.card.subject_color);
            links.extend(color.map(|color| (area, color.readable_on(theme))));
        }
        let left = count(&agenda.groups);
        let done = agenda.done.len();
        let flight = arrival.and_then(|arrival| {
            Some(Flight {
                rank: self.arrivals,
                from: *areas.get(arrival.place)?,
                color: arrival.color.readable_on(theme),
                before: arrival.before,
            })
        });
        let centre = div()
            .flex()
            .flex_col()
            .items_center()
            .debug_selector(|| "centre-contenu".into())
            .child(self.brain.view(
                surface.brain_diameter as f32 * (if left > 0 { 0.034 } else { 0.044 }),
                left == 0 && flight.is_none(),
                Some((surface, &links)),
            ))
            .when(left > 0, |el| el.children(self.summary(agenda, colors, cx)));
        let title = match left {
            0 => "Journée".into(),
            left => format!("À faire aujourd’hui ({left})"),
        };
        scene::scene(surface, links, share(done, done + left), flight, colors)
            .id("orbite")
            .role(Role::Group)
            .aria_label(title)
            .child(self.brain.core(surface, centre))
            .children(bubbles)
    }

    fn progress(&self, agenda: &Agenda, colors: Palette, cx: &mut Context<Self>) -> Div {
        let done = agenda.done.len();
        let total = done + count(&agenda.groups);
        let text = format!("{done}/{total} J terminé{}", plural(total));
        let spoken = labels::progress(done, total);
        let mut bar = row();
        if total > 0 {
            let percent = format!("{:.0} %", 100. * share(done, total));
            bar = bar.child(
                div()
                    .flex_none()
                    .size(rems(3.))
                    .rounded_full()
                    .border_2()
                    .border_color(colors.accent)
                    .text_color(colors.accent)
                    .text_size(rems(0.75))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(gpui::Text::new_inaccessible(percent.into())),
            );
        }
        if done > 0 {
            let open = cx.listener(|this, _, window, cx| {
                this.brain.settle();
                this.history = true;
                back_to_top(cx);
                focus_on(&this.close, window, cx);
                cx.notify();
            });
            bar = bar.child(
                Button::new("progression", format!("{text} ›"), colors, open)
                    .spoken(format!("{spoken} · Voir les J terminés aujourd’hui"))
                    .tracked(&self.progress),
            );
        } else if total > 0 {
            bar = bar.child(paragraph("progression", spoken).text_color(colors.muted));
        }
        if !cx.reduce_motion() && self.arrival.is_none() && total > 0 {
            let label = if self.ended {
                "Rejouer l’immersion"
            } else {
                "Aperçu de l’immersion"
            };
            bar = bar.child(Button::new(
                "apercu-immersion",
                label,
                colors,
                cx.listener(|this, _, _, cx| {
                    back_to_top(cx);
                    this.brain.immerse();
                    cx.notify();
                }),
            ));
        }
        bar.when(agenda.groups.is_empty(), |bar| {
            bar.children(self.summary(agenda, colors, cx))
        })
        .children(self.mascot(agenda, cx).map(Mascot::small))
    }

    /// #136 : conserver une entrée par séance, sans créer de J.
    fn notes(&self, colors: Palette) -> Div {
        let panel = panel(colors)
            .child(heading("indications", 2, "À retenir aujourd’hui"))
            .child(paragraph("question", "Qu’a précisé ton professeur ?"));
        match &self.lessons {
            Ok(lessons) if lessons.is_empty() => panel.child(
                paragraph("sans-seance", "Aucun cours prévu dans ton emploi du temps.")
                    .text_color(colors.muted),
            ),
            Ok(lessons) => panel.child(row().children(lessons.iter().enumerate().map(
                |(i, lesson)| {
                    paragraph(("seance", i), super::agenda::lesson_label(lesson))
                        .rounded_xl()
                        .bg(colors.soft)
                        .px_3()
                        .py_2()
                },
            ))),
            Err(error) => panel.child(unreadable(error.clone(), &self.state, colors)),
        }
    }

    fn complete(&mut self, id: &PreparationId, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            if state
                .run(cx, |session| session.complete_preparation(id))
                .is_ok()
            {
                state.announce("Préparation faite.".into(), None, cx);
            }
        });
    }

    /// Préparations du jour, à marquer faites. Elles ne sont pas des J.
    fn preparations(
        &self,
        found: &[DayPreparation],
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if found.is_empty() {
            return None;
        }
        let names = found.iter().map(|found| {
            format!(
                "Marquer faite : {}, {}, contrôle du {}",
                found.scheduled.subject_name,
                found.scheduled.chapter_title,
                labels::short_date(found.scheduled.preparation.exam_date)
            )
        });
        let names = labels::distinct(names.collect());
        let lines = found
            .iter()
            .zip(names)
            .enumerate()
            .map(|(rank, (found, name))| {
                let preparation = &found.scheduled.preparation;
                let complete = preparation.done.is_none().then(|| {
                    let id = preparation.id.clone();
                    let complete = cx.listener(move |this, event: &ClickEvent, _, cx| {
                        if is_deliberate(event) {
                            this.complete(&id, cx);
                        }
                    });
                    let key = format!("faire-{}", preparation.id.as_str());
                    Button::new(key, "Marquer faite", colors, complete)
                        .quiet()
                        .spoken(name)
                });
                row()
                    .justify_between()
                    .child(preparation_line(("preparation", rank), found, colors))
                    .children(complete)
            });
        let lines: Vec<_> = lines.collect();
        Some(
            panel(colors)
                .child(heading("titre-preparations", 2, "Préparations du jour"))
                .children(lines),
        )
    }

    /// `stage` est la place des bulles, absente d'une fenêtre trop petite.
    fn day(
        &self,
        agenda: &Agenda,
        stage: Option<Surface>,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let Agenda {
            today,
            groups,
            done,
            upcoming,
            preparations,
            has_subject,
        } = agenda;
        let page = div().flex().flex_col().gap_5();
        let (shown, more) = ahead(upcoming);
        if groups.is_empty() && done.is_empty() && shown.is_empty() && preparations.is_empty() {
            let (text, button, section) = if *has_subject {
                (
                    "Aucun J pour l’instant. Saisis un cours : son J0 apparaîtra ici.",
                    ("vers-nouveau", "Saisir un cours"),
                    new_course::SECTION.id,
                )
            } else {
                (
                    "Bienvenue ! Commence par ajouter une matière, puis saisis ton premier cours.",
                    ("vers-matieres", "Ajouter une matière"),
                    subjects::SECTION.id,
                )
            };
            return page
                .child(
                    div()
                        .flex()
                        .justify_center()
                        .child(self.brain.view(9., true, None)),
                )
                .child(match self.state.read(cx).mascot(Situation::Welcome) {
                    Some(mascot) => {
                        let mascot = Some(mascot.into_any_element());
                        invite_with(mascot, text, button, section, &self.state, colors)
                    }
                    None => invite(text, button, section, &self.state, colors),
                })
                .child(self.brain.controls(colors, cx))
                .child(self.notes(colors));
        }
        let page = match stage {
            Some(surface) => {
                let size = self.state.read(cx).preferences().card_size;
                let next = groups.get(self.places.len()..).unwrap_or_default();
                page.child(self.orbit(agenda, surface, size, colors, cx))
                    .child(self.progress(agenda, colors, cx))
                    .child(self.brain.controls(colors, cx))
                    .child(self.notes(colors))
                    .children(Self::queue("Ensuite", next, colors, cx))
            }
            None => page
                .child(div().flex().justify_center().child(self.brain.view(
                    6.,
                    groups.is_empty(),
                    None,
                )))
                .when(!groups.is_empty(), |el| {
                    el.child(
                        row()
                            .justify_center()
                            .children(self.summary(agenda, colors, cx)),
                    )
                })
                .child(self.progress(agenda, colors, cx))
                .children(Self::queue("À faire aujourd’hui", groups, colors, cx))
                .child(self.brain.controls(colors, cx))
                .child(self.notes(colors)),
        };
        page.children(self.preparations(preparations, colors, cx))
            .children((!shown.is_empty()).then(|| {
                let shown = shown.into_iter().enumerate().map(|(rank, (date, entry))| {
                    let day = labels::day_from(*today, date);
                    let text = labels::sentence(&format!("{day} : {}", labels::entry(entry)));
                    let lead = Some(labels::capitalized(&day));
                    row().child(line(("prochain", rank), entry, lead, text, colors))
                });
                panel(colors)
                    .child(heading("titre-prochains", 2, "Prochaines échéances"))
                    .children(shown)
                    .when(more > 0, |el| {
                        let text = format!("Et {more} autre{} ensuite.", plural(more));
                        el.child(paragraph("suite", text).text_color(colors.muted))
                    })
            }))
    }
}

/// La mascotte à côté de ce qu'elle accompagne, au-dessus s'il manque de place. Sans elle, il
/// prend toute la largeur.
fn beside(mascot: Option<Mascot>, content: Div) -> Div {
    row()
        .gap_4()
        .children(mascot)
        .child(content.flex_1().flex_basis(rems(12.)).min_w_0())
}

/// Prochains J à montrer, et combien suivent. Un jour peut n'en contenir aucun : seuls les J
/// comptent, pas les jours.
fn ahead(upcoming: &[Day]) -> (Vec<(NaiveDate, &Entry)>, usize) {
    let all = upcoming
        .iter()
        .flat_map(|day| day.entries.iter().map(|entry| (day.date, entry)));
    let mut all: Vec<_> = all.collect();
    let more = all.len().saturating_sub(AHEAD);
    all.truncate(AHEAD);
    (all, more)
}

fn preparations_left(agenda: &Agenda) -> usize {
    let preparations = agenda.preparations.iter();
    preparations
        .filter(|found| found.scheduled.preparation.done.is_none())
        .count()
}

/// Une préparation, avec le pictogramme de sa matière.
pub(super) fn preparation_line(
    id: (&'static str, usize),
    found: &DayPreparation,
    colors: Palette,
) -> Div {
    let scheduled = &found.scheduled;
    let mark = (&scheduled.subject_icon, scheduled.subject_color);
    let shown = Shown {
        title: scheduled.chapter_title.clone(),
        detail: labels::preparation_detail(found),
        late: false,
        step: "Préparation".into(),
    };
    rich_line(id, mark, labels::preparation(found), shown, colors)
}

pub(super) fn plural(count: usize) -> &'static str {
    if count > 1 { "s" } else { "" }
}

/// À poser dans une rangée (`row`), dont elle prend la largeur.
///
/// Un J : le chapitre d'abord, puis `lead` et ses précisions, et son étape au bout. `text`
/// le dit en entier aux lecteurs d'écran.
pub(super) fn line(
    id: (&'static str, usize),
    entry: &Entry,
    lead: Option<String>,
    text: String,
    colors: Palette,
) -> Div {
    let card = &entry.card;
    let detail = labels::entry_detail(entry);
    let shown = Shown {
        title: card.chapter_title.clone(),
        detail: match lead {
            Some(lead) => format!("{lead} · {detail}"),
            None => detail,
        },
        late: matches!(entry.mark, Mark::Late { .. }),
        step: labels::step(entry.step),
    };
    let mark = (&card.subject_icon, card.subject_color);
    rich_line(id, mark, text, shown, colors)
}

/// Ce qu'une ligne montre, quand son texte complet est dit autrement.
struct Shown {
    title: String,
    detail: String,
    late: bool,
    step: String,
}

fn rich_line(
    id: (&'static str, usize),
    (icon, color): (&IconId, Color),
    text: String,
    shown: Shown,
    colors: Palette,
) -> Div {
    let written = |text: String| gpui::Text::new_inaccessible(text.into());
    let (soft, strong) = if shown.late {
        (colors.danger, colors.danger)
    } else {
        (colors.muted, colors.text)
    };
    let image = SharedString::from(format!("image-{}-{}", id.0, id.1));
    div()
        .flex()
        .flex_1()
        .items_center()
        .gap_3()
        // En fenêtre étroite, les actions passent dessous plutôt que d'écraser le texte.
        .flex_basis(rems(14.))
        .min_w_0()
        .debug_selector(move || format!("ligne-{}-{}", id.0, id.1))
        .child(tile(
            named_icon(image, icon, color, colors),
            icon,
            color,
            colors,
        ))
        .child(
            // Trop étroit, l'étape passe sous le texte au lieu de l'écraser.
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_x_3()
                .gap_y_1()
                .child(
                    div()
                        .id(id)
                        .role(Role::Paragraph)
                        .placed(&text)
                        .aria_label(text)
                        .flex_grow_1()
                        .flex_basis(rems(10.))
                        .min_w_0()
                        .child(
                            div()
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .child(written(shown.title)),
                        )
                        .child(
                            div()
                                .text_size(rems(SMALL))
                                .text_color(soft)
                                .child(written(shown.detail)),
                        ),
                )
                .child(tag(shown.step, strong, colors)),
        )
}

/// Un J avec le pictogramme de sa matière.
pub(super) fn line_of(
    id: (&'static str, usize),
    (icon, color): (&IconId, Color),
    text: String,
    colors: Palette,
) -> Div {
    row()
        .flex_nowrap()
        .child(named_icon(
            SharedString::from(format!("image-{}-{}", id.0, id.1)),
            icon,
            color,
            colors,
        ))
        .child(paragraph(id, text).min_w_0())
}

impl Render for Today {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some((review, _)) = &self.review {
            return div().child(review.clone());
        }
        let state = self.state.read(cx);
        let (colors, size) = (state.colors(), state.preferences().card_size);
        let room = page_size(window, cx);
        let stage = orbit::stage(room.width, room.height, size);
        let capacity = stage.map_or(0, |surface| visible_capacity(surface, size) as usize);
        if let Ok(agenda) = &self.agenda {
            let first = agenda.groups.iter().take(capacity);
            let first: Vec<_> = first.map(|group| group.chapter.clone()).collect();
            if !self.places.is_empty() && self.places.len() != capacity {
                // Les places ont changé : celle du départ n'est plus la même.
                if self.arrival.is_some() {
                    self.after_arrival(cx);
                }
            }
            orbit::settle(&mut self.places, &first, capacity);
        }
        let page = div().flex().flex_col().gap_5();
        let title = heading("titre", 1, SECTION.title);
        match &self.agenda {
            Ok(agenda) => {
                if self.history {
                    let close = cx.listener(|this, _, window, cx| {
                        this.history = false;
                        focus_on(&this.progress, window, cx);
                        cx.notify();
                    });
                    return page.items_end().child(
                        panel(colors)
                            .w_full()
                            .max_w(rems(34.))
                            .child(heading("titre-faits", 1, "J terminés aujourd’hui"))
                            .child(
                                Button::new("fermer-faits", "Revenir à Aujourd’hui", colors, close)
                                    .tracked(&self.close),
                            )
                            .children(agenda.done.iter().enumerate().map(|(rank, entry)| {
                                row().child(line(
                                    ("fait", rank),
                                    entry,
                                    None,
                                    labels::entry(entry),
                                    colors,
                                ))
                            })),
                    );
                }
                let state = self.state.clone();
                let add = move |_: &_, _: &mut Window, cx: &mut App| {
                    state.update(cx, |state, cx| state.visit(new_course::SECTION.id, cx));
                };
                page.child(
                    row()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .min_w_0()
                                .child(title)
                                .child(
                                    paragraph(
                                        "date",
                                        labels::sentence(&labels::long_date(agenda.today)),
                                    )
                                    .text_color(colors.muted),
                                ),
                        )
                        .when(agenda.has_subject, |el| {
                            el.child(Button::new("nouveau", "Nouveau J", colors, add))
                        }),
                )
                // La place n'est connue qu'après un premier affichage.
                .when(room.width > 0., |el| {
                    el.child(self.day(agenda, stage, colors, cx))
                })
            }
            Err(cause) => page.child(title).child(beside(
                self.state.read(cx).mascot(Situation::Trouble),
                unreadable(cause.clone(), &self.state, colors),
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_without_reviews_announce_nothing() {
        let date = "2026-12-24".parse().unwrap();
        let empty = Day {
            date,
            entries: Vec::new(),
            preparations: Vec::new(),
        };
        assert_eq!(ahead(&[]), (Vec::new(), 0));
        assert_eq!(ahead(&[empty.clone(), empty]), (Vec::new(), 0));
    }

    #[test]
    fn a_day_without_reviews_has_no_progress() {
        assert_eq!(share(0, 0), 0.);
        assert_eq!(share(1, 4), 0.25);
    }
}
