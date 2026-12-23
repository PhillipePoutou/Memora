//! Évaluations : les contrôles à venir et leurs préparations, les passés, la saisie, la correction et
//! l'annulation.
use super::{
    FORM, Section, Submit, invite, new_course, preparations,
    review::{is_deliberate, is_first},
    row, subjects, unreadable,
};
use crate::{
    draft, labels,
    session::{ExamBoard, Problem, Saved},
    state::{AppState, Loaded},
    ui::{
        controls::{Button, back_to_top, heading, options, panel, paragraph},
        palette::Palette,
        text_field::TextField,
    },
};
use gpui::{
    AppContext, ClickEvent, Context, Div, Entity, FocusHandle, Role, Stateful, Subscription,
    Window, div, prelude::*, rems,
};
use memora::{
    domain::{
        course::ChapterId,
        exam::{Exam, ExamDetails, ExamId, ExamKind, ExamState, Outcome as Mark, Scale},
        preparation::{Preparation, PreparationId, Proposal},
        subject::{Coefficient, SubjectId},
    },
    usecases::preparations::Outcome,
};

pub const SECTION: Section = Section {
    id: "ecran-controles",
    title: "Évaluations",
    order: 170,
    build: |state, window, cx| cx.new(|cx| Exams::new(state, window, cx)).into(),
};

const CHANGED: &str = "les préparations ont changé entre-temps : rien n’est enregistré. Voici \
                       la liste à jour";

const OUTDATED: &str = "le contrôle, ta charge, tes plafonds ou le jour ont changé : rien n’est \
                        ajouté. Voici la nouvelle proposition";

/// Saisie d'un contrôle.
struct Form {
    /// Le contrôle corrigé, tel qu'il était à l'ouverture. Absent d'un nouveau.
    exam: Option<Exam>,
    subject: Option<SubjectId>,
    chapters: Vec<ChapterId>,
    kind: ExamKind,
    result: Received,
}

/// Ce que l'élève a reçu pour ce contrôle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Received {
    Nothing,
    Score,
    Absent,
    NotGraded,
}

const RECEIVED: [(Received, &str); 4] = [
    (Received::Nothing, "Rien pour l’instant"),
    (Received::Score, "Une note"),
    (Received::Absent, "Absence"),
    (Received::NotGraded, "Rendu sans note"),
];

/// Une modification qui retirerait des préparations, en attente d'accord.
struct Pending {
    exam: Exam,
    details: ExamDetails,
    removed: Vec<Preparation>,
}

enum Mode {
    List,
    Form(Form),
    Confirm(Pending),
    Proposal(Proposal),
}

struct Exams {
    state: Entity<AppState>,
    board: Loaded<ExamBoard>,
    mode: Mode,
    date: Entity<TextField>,
    teacher: Entity<TextField>,
    scale: Entity<TextField>,
    coefficient: Entity<TextField>,
    score: Entity<TextField>,
    /// Change avec ce qui attend un accord : un appui commencé avant ne vaut plus.
    round: usize,
    /// Ce qui vient de s'afficher : Tab repart de là.
    landing: FocusHandle,
    revision: u64,
    _changes: Subscription,
}

