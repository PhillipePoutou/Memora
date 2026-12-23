//! Nouveau J : saisir un cours, qui reçoit son J0. Rien n'est écrit avant la validation.
use super::{
    FORM, Section, Submit, batch::Batch, invite, review::is_first, row, subjects, today, unreadable,
};
use crate::{
    draft, labels,
    state::{AppState, Loaded},
    ui::{
        controls::{Button, heading, options, panel, paragraph},
        palette::Palette,
        text_field::TextField,
    },
};
use chrono::NaiveDate;
use gpui::{AppContext, ClickEvent, Context, Div, Entity, Subscription, Window, div, prelude::*};
use memora::domain::{
    course::{Chapter, CourseDetails, NotionDetails},
    new_course::{ChapterChoice, NewCourse},
    subject::{Subject, SubjectId, name_key},
    suggestion::Suggestion,
};

pub const SECTION: Section = Section {
    id: "ecran-nouveau-j",
    title: "Nouveau J",
    order: 200,
    build: |state, _, cx| cx.new(|cx| Form::new(state, cx)).into(),
};

struct Fields {
    chapter: Entity<TextField>,
    date: Entity<TextField>,
    title: Entity<TextField>,
    description: Entity<TextField>,
    notions: Entity<TextField>,
    deadline: Entity<TextField>,
}

impl Fields {
    fn new(cx: &mut Context<Form>) -> Self {
        let mut field = |label| cx.new(|cx| TextField::new(label, "", cx));
        Self {
            chapter: field("Chapitre"),
            date: field("Date du cours (JJ/MM/AAAA)"),
            title: field("Titre du cours (facultatif)"),
            description: field("Description, visible avant de t’évaluer (facultatif)"),
            notions: field("Notions à cocher, séparées par des points-virgules (facultatif)"),
            deadline: field("À savoir pour le (JJ/MM/AAAA, facultatif)"),
        }
    }

    fn all(&self) -> [&Entity<TextField>; 6] {
        [
            &self.chapter,
            &self.date,
            &self.title,
            &self.description,
            &self.notions,
            &self.deadline,
        ]
    }
}

struct Form {
    state: Entity<AppState>,
    subjects: Loaded<Vec<Subject>>,
    /// Chapitres de la matière choisie.
    chapters: Loaded<Vec<Chapter>>,
    /// Brouillon du cœur : sa clé empêche de créer deux fois le même cours.
    draft: Loaded<NewCourse>,
    subject: Option<SubjectId>,
    fields: Fields,
    suggestions: Loaded<Vec<Suggestion>>,
    /// Jour dont les suggestions sont fermées. Rien n'est enregistré.
    dismissed: Option<NaiveDate>,
    /// Plusieurs cours à la fois.
    many: bool,
    batch: Entity<Batch>,
    revision: u64,
    _changes: [Subscription; 2],
}

