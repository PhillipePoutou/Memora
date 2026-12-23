//! Saisie groupée : plusieurs cours, confirmés ligne par ligne, dans Nouveau J. Les lignes
//! vivent en mémoire. Le cœur vérifie et crée ; une ligne créée reste affichée, verrouillée.
use super::{
    FORM, Submit,
    review::{is_deliberate, is_first},
    row, unreadable,
};
use crate::{
    draft, labels,
    session::Session,
    state::{AppState, Loaded, message},
    ui::{
        controls::{Button, heading, options, panel, paragraph},
        palette::Palette,
        text_field::TextField,
    },
};
use chrono::NaiveDate;
use gpui::{
    AppContext, ClickEvent, Context, Div, Entity, Role, Stateful, Subscription, Window, div,
    prelude::*,
};
use memora::{
    domain::{
        batch::Line,
        course::{Chapter, CourseDetails, NotionDetails},
        new_course::{ChapterChoice, NewCourse, RequestKey},
        subject::{Subject, SubjectId, name_key},
    },
    usecases::batch,
};

type Checked = Vec<Option<batch::Problem<crate::session::BatchCause>>>;

/// Ce qui a été refusé, et la saisie d'alors : une correction l'efface.
struct Told {
    written: String,
    /// Autre ligne visée par un doublon, et sa saisie : la corriger ou la retirer
    /// efface aussi le message.
    other: Option<(usize, String)>,
    text: String,
}

struct Row {
    /// Numéro affiché, gardé quand une autre ligne est retirée.
    number: usize,
    line: Line,
    subject: Option<SubjectId>,
    chapter: Entity<TextField>,
    date: Entity<TextField>,
    title: Entity<TextField>,
    notions: Entity<TextField>,
    /// Date proposée à une ligne ajoutée vide : elle suit le jour courant tant qu'elle
    /// n'est pas corrigée. Absente d'une suggestion, attachée au jour de son cours.
    follows: Option<NaiveDate>,
    problem: Option<Told>,
    /// Ce qu'une ligne créée montre à la place de ses champs.
    summary: Option<String>,
}

impl Row {
    fn written(&self, cx: &Context<Batch>) -> String {
        let fields = [&self.chapter, &self.date, &self.title, &self.notions];
        let texts = fields.map(|field| field.read(cx).text());
        let subject = self.subject.as_ref().map(SubjectId::as_str);
        format!("{subject:?}\n{}", texts.join("\n"))
    }

    /// La ligne telle qu'elle est saisie, ou ce qui empêche de la lire.
    fn filled(&self, cx: &Context<Batch>) -> Result<Line, &'static str> {
        let text = |field: &Entity<TextField>| field.read(cx).text();
        let date = draft::date(&text(&self.date))
            .ok_or("la date du cours s’écrit JJ/MM/AAAA, par exemple 05/01/2027")?;
        let notions = draft::notions(&text(&self.notions));
        let mut course = CourseDetails::new(date);
        course.title = Some(text(&self.title));
        Ok(Line {
            form: NewCourse {
                key: self.line.form.key.clone(),
                subject: self.subject.clone(),
                chapter: ChapterChoice::Titled(text(&self.chapter)),
                course,
                notions: notions.into_iter().map(NotionDetails::new).collect(),
            },
            confirmed: self.line.confirmed,
            created: self.line.created.clone(),
        })
    }

    /// Rien n'y a été saisi ni confirmé.
    fn untouched(&self, cx: &Context<Batch>) -> bool {
        let fields = [&self.chapter, &self.title, &self.notions];
        self.subject.is_none()
            && !self.line.confirmed
            && self.line.created.is_none()
            && self
                .follows
                .is_some_and(|date| self.date.read(cx).text() == labels::short_date(date))
            && fields.iter().all(|field| field.read(cx).text().is_empty())
    }
}

pub(super) struct Batch {
    state: Entity<AppState>,
    subjects: Loaded<Vec<(Subject, Vec<Chapter>)>>,
    rows: Vec<Row>,
    numbered: usize,
    revision: u64,
    _changes: Subscription,
}