impl Exams {
    fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let changes = cx.observe_in(&state, window, |this, state, window, cx| {
            if this.revision != state.read(cx).revision() {
                this.reload(cx);
                this.follow(window, cx);
            }
            cx.notify();
        });
        let mut exams = Self {
            board: Err("".into()),
            mode: Mode::List,
            date: cx.new(|cx| TextField::new("Date du contrôle (JJ/MM/AAAA)", "", cx)),
            teacher: cx.new(|cx| TextField::new("Enseignant (facultatif)", "", cx)),
            scale: cx.new(|cx| TextField::new("Barème, par exemple 20 (facultatif)", "", cx)),
            coefficient: cx.new(|cx| TextField::new("Coefficient (facultatif)", "", cx)),
            score: cx.new(|cx| TextField::new("Note obtenue", "", cx)),
            round: 0,
            landing: cx.focus_handle(),
            revision: 0,
            _changes: changes,
            state,
        };
        exams.reload(cx);
        exams
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        self.revision = state.revision();
        self.board = state.load_with(|session| session.exam_board());
    }

    /// Une proposition affichée ne reste pas à l'écran si elle ne vaut plus.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Mode::Proposal(shown) = &self.mode else {
            return;
        };
        let state = self.state.read(cx);
        match state.load_with(|session| session.propose_preparations(&shown.exam)) {
            Ok(latest) if latest != *shown => {
                self.state
                    .update(cx, |state, cx| state.refuse(OUTDATED, cx));
                self.show(Mode::Proposal(latest), window, cx);
            }
            Ok(_) => {}
            Err(_) => self.show(Mode::List, window, cx),
        }
    }

    /// Change de contenu : le clavier repart du début, loin de tout bouton d'accord.
    fn show(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        // Seule une saisie se retrouve en revenant : un accord en attente est abandonné.
        let typing = matches!(mode, Mode::Form(_));
        self.state
            .update(cx, |state, _| state.hold(SECTION.id, typing));
        self.mode = mode;
        self.round += 1;
        back_to_top(cx);
        self.landing.focus(window, cx);
        cx.notify();
    }

    fn edit(&mut self, exam: Option<Exam>, window: &mut Window, cx: &mut Context<Self>) {
        let date = exam.as_ref().map(|e| labels::short_date(e.details.date));
        self.date.update(cx, |field, cx| {
            field.set_text(&date.unwrap_or_default(), cx);
        });
        let details = exam.as_ref().map(|e| &e.details);
        let points = |hundredths| labels::decimal(hundredths);
        let outcome = details.and_then(|d| d.outcome);
        let written = [
            (&self.teacher, details.and_then(|d| d.teacher.clone())),
            (
                &self.scale,
                details
                    .and_then(|d| d.scale)
                    .map(|s| points(s.hundredths())),
            ),
            (
                &self.coefficient,
                details
                    .and_then(|d| d.coefficient)
                    .map(|c| points(c.hundredths())),
            ),
            (
                &self.score,
                match outcome {
                    Some(Mark::Score(score)) => Some(points(score)),
                    _ => None,
                },
            ),
        ];
        for (field, text) in written {
            field.update(cx, |field, cx| {
                field.set_text(&text.unwrap_or_default(), cx);
            });
        }
        let form = Form {
            result: match outcome {
                None => Received::Nothing,
                Some(Mark::Score(_)) => Received::Score,
                Some(Mark::Absent) => Received::Absent,
                Some(Mark::NotGraded) => Received::NotGraded,
            },
            subject: details.map(|d| d.subject.clone()),
            chapters: details.map(|d| d.chapters.clone()).unwrap_or_default(),
            kind: details.map_or(ExamKind::Test, |d| d.kind),
            exam,
        };
        self.show(Mode::Form(form), window, cx);
    }

    fn refuse(&mut self, reason: &str, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| state.refuse(reason, cx));
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Mode::Form(form) = &self.mode else { return };
        let Some(subject) = form.subject.clone() else {
            return self.refuse("la matière n’est pas choisie", cx);
        };
        let Some(date) = draft::date(&self.date.read(cx).text()) else {
            let reason = "la date du contrôle s’écrit JJ/MM/AAAA, par exemple 05/01/2027";
            return self.refuse(reason, cx);
        };
        let (chapters, kind, result) = (form.chapters.clone(), form.kind, form.result);
        let existing = form.exam.clone();
        let mut details = match &existing {
            Some(exam) => ExamDetails {
                subject,
                chapters,
                kind,
                date,
                ..exam.details.clone()
            },
            None => ExamDetails::new(subject, chapters, kind, date),
        };
        if let Err(reason) = self.read_marks(result, &mut details, cx) {
            return self.refuse(&reason, cx);
        }
        match existing {
            Some(exam) => self.save(exam, details, &[], window, cx),
            None => {
                let created = self.state.update(cx, |state, cx| {
                    state.run(cx, |session| session.create_exam(details))
                });
                if let Ok(exam) = created {
                    self.saved(&exam, "Contrôle enregistré.", window, cx);
                }
            }
        }
    }

    /// Reporte l'enseignant, le barème, le coefficient et ce qui a été reçu. Un champ vide
    /// reste inconnu, et une absence ne porte aucun nombre. Le cœur vérifie la cohérence.
    fn read_marks(
        &self,
        result: Received,
        details: &mut ExamDetails,
        cx: &Context<Self>,
    ) -> Result<(), String> {
        let text = |field: &Entity<TextField>| field.read(cx).text().trim().to_owned();
        let number = |field: &Entity<TextField>, name: &str| {
            let written = text(field);
            if written.is_empty() {
                return Ok(None);
            }
            let read = draft::hundredths(&written);
            let example = "s’écrit avec des chiffres, par exemple 12,5";
            read.map(Some).ok_or_else(|| format!("{name} {example}"))
        };
        details.teacher = Some(text(&self.teacher)).filter(|t| !t.is_empty());
        let scale = number(&self.scale, "le barème")?;
        let scale = scale.map(Scale::from_hundredths).transpose();
        details.scale = scale.map_err(|e| e.to_string())?;
        let coefficient = number(&self.coefficient, "le coefficient")?;
        let coefficient = coefficient.map(Coefficient::from_hundredths).transpose();
        details.coefficient = coefficient.map_err(|e| e.to_string())?;
        details.outcome = match result {
            Received::Nothing => None,
            Received::Score => {
                let score = number(&self.score, "la note")?;
                Some(Mark::Score(score.ok_or("la note n’est pas saisie")?))
            }
            Received::Absent => Some(Mark::Absent),
            Received::NotGraded => Some(Mark::NotGraded),
        };
        Ok(())
    }

    /// Écrit la correction, ou montre d'abord les préparations qu'elle retirerait.
    fn save(
        &mut self,
        exam: Exam,
        details: ExamDetails,
        seen: &[Preparation],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let done = match (exam.details.state, details.state) {
            (ExamState::Planned, ExamState::Cancelled) => "Contrôle annulé.",
            (ExamState::Cancelled, ExamState::Planned) => "Contrôle rétabli.",
            _ => "Contrôle modifié.",
        };
        let outcome = self.state.update(cx, |state, cx| {
            state.run(cx, |session| {
                session.update_exam(&exam.id, exam.version, details.clone(), seen)
            })
        });
        match outcome {
            Ok(Saved::Done(saved)) => self.saved(&saved, done, window, cx),
            Ok(Saved::Confirm(removed)) => {
                if !seen.is_empty() {
                    self.state.update(cx, |state, cx| state.refuse(CHANGED, cx));
                }
                let pending = Pending {
                    exam,
                    details,
                    removed,
                };
                self.show(Mode::Confirm(pending), window, cx);
            }
            // Ce qui est enregistré s'affiche, à la place d'une saisie périmée.
            Err(Problem::Conflict | Problem::NotFound) => self.show(Mode::List, window, cx),
            Err(_) => {}
        }
    }

    /// Après un enregistrement : les préparations à proposer, sinon la liste.
    fn saved(&mut self, exam: &Exam, done: &str, window: &mut Window, cx: &mut Context<Self>) {
        let mut text = done.to_owned();
        let past = self
            .board
            .as_ref()
            .is_ok_and(|board| exam.details.date < board.today);
        if past {
            text += " Sa date est passée : il figure parmi les contrôles passés.";
        }
        self.state
            .update(cx, |state, cx| state.announce(text, None, cx));
        let proposal = self
            .state
            .read(cx)
            .load_with(|session| session.propose_preparations(&exam.id));
        let mode = match proposal {
            // Des places qui manquent se disent aussi.
            Ok(proposal)
                if !proposal.is_empty()
                    || proposal.chapters.iter().any(|chapter| chapter.missing > 0) =>
            {
                Mode::Proposal(proposal)
            }
            _ => Mode::List,
        };
        self.show(mode, window, cx);
    }

    fn propose(&mut self, exam: &ExamId, window: &mut Window, cx: &mut Context<Self>) {
        let proposal = self.state.update(cx, |state, cx| {
            state.consult(cx, |session| session.propose_preparations(exam))
        });
        if let Ok(proposal) = proposal {
            self.show(Mode::Proposal(proposal), window, cx);
        }
    }

    fn accept(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Mode::Proposal(proposal) = &self.mode else {
            return;
        };
        let proposal = proposal.clone();
        let outcome = self.state.update(cx, |state, cx| {
            let outcome = state.run(cx, |session| session.accept_preparations(&proposal));
            match &outcome {
                Ok(Outcome::Applied(_)) => {
                    state.announce("Préparations enregistrées.".into(), None, cx);
                }
                Ok(Outcome::Outdated(_)) => state.refuse(OUTDATED, cx),
                Err(_) => {}
            }
            outcome
        });
        match outcome {
            Ok(Outcome::Applied(_)) => self.show(Mode::List, window, cx),
            Ok(Outcome::Outdated(latest)) => self.show(Mode::Proposal(latest), window, cx),
            Err(_) => {}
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

    fn card(
        &self,
        board: &ExamBoard,
        (rank, (exam, accepted)): (usize, &(Exam, Vec<Preparation>)),
        name: &str,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (subject, chapters) = names(board, exam);
        let title = labels::exam(exam, &subject, &chapters);
        let day = labels::day_from(board.today, exam.details.date);
        let marks = labels::exam_marks(&exam.details);
        let id = exam.id.as_str().to_owned();
        let lines = accepted.iter().enumerate().map(|(rank, preparation)| {
            let chapter = chapter_title(board, &preparation.chapter);
            let state = labels::preparation_state(preparation, board.today);
            let text = format!("Préparation · {chapter} : {state}.");
            let open = preparation.done.is_none() && preparation.day(board.today).is_some();
            let complete = open.then(|| {
                let id = preparation.id.clone();
                let complete = cx.listener(move |this, event: &ClickEvent, _, cx| {
                    if is_deliberate(event) {
                        this.complete(&id, cx);
                    }
                });
                let key = format!("faire-{}", preparation.id.as_str());
                Button::new(key, "Marquer faite", colors, complete)
                    .quiet()
                    .spoken(format!("Marquer faite : {chapter}, {state}, pour {name}"))
            });
            row()
                .child(paragraph(("preparation", rank), text).min_w_0())
                .children(complete)
        });
        let mut actions = Vec::new();
        let modify = cx.listener({
            let exam = exam.clone();
            move |this, event: &ClickEvent, window, cx| {
                if is_first(event) {
                    this.edit(Some(exam.clone()), window, cx);
                }
            }
        });
        actions.push(
            Button::new(format!("modifier-{id}"), "Modifier", colors, modify)
                .quiet()
                .spoken(format!("Modifier : {name}")),
        );
        if exam.details.state == ExamState::Planned && exam.details.date >= board.today {
            let propose = cx.listener({
                let exam = exam.id.clone();
                move |this, event: &ClickEvent, window, cx| {
                    if is_first(event) {
                        this.propose(&exam, window, cx);
                    }
                }
            });
            actions.push(
                Button::new(format!("preparer-{id}"), "Préparations", colors, propose)
                    .quiet()
                    .spoken(format!("Préparations proposées : {name}")),
            );
        }
        let (key, label, state) = match exam.details.state {
            ExamState::Planned => ("annuler", "Annuler ce contrôle", ExamState::Cancelled),
            ExamState::Cancelled => ("retablir", "Rétablir", ExamState::Planned),
        };
        let toggle = cx.listener({
            let exam = exam.clone();
            move |this, event: &ClickEvent, window, cx| {
                if is_deliberate(event) {
                    let details = ExamDetails {
                        state,
                        ..exam.details.clone()
                    };
                    this.save(exam.clone(), details, &[], window, cx);
                }
            }
        });
        actions.push(
            Button::new(format!("{key}-{id}"), label, colors, toggle)
                .quiet()
                .spoken(format!("{label} : {name}")),
        );
        panel(colors)
            .id(("controle", rank))
            .role(Role::Group)
            .aria_label(title.clone())
            .child(heading("titre-controle", 3, title))
            .child(paragraph("jour", labels::sentence(&day)).text_color(colors.muted))
            .children((!marks.is_empty()).then(|| paragraph("notes", marks)))
            .children(lines)
            .child(row().gap_1().ml(rems(-0.5)).children(actions))
    }

    fn list(&self, board: &ExamBoard, colors: Palette, cx: &mut Context<Self>) -> Div {
        let page = div().flex().flex_col().gap_5().track_focus(&self.landing);
        let title = heading("titre", 1, SECTION.title);
        if board.subjects.is_empty() {
            return page.child(title).child(invite(
                "Un contrôle porte sur une matière. Ajoutes-en une d’abord.",
                ("vers-matieres", "Ajouter une matière"),
                subjects::SECTION.id,
                &self.state,
                colors,
            ));
        }
        let add = cx.listener(|this, event: &ClickEvent, window, cx| {
            if is_first(event) {
                this.edit(None, window, cx);
            }
        });
        // Deux contrôles semblables gardent des boutons aux noms distincts.
        let spoken = board.exams.iter().map(|(exam, _)| {
            let (subject, chapters) = names(board, exam);
            let title = labels::exam(exam, &subject, &chapters);
            format!("{title}, {}", labels::short_date(exam.details.date))
        });
        let spoken = labels::distinct(spoken.collect());
        let cards = board.exams.iter().enumerate();
        let (past, next): (Vec<_>, Vec<_>) =
            cards.partition(|(_, (exam, _))| exam.details.date < board.today);
        let next: Vec<_> = next
            .into_iter()
            .map(|exam| self.card(board, exam, &spoken[exam.0], colors, cx))
            .collect();
        // Le plus récent en tête : une date mal saisie s'y corrige.
        let past: Vec<_> = past
            .into_iter()
            .rev()
            .map(|exam| self.card(board, exam, &spoken[exam.0], colors, cx))
            .collect();
        page.child(
            row()
                .justify_between()
                .child(title)
                .child(Button::new("nouveau-controle", "Nouveau contrôle", colors, add).primary()),
        )
        .child(heading("titre-prochains", 2, "Prochains contrôles"))
        .when(next.is_empty(), |el| {
            el.child(paragraph("aucun", "Aucun contrôle à venir."))
        })
        .children(next)
        .when(!past.is_empty(), |el| {
            el.child(heading("titre-passes", 2, "Contrôles passés"))
                .children(past)
        })
    }

    fn form(&self, board: &ExamBoard, form: &Form, colors: Palette, cx: &mut Context<Self>) -> Div {
        let chosen = form.subject.as_ref();
        let choices = board
            .subjects
            .iter()
            .enumerate()
            .map(|(rank, (subject, _))| {
                let id = subject.id.clone();
                let choose = cx.listener(move |this, event: &ClickEvent, _, cx| {
                    if let Mode::Form(form) = &mut this.mode
                        && is_first(event)
                        && form.subject.as_ref() != Some(&id)
                    {
                        form.subject = Some(id.clone());
                        form.chapters.clear();
                        cx.notify();
                    }
                });
                Button::new(
                    ("matiere", rank),
                    subject.details.name.clone(),
                    colors,
                    choose,
                )
                .option(chosen == Some(&subject.id))
                .swatch(subject.details.color)
            });
        let choices: Vec<_> = choices.collect();
        let chapters = board
            .subjects
            .iter()
            .find(|(subject, _)| chosen == Some(&subject.id))
            .map(|(_, chapters)| chapters);
        let boxes = chapters.into_iter().flatten().enumerate();
        let boxes = boxes.map(|(rank, chapter)| {
            let id = chapter.id.clone();
            let checked = form.chapters.contains(&id);
            let toggle = cx.listener(move |this, event: &ClickEvent, _, cx| {
                if let Mode::Form(form) = &mut this.mode
                    && is_first(event)
                {
                    match form.chapters.iter().position(|c| *c == id) {
                        Some(at) => drop(form.chapters.remove(at)),
                        None => form.chapters.push(id.clone()),
                    }
                    cx.notify();
                }
            });
            let title = chapter.details.title.clone();
            Button::new(("chapitre", rank), title, colors, toggle).check(checked)
        });
        let boxes: Vec<_> = boxes.collect();
        let kinds = labels::EXAM_KINDS.into_iter().enumerate();
        let kinds = kinds.map(|(rank, kind)| {
            let choose = cx.listener(move |this, event: &ClickEvent, _, cx| {
                if let Mode::Form(form) = &mut this.mode
                    && is_first(event)
                {
                    form.kind = kind;
                    cx.notify();
                }
            });
            Button::new(("type", rank), labels::exam_kind(kind), colors, choose)
                .option(form.kind == kind)
        });
        let kinds: Vec<_> = kinds.collect();
        let empty = chapters.is_some_and(|chapters| chapters.is_empty());
        let received = RECEIVED.into_iter().enumerate();
        let received = received.map(|(rank, (result, name))| {
            let choose = cx.listener(move |this, event: &ClickEvent, _, cx| {
                if let Mode::Form(form) = &mut this.mode
                    && is_first(event)
                {
                    form.result = result;
                    cx.notify();
                }
            });
            Button::new(("recu", rank), name, colors, choose).option(form.result == result)
        });
        let received: Vec<_> = received.collect();
        let submit = cx.listener(|this, event: &ClickEvent, window, cx| {
            if is_first(event) {
                this.submit(window, cx);
            }
        });
        let back = cx.listener(|this, event: &ClickEvent, window, cx| {
            if is_first(event) {
                this.show(Mode::List, window, cx);
            }
        });
        let (title, label) = match form.exam {
            Some(_) => ("Modifier le contrôle", "Enregistrer le contrôle"),
            None => ("Nouveau contrôle", "Ajouter ce contrôle"),
        };
        let fields = panel(colors)
            .key_context(FORM)
            .on_action(cx.listener(|this, _: &Submit, window, cx| this.submit(window, cx)))
            .child(div().child(options("matieres", "Matière", colors, choices)))
            .when(!boxes.is_empty(), |el| {
                el.child(
                    div()
                        .id("chapitres")
                        .role(Role::Group)
                        .aria_label("Chapitres au programme")
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(paragraph("titre-chapitres", "Chapitres au programme"))
                        .child(row().children(boxes)),
                )
            })
            .when(empty, |el| {
                el.child(invite(
                    "Cette matière n’a aucun chapitre : saisis d’abord un cours.",
                    ("vers-nouveau", "Saisir un cours"),
                    new_course::SECTION.id,
                    &self.state,
                    colors,
                ))
            })
            .child(div().child(options("types", "Type", colors, kinds)))
            .child(self.date.clone())
            .child(self.teacher.clone())
            .child(self.scale.clone())
            .child(self.coefficient.clone())
            .child(div().child(options("recu", "Ce que tu as reçu", colors, received)))
            .when(form.result == Received::Score, |el| {
                el.child(self.score.clone())
            })
            .child(
                row()
                    .child(Button::new("enregistrer", label, colors, submit).primary())
                    .child(Button::new("revenir", "Revenir à la liste", colors, back)),
            );
        div()
            .flex()
            .flex_col()
            .gap_5()
            .track_focus(&self.landing)
            .child(heading("titre", 1, title))
            .child(fields)
    }

    fn confirmation(
        &self,
        board: &ExamBoard,
        pending: &Pending,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let lines = pending
            .removed
            .iter()
            .enumerate()
            .map(|(rank, preparation)| {
                let chapter = chapter_title(board, &preparation.chapter);
                let state = labels::preparation_state(preparation, board.today);
                paragraph(("retiree", rank), format!("{chapter} : {state}."))
            });
        let cancels = pending.details.state == ExamState::Cancelled;
        let (action, label) = if cancels {
            ("Annulation", "Annuler le contrôle")
        } else {
            ("Modification", "Enregistrer la modification")
        };
        let (subject, chapters) = names(board, &pending.exam);
        let target = format!(
            "{action} de : {}, {}.",
            labels::exam(&pending.exam, &subject, &chapters),
            labels::long_date(pending.exam.details.date)
        );
        let round = self.round;
        let confirm = cx.listener(move |this, event: &ClickEvent, window, cx| {
            if !is_deliberate(event) || this.round != round {
                return;
            }
            if let Mode::Confirm(pending) = &this.mode {
                let (exam, details) = (pending.exam.clone(), pending.details.clone());
                let seen = pending.removed.clone();
                this.save(exam, details, &seen, window, cx);
            }
        });
        let back = cx.listener(|this, event: &ClickEvent, window, cx| {
            if is_first(event) {
                this.show(Mode::List, window, cx);
            }
        });
        let count = pending.removed.len();
        let what = if count > 1 {
            format!("{count} préparations seront retirées")
        } else {
            "1 préparation sera retirée".into()
        };
        let text = format!("Si tu confirmes, {what}. Aucun cours ni J ne change.");
        div()
            .id("confirmation")
            .role(Role::Group)
            .aria_label("Confirmation")
            .track_focus(&self.landing)
            .flex()
            .flex_col()
            .gap_5()
            .child(heading("titre", 1, "Des préparations seront retirées"))
            .child(paragraph("vise", target))
            .child(paragraph("effets", text))
            .child(panel(colors).children(lines))
            .child(
                row()
                    .child(Button::new(("confirmer", round), label, colors, confirm).primary())
                    .child(Button::new("renoncer", "Ne rien changer", colors, back)),
            )
    }

    fn proposal(&self, proposal: &Proposal, colors: Palette, cx: &mut Context<Self>) -> Div {
        let round = self.round;
        let accept = cx.listener(move |this, event: &ClickEvent, window, cx| {
            if is_deliberate(event) && this.round == round {
                this.accept(window, cx);
            }
        });
        let close = cx.listener(|this, event: &ClickEvent, window, cx| {
            if is_first(event) {
                this.show(Mode::List, window, cx);
            }
        });
        let offered = !proposal.is_empty();
        let accept = offered.then(|| {
            Button::new(
                ("accepter", round),
                "Accepter cette proposition",
                colors,
                accept,
            )
            .primary()
        });
        let refuse = if offered {
            "Refuser, ne rien changer"
        } else {
            "Revenir aux contrôles"
        };
        let date = labels::long_date(proposal.exam_date);
        let explained = if offered {
            "Rien ne change tant que tu n’acceptes pas. La proposition s’accepte ou se refuse \
             en entier."
        } else {
            "Rien de nouveau à ajouter."
        };
        div()
            .flex()
            .flex_col()
            .gap_5()
            .child(
                div()
                    .id("proposition")
                    .role(Role::Group)
                    .aria_label("Proposition de préparations")
                    .track_focus(&self.landing)
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(heading("titre", 1, "Préparations proposées"))
                    .child(paragraph("pour", format!("Pour le contrôle du {date}.")))
                    .child(paragraph("accord", explained)),
            )
            .child(preparations::contents(proposal, colors))
            .child(
                row()
                    .children(accept)
                    .child(Button::new("refuser", refuse, colors, close)),
            )
    }
}

fn chapter_title(board: &ExamBoard, id: &ChapterId) -> String {
    let mut chapters = board.subjects.iter().flat_map(|(_, chapters)| chapters);
    let found = chapters.find(|chapter| chapter.id == *id);
    found.map_or_else(String::new, |chapter| chapter.details.title.clone())
}

/// Nom de la matière et titres des chapitres d'un contrôle.
fn names<'a>(board: &'a ExamBoard, exam: &Exam) -> (String, Vec<&'a str>) {
    let subject = board
        .subjects
        .iter()
        .find(|(subject, _)| subject.id == exam.details.subject);
    let Some((subject, chapters)) = subject else {
        return (String::new(), Vec::new());
    };
    let chosen = chapters
        .iter()
        .filter(|chapter| exam.details.chapters.contains(&chapter.id))
        .map(|chapter| chapter.details.title.as_str());
    (subject.details.name.clone(), chosen.collect())
}

impl Render for Exams {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = self.state.read(cx).colors();
        for field in [
            &self.date,
            &self.teacher,
            &self.scale,
            &self.coefficient,
            &self.score,
        ] {
            field.update(cx, |field, cx| field.set_colors(colors, cx));
        }
        let board = match &self.board {
            Ok(board) => board,
            Err(cause) => {
                return div()
                    .flex()
                    .flex_col()
                    .gap_5()
                    .child(heading("titre", 1, SECTION.title))
                    .child(unreadable(cause.clone(), &self.state, colors));
            }
        };
        match &self.mode {
            Mode::List => self.list(board, colors, cx),
            Mode::Form(form) => self.form(board, form, colors, cx),
            Mode::Confirm(pending) => div().child(self.confirmation(board, pending, colors, cx)),
            Mode::Proposal(proposal) => self.proposal(proposal, colors, cx),
        }
    }
}