impl Form {
    fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let fields = Fields::new(cx);
        let changes = [
            cx.observe(&state, |this, state, cx| {
                let revision = state.read(cx).revision();
                if this.revision != revision {
                    this.revision = revision;
                    this.reload(cx);
                }
                cx.notify();
            }),
            // Le chapitre proposé qui porte ce titre s'affiche comme choisi.
            cx.observe(&fields.chapter, |_, _, cx| cx.notify()),
        ];
        let mut form = Self {
            subjects: Ok(Vec::new()),
            chapters: Ok(Vec::new()),
            draft: Err("".into()),
            subject: None,
            fields,
            suggestions: Ok(Vec::new()),
            dismissed: None,
            many: false,
            batch: cx.new(|cx| Batch::new(state.clone(), cx)),
            revision: state.read(cx).revision(),
            _changes: changes,
            state,
        };
        form.reload(cx);
        form
    }

    /// Relit ce qui vient de la base sans toucher à la saisie. Seule la date proposée suit
    /// le jour courant, tant que l'élève ne l'a pas corrigée.
    fn reload(&mut self, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        self.subjects = state.load_with(|session| session.subjects());
        self.suggestions = state.load_with(|session| session.suggestions());
        let fresh = state.load_with(|session| session.new_course());
        self.reload_chapters(cx);
        let written = self.fields.date.read(cx).text();
        let proposed = self.draft.as_ref().ok();
        let untouched = proposed.is_none_or(|d| written == labels::short_date(d.course.date));
        match (&mut self.draft, fresh) {
            (Ok(draft), Ok(fresh)) => draft.course.date = fresh.course.date,
            // Échec passager : la saisie et sa clé restent, avec la date corrigée.
            (Ok(_), Err(_)) => {}
            (draft, fresh) => *draft = fresh,
        }
        if let (true, Ok(draft)) = (untouched, &self.draft) {
            let today = labels::short_date(draft.course.date);
            self.fields
                .date
                .update(cx, |date, cx| date.set_text(&today, cx));
        }
    }

    fn reload_chapters(&mut self, cx: &mut Context<Self>) {
        self.chapters = match &self.subject {
            Some(subject) => {
                let state = self.state.read(cx);
                state.load_with(|session| session.chapters(subject))
            }
            None => Ok(Vec::new()),
        };
    }

    fn filled(&self, cx: &Context<Self>) -> Result<NewCourse, &'static str> {
        let text = |field: &Entity<TextField>| field.read(cx).text();
        let draft = self
            .draft
            .as_ref()
            .map_err(|_| "le formulaire n’est pas prêt")?;
        let date = draft::date(&text(&self.fields.date))
            .ok_or("la date du cours s’écrit JJ/MM/AAAA, par exemple 05/01/2027")?;
        let deadline = text(&self.fields.deadline);
        let deadline = match deadline.trim() {
            "" => None,
            deadline => Some(
                draft::date(deadline)
                    .ok_or("la date « à savoir pour le » s’écrit JJ/MM/AAAA, ou reste vide")?,
            ),
        };
        let notions = draft::notions(&text(&self.fields.notions));
        Ok(NewCourse {
            key: draft.key.clone(),
            subject: self.subject.clone(),
            chapter: ChapterChoice::Titled(text(&self.fields.chapter)),
            course: CourseDetails {
                title: Some(text(&self.fields.title)),
                description: Some(text(&self.fields.description)),
                date,
                deadline,
            },
            notions: notions.into_iter().map(NotionDetails::new).collect(),
        })
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let form = match self.filled(cx) {
            Ok(form) => form,
            Err(reason) => return self.state.update(cx, |state, cx| state.refuse(reason, cx)),
        };
        let created = self.state.update(cx, |state, cx| {
            let created = state.run(cx, |session| {
                let today = session.today()?;
                Ok((session.submit_course(form)?, today))
            });
            if let Ok((created, today)) = &created {
                let due = created.cycle.due.unwrap_or(created.cycle.start);
                let day = labels::day_from(*today, due);
                let text = format!("Cours enregistré. J0 prévu : {day}.");
                state.announce(text, Some(today::SECTION.id), cx);
            }
            created.is_ok()
        });
        if created {
            // Une nouvelle clé, et rien qui permette de saisir deux fois le même cours.
            self.draft = Err("".into());
            self.subject = None;
            for field in self.fields.all() {
                field.update(cx, |field, cx| field.set_text("", cx));
            }
            self.reload(cx);
        }
    }

    fn enter_many(&mut self, many: bool, cx: &mut Context<Self>) {
        self.many = many;
        if many {
            self.batch.update(cx, Batch::open);
        }
        cx.notify();
    }

    /// Les cours du jour, à préparer en lignes à confirmer. Rien n'est créé ici.
    fn suggested(&self, colors: Palette, cx: &mut Context<Self>) -> Option<Div> {
        let suggestions = match &self.suggestions {
            Ok(suggestions) if suggestions.is_empty() => return None,
            Ok(suggestions) => suggestions,
            Err(cause) => return Some(unreadable(cause.clone(), &self.state, colors)),
        };
        let day = suggestions.first().map(|s| s.draft.course.date);
        if self.dismissed.is_some() && self.dismissed == day {
            let reopen = cx.listener(|this, event: &ClickEvent, _, cx| {
                if is_first(event) {
                    this.dismissed = None;
                    cx.notify();
                }
            });
            let button = Button::new("revoir", "Revoir les suggestions", colors, reopen);
            return Some(row().child(button));
        }
        let lines = suggestions.iter().enumerate().map(|(rank, suggestion)| {
            let lesson = &suggestion.lesson;
            let hours: Vec<_> = lesson
                .hours
                .iter()
                .map(|h| format!("{}–{}", h.start(), h.end()))
                .collect();
            let text = format!("{} · {}", lesson.subject_name, hours.join(", "));
            paragraph(("suggestion", rank), text)
        });
        let prepare = cx.listener(|this, event: &ClickEvent, _, cx| {
            let Ok(suggestions) = &this.suggestions else {
                return;
            };
            if is_first(event) {
                let lessons: Vec<_> = suggestions
                    .iter()
                    .map(|s| (s.lesson.subject.clone(), s.draft.course.date))
                    .collect();
                this.many = true;
                this.batch
                    .update(cx, |batch, cx| batch.suggest(&lessons, cx));
                cx.notify();
            }
        });
        let close = cx.listener(move |this, event: &ClickEvent, _, cx| {
            if is_first(event) {
                this.dismissed = day;
                cx.notify();
            }
        });
        Some(
            panel(colors)
                .child(heading("titre-suggestions", 2, "Cours d’aujourd’hui"))
                .children(lines)
                .child(
                    row()
                        .child(Button::new(
                            "preparer",
                            "Préparer ces cours",
                            colors,
                            prepare,
                        ))
                        .child(Button::new(
                            "fermer-suggestions",
                            "Fermer les suggestions",
                            colors,
                            close,
                        )),
                ),
        )
    }

    fn pick_subject(&self, subjects: &[Subject], colors: Palette, cx: &mut Context<Self>) -> Div {
        let choices = subjects.iter().enumerate().map(|(rank, subject)| {
            let id = subject.id.clone();
            let choose = cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.subject = Some(id.clone());
                this.reload_chapters(cx);
                cx.notify();
            });
            Button::new(
                ("matiere", rank),
                subject.details.name.clone(),
                colors,
                choose,
            )
            .option(self.subject.as_ref() == Some(&subject.id))
            .swatch(subject.details.color)
        });
        let choices: Vec<_> = choices.collect();
        div().child(options("matieres", "Matière", colors, choices))
    }

    fn pick_chapter(&self, colors: Palette, cx: &mut Context<Self>) -> Option<Div> {
        let chapters = match &self.chapters {
            Ok(chapters) if chapters.is_empty() => return None,
            Ok(chapters) => chapters,
            Err(cause) => return Some(unreadable(cause.clone(), &self.state, colors)),
        };
        let written = name_key(&self.fields.chapter.read(cx).text());
        let choices = chapters.iter().enumerate().map(|(rank, chapter)| {
            let title = chapter.details.title.clone();
            let chosen = name_key(&title) == written;
            let choose = cx.listener({
                let title = title.clone();
                move |this, _: &ClickEvent, _, cx| {
                    let field = &this.fields.chapter;
                    field.update(cx, |field, cx| field.set_text(&title, cx));
                }
            });
            Button::new(("chapitre", rank), title, colors, choose).option(chosen)
        });
        let choices: Vec<_> = choices.collect();
        let label = "Reprendre un chapitre déjà commencé";
        Some(div().child(options("chapitres", label, colors, choices)))
    }
}