impl Batch {
    pub(super) fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let changes = cx.observe(&state, |this, state, cx| {
            if this.revision != state.read(cx).revision() {
                this.reload(cx);
            }
            cx.notify();
        });
        let mut form = Self {
            subjects: Ok(Vec::new()),
            rows: Vec::new(),
            numbered: 0,
            revision: 0,
            _changes: changes,
            state,
        };
        form.reload(cx);
        form
    }

    /// Relit matières et chapitres sans toucher aux lignes.
    fn reload(&mut self, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        self.revision = state.revision();
        self.subjects = state.load_with(|session| {
            let subjects = session.subjects()?.into_iter();
            subjects
                .map(|subject| {
                    let chapters = session.chapters(&subject.id)?;
                    Ok((subject, chapters))
                })
                .collect()
        });
        self.follow_day(cx);
    }

    /// Passé minuit, une ligne encore à la date proposée prend celle du jour.
    fn follow_day(&mut self, cx: &mut Context<Self>) {
        let Ok(today) = self.state.read(cx).load_with(|session| session.today()) else {
            return;
        };
        for row in &mut self.rows {
            let (Some(proposed), None) = (row.follows, &row.line.created) else {
                continue;
            };
            if proposed != today && row.date.read(cx).text() == labels::short_date(proposed) {
                let text = labels::short_date(today);
                row.date.update(cx, |field, cx| field.set_text(&text, cx));
                row.follows = Some(today);
            }
        }
    }

    fn draft(&self, cx: &mut Context<Self>) -> Option<NewCourse> {
        self.state
            .update(cx, |state, cx| {
                state
                    .load_with(|session| session.new_course())
                    .map_err(|cause| state.refuse(&cause, cx))
            })
            .ok()
    }

    fn push(
        &mut self,
        key: RequestKey,
        subject: Option<SubjectId>,
        date: NaiveDate,
        cx: &mut Context<Self>,
    ) {
        self.numbered += 1;
        let number = self.numbered;
        let mut field = |label: String, text: &str| cx.new(|cx| TextField::new(label, text, cx));
        let row = Row {
            number,
            chapter: field(format!("Chapitre, ligne {number}"), ""),
            date: field(
                format!("Date du cours, ligne {number} (JJ/MM/AAAA)"),
                &labels::short_date(date),
            ),
            title: field(format!("Titre du cours, ligne {number} (facultatif)"), ""),
            notions: field(
                format!("Notions, ligne {number}, séparées par des points-virgules (facultatif)"),
                "",
            ),
            line: Line::new(NewCourse {
                key,
                subject: subject.clone(),
                chapter: ChapterChoice::Titled(String::new()),
                course: CourseDetails::new(date),
                notions: Vec::new(),
            }),
            follows: subject.is_none().then_some(date),
            subject,
            problem: None,
            summary: None,
        };
        self.rows.push(row);
        cx.notify();
    }

    fn add_blank(&mut self, cx: &mut Context<Self>) {
        if let Some(draft) = self.draft(cx) {
            self.push(draft.key, None, draft.course.date, cx);
        }
    }

    /// Au moins une ligne à l'ouverture.
    pub(super) fn open(&mut self, cx: &mut Context<Self>) {
        if self.rows.is_empty() {
            self.add_blank(cx);
        }
    }

    /// Une ligne à confirmer par cours du jour. Une matière déjà en attente à cette date
    /// n'en reçoit pas une seconde.
    pub(super) fn suggest(&mut self, lessons: &[(SubjectId, NaiveDate)], cx: &mut Context<Self>) {
        self.rows.retain(|row| !row.untouched(cx));
        for (subject, date) in lessons {
            let waiting = self.rows.iter().any(|row| {
                row.line.created.is_none()
                    && row.subject.as_ref() == Some(subject)
                    && draft::date(&row.date.read(cx).text()) == Some(*date)
            });
            if !waiting && let Some(draft) = self.draft(cx) {
                self.push(draft.key, Some(subject.clone()), *date, cx);
            }
        }
    }

    /// Ce que le cœur a relevé, dit à côté de chaque ligne examinée. Les autres gardent
    /// leur message.
    fn explain(
        &mut self,
        checked: Checked,
        unread: Vec<Option<&'static str>>,
        examined: &[bool],
        cx: &mut Context<Self>,
    ) {
        let written: Vec<_> = self
            .rows
            .iter()
            .map(|row| (row.number, row.written(cx)))
            .collect();
        let found = checked.into_iter().zip(unread).zip(examined);
        for (rank, (row, ((found, unread), examined))) in
            self.rows.iter_mut().zip(found).enumerate()
        {
            if !examined {
                continue;
            }
            let mut other = None;
            let text = match (unread, found) {
                (Some(reason), _) => Some(labels::sentence(reason)),
                (None, Some(batch::Problem::Refused(error))) => Some(message(&error).to_string()),
                (None, Some(batch::Problem::SameCourse(first))) => {
                    other = written.get(first).cloned();
                    let number = other.as_ref().map_or(0, |(number, _)| *number);
                    Some(format!("Même cours que la ligne {number}."))
                }
                (None, Some(batch::Problem::SameKey(_))) => {
                    Some("Ligne en double : retire-la et ajoute-en une nouvelle.".into())
                }
                (None, None) => None,
            };
            row.problem = text.map(|text| Told {
                written: written[rank].1.clone(),
                other,
                text,
            });
        }
        cx.notify();
    }

    /// Le message d'une ligne, tant que ce qu'il vise n'a pas changé.
    fn problem(&self, row: &Row, cx: &Context<Self>) -> Option<String> {
        let told = row.problem.as_ref()?;
        let stands = told.other.as_ref().is_none_or(|(number, written)| {
            let mut rows = self.rows.iter();
            rows.any(|other| {
                other.number == *number
                    && (other.line.created.is_some() || other.written(cx) == *written)
            })
        });
        let current = stands && told.written == row.written(cx);
        current.then(|| format!("Ligne {} : {}", row.number, told.text))
    }

    /// Les lignes à soumettre. Une ligne illisible n'est ni confirmée ni comparable.
    fn lines(&self, cx: &Context<Self>) -> (Vec<Line>, Vec<Option<&'static str>>) {
        let lines = self.rows.iter().map(|row| match row.filled(cx) {
            Ok(line) => (line, None),
            Err(reason) => {
                let mut line = row.line.clone();
                line.confirmed = false;
                line.form.chapter = ChapterChoice::Titled(String::new());
                let unread = line.created.is_none().then_some(reason);
                (line, unread)
            }
        });
        lines.unzip()
    }

    /// Vérifie toutes les lignes pas encore créées, sans rien écrire.
    fn check(&mut self, cx: &mut Context<Self>) {
        let (lines, unread) = self.lines(cx);
        let state = self.state.read(cx);
        match state.load_with(|session| session.check_batch(&lines)) {
            Ok(checked) => {
                let all = vec![true; lines.len()];
                self.explain(checked, unread, &all, cx);
            }
            Err(cause) => self.state.update(cx, |state, cx| state.refuse(&cause, cx)),
        }
    }

    fn create(&mut self, cx: &mut Context<Self>) {
        // Un second appui après la dernière création garde son message.
        if self.rows.iter().all(|row| row.line.created.is_some()) {
            return;
        }
        let asked: Vec<bool> = self
            .rows
            .iter()
            .map(|row| row.line.confirmed && row.line.created.is_none())
            .collect();
        if !asked.contains(&true) {
            let reason = "aucune ligne n’est confirmée : rien n’est créé";
            return self.state.update(cx, |state, cx| state.refuse(reason, cx));
        }
        let (mut lines, unread) = self.lines(cx);
        let unread: Vec<_> = unread
            .into_iter()
            .zip(&asked)
            .map(|(reason, asked)| reason.filter(|_| *asked))
            .collect();
        let submitted = self.state.update(cx, |state, cx| {
            state.run(cx, |session: &mut Session| session.submit_batch(&mut lines))
        });
        let Ok(checked) = submitted else { return };
        let subjects = self.subjects.as_ref().ok();
        let mut created = 0;
        for (row, line) in self.rows.iter_mut().zip(lines) {
            let (None, Some(done)) = (&row.line.created, line.created) else {
                continue;
            };
            created += 1;
            let subject = subjects.and_then(|subjects| {
                let found = subjects
                    .iter()
                    .find(|(s, _)| Some(&s.id) == row.subject.as_ref());
                found.map(|(s, _)| s.details.name.clone())
            });
            let due = done.cycle.due.unwrap_or(done.cycle.start);
            row.summary = Some(format!(
                "Ligne {} · créée : {} · {} · J0 le {}",
                row.number,
                subject.unwrap_or_default(),
                row.chapter.read(cx).text().trim(),
                labels::long_date(due)
            ));
            row.line.created = Some(done);
            row.line.form = line.form;
        }
        let failed = asked
            .iter()
            .zip(&self.rows)
            .filter(|(asked, row)| **asked && row.line.created.is_none())
            .count();
        self.explain(checked, unread, &asked, cx);
        let done = match created {
            0 => "Aucun J créé.".into(),
            1 => "1 J créé.".into(),
            count => format!("{count} J créés."),
        };
        self.state.update(cx, |state, cx| match failed {
            0 => state.announce(done, None, cx),
            1 => state.refuse(&format!("{done} 1 ligne est à corriger"), cx),
            count => state.refuse(&format!("{done} {count} lignes sont à corriger"), cx),
        });
    }

    fn row(&self, at: usize, row: &Row, colors: Palette, cx: &mut Context<Self>) -> Stateful<Div> {
        let number = row.number;
        let name = format!("Ligne {number}");
        let card = panel(colors)
            .id(("ligne", number))
            .role(Role::Group)
            .aria_label(name.clone());
        if let Some(summary) = &row.summary {
            return card.child(paragraph("creee", summary.clone()));
        }
        for field in [&row.chapter, &row.date, &row.title, &row.notions] {
            field.update(cx, |field, cx| field.set_colors(colors, cx));
        }
        let subjects = self.subjects.as_deref().unwrap_or_default();
        let choices = subjects.iter().enumerate().map(|(rank, (subject, _))| {
            let id = subject.id.clone();
            let choose = cx.listener(move |this, _: &ClickEvent, _, cx| {
                if let Some(row) = this.rows.get_mut(at) {
                    row.subject = Some(id.clone());
                    cx.notify();
                }
            });
            let key = format!("l{number}-matiere-{rank}");
            let label = subject.details.name.clone();
            Button::new(key, label.clone(), colors, choose)
                .spoken(format!("{label}, ligne {number}"))
                .option(row.subject.as_ref() == Some(&subject.id))
                .swatch(subject.details.color)
        });
        let choices: Vec<_> = choices.collect();
        let written = name_key(&row.chapter.read(cx).text());
        let chapters = subjects
            .iter()
            .filter(|(subject, _)| row.subject.as_ref() == Some(&subject.id))
            .flat_map(|(_, chapters)| chapters)
            .enumerate()
            .map(|(rank, chapter)| {
                let title = chapter.details.title.clone();
                let chosen = name_key(&title) == written;
                let choose = cx.listener({
                    let title = title.clone();
                    move |this, _: &ClickEvent, _, cx| {
                        if let Some(row) = this.rows.get(at) {
                            row.chapter
                                .update(cx, |field, cx| field.set_text(&title, cx));
                            cx.notify();
                        }
                    }
                });
                let key = format!("l{number}-chapitre-{rank}");
                Button::new(key, title.clone(), colors, choose)
                    .spoken(format!("{title}, ligne {number}"))
                    .option(chosen)
            });
        let chapters: Vec<_> = chapters.collect();
        let confirm = cx.listener(move |this, event: &ClickEvent, _, cx| {
            if is_first(event)
                && let Some(row) = this.rows.get_mut(at)
            {
                row.line.confirmed = !row.line.confirmed;
                this.check(cx);
                cx.notify();
            }
        });
        let remove = cx.listener(move |this, event: &ClickEvent, _, cx| {
            if is_deliberate(event) && at < this.rows.len() {
                this.rows.remove(at);
                cx.notify();
            }
        });
        let problem = self.problem(row, cx);
        card.child(heading("titre-ligne", 2, name))
            .child(div().child(options("matieres", "Matière", colors, choices)))
            .when(!chapters.is_empty(), |el| {
                let label = "Reprendre un chapitre déjà commencé";
                el.child(div().child(options("chapitres", label, colors, chapters)))
            })
            .child(row.chapter.clone())
            .child(row.date.clone())
            .child(row.title.clone())
            .child(row.notions.clone())
            .children(problem.map(|text| {
                paragraph("probleme", text)
                    .role(Role::Alert)
                    .text_color(colors.danger)
            }))
            .child(
                super::row()
                    .child(
                        Button::new(
                            format!("l{number}-confirmer"),
                            "Confirmer cette ligne",
                            colors,
                            confirm,
                        )
                        .spoken(format!("Confirmer la ligne {number}"))
                        .check(row.line.confirmed),
                    )
                    .child(
                        Button::new(format!("l{number}-retirer"), "Retirer", colors, remove)
                            .spoken(format!("Retirer la ligne {number}")),
                    ),
            )
    }
}