impl Render for Form {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = self.state.read(cx).colors();
        for field in self.fields.all() {
            field.update(cx, |field, cx| field.set_colors(colors, cx));
        }
        let page = div()
            .flex()
            .flex_col()
            .gap_5()
            .child(heading("titre", 1, SECTION.title));
        let subjects = match (&self.subjects, &self.draft) {
            (Ok(subjects), Ok(_)) => subjects,
            (Err(cause), _) | (_, Err(cause)) => {
                return page.child(unreadable(cause.clone(), &self.state, colors));
            }
        };
        if subjects.is_empty() {
            return page.child(invite(
                "Un cours appartient à une matière. Ajoutes-en une d’abord.",
                ("vers-matieres", "Ajouter une matière"),
                subjects::SECTION.id,
                &self.state,
                colors,
            ));
        }
        let modes = [(false, "Un cours"), (true, "Plusieurs cours")];
        let modes = modes.into_iter().enumerate().map(|(rank, (many, name))| {
            let choose = cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.enter_many(many, cx);
            });
            Button::new(("saisie", rank), name, colors, choose).option(self.many == many)
        });
        let modes: Vec<_> = modes.collect();
        let page = page
            .children(self.suggested(colors, cx))
            .child(div().child(options("saisies", "Saisie", colors, modes)));
        if self.many {
            return page.child(self.batch.clone());
        }
        let create = cx.listener(|this, _: &ClickEvent, _, cx| this.submit(cx));
        let fields = &self.fields;
        page.child(
            panel(colors)
                .key_context(FORM)
                .on_action(cx.listener(|this, _: &Submit, _, cx| this.submit(cx)))
                .child(paragraph(
                    "aide",
                    "La matière et le chapitre suffisent. Le J0 est prévu à la date du cours.",
                ))
                .child(self.pick_subject(subjects, colors, cx))
                .children(self.pick_chapter(colors, cx))
                .child(fields.chapter.clone())
                .child(fields.date.clone())
                .child(fields.title.clone())
                .child(fields.description.clone())
                .child(fields.notions.clone())
                .child(fields.deadline.clone())
                .child(
                    row().child(Button::new("creer-j", "Créer le J0", colors, create).primary()),
                ),
        )
    }
}