impl Render for Batch {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = self.state.read(cx).colors();
        let page = div().flex().flex_col().gap_5();
        if let Err(cause) = &self.subjects {
            return page.child(unreadable(cause.clone(), &self.state, colors));
        }
        let rows: Vec<_> = self
            .rows
            .iter()
            .enumerate()
            .map(|(at, line)| self.row(at, line, colors, cx))
            .collect();
        let waiting = self.rows.iter().filter(|r| r.line.created.is_none());
        let confirmed = waiting.clone().filter(|r| r.line.confirmed).count();
        let finished = !self.rows.is_empty() && waiting.count() == 0;
        let add = cx.listener(|this, event: &ClickEvent, _, cx| {
            if is_first(event) {
                this.add_blank(cx);
            }
        });
        let check = cx.listener(|this, _: &ClickEvent, _, cx| this.check(cx));
        let create = cx.listener(|this, event: &ClickEvent, _, cx| {
            if is_deliberate(event) {
                this.create(cx);
            }
        });
        // Toutes créées : la liste peut être vidée sans rien perdre.
        let clear = finished.then(|| {
            let clear = cx.listener(|this, event: &ClickEvent, _, cx| {
                if is_deliberate(event) {
                    this.rows.clear();
                    this.add_blank(cx);
                    cx.notify();
                }
            });
            Button::new("vider", "Commencer une nouvelle liste", colors, clear)
        });
        page.key_context(FORM)
            .on_action(cx.listener(|this, _: &Submit, _, cx| this.check(cx)))
            .child(paragraph(
                "aide-groupee",
                "Seules les lignes confirmées sont créées, chacune à part. Entrée vérifie, sans \
                 rien créer.",
            ))
            .children(rows)
            .child(
                row()
                    .child(Button::new(
                        "ajouter-ligne",
                        "Ajouter une ligne",
                        colors,
                        add,
                    ))
                    .child(Button::new(
                        "verifier",
                        "Vérifier les lignes",
                        colors,
                        check,
                    ))
                    .child(
                        Button::new(
                            "creer-lignes",
                            format!("Créer les J confirmés ({confirmed})"),
                            colors,
                            create,
                        )
                        .primary(),
                    )
                    .children(clear),
            )
    }
}
