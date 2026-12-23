//! Cartes et fiches : les deux bibliothèques filtrées par matière, chapitre, cours et
//! paquet, la lecture, les liaisons avec les cours, et la saisie des cartes.
use super::{
    FORM, Section, Submit,
    card::{CardViewer, Left},
    invite,
    review::is_first,
    row,
    sheet_form::{Done, SheetEditor, file_name},
    subjects, unreadable,
};
use crate::{
    files, labels, paths,
    session::Library,
    state::{AppState, Loaded},
    ui::{
        controls::{Button, back_to_top, focus_on, heading, options, panel, paragraph},
        palette::Palette,
        text_field::TextField,
    },
};
use gpui::{
    AnyElement, AppContext, ClickEvent, Context, Div, Entity, FocusHandle, Focusable,
    PathPromptOptions, Subscription, Task, Window, div, prelude::*,
};
use memora::domain::{
    cycle::Target,
    profile::Invalid,
    sheet::{MAX_FILE_BYTES, Sheet},
    subject::SubjectId,
    support::{Answer, Content, DeckId, Draft, Face, Filter, Kind, Segment, Support, SupportId},
};
use memora::usecases::sheets;
use std::{ops::Range, path::PathBuf};

pub const SECTION: Section = Section {
    id: "ecran-supports",
    title: "Cartes et fiches",
    order: 700,
    build: |state, window, cx| cx.new(|cx| Supports::new(state, window, cx)).into(),
};

enum Mode {
    List,
    /// L'abonnement vit avec la lecture.
    Read(Entity<CardViewer>, #[allow(dead_code)] Subscription),
    Form(Form),
    /// L'éditeur de fiche, et la lecture d'où il vient.
    Sheet(
        Entity<SheetEditor>,
        Option<(Vec<Support>, usize)>,
        #[allow(dead_code)] Subscription,
    ),
}

struct Form {
    /// Carte modifiée, sa version et son paquet. Absente d'une nouvelle carte.
    editing: Option<(SupportId, i64, Option<DeckId>)>,
    subject: SubjectId,
    cloze: bool,
    deck: Option<DeckId>,
    /// Cours liés à la création. Ensuite, ils se changent sur la carte.
    links: Vec<Target>,
    /// Lecture d'où vient la modification, et où elle ramène.
    origin: Option<(Vec<Support>, usize)>,
}

struct Supports {
    state: Entity<AppState>,
    library: Loaded<Library>,
    kind: Kind,
    filter: Filter,
    mode: Mode,
    front: Entity<TextField>,
    back: Entity<TextField>,
    text: Entity<TextField>,
    deck_name: Entity<TextField>,
    /// Ce qui vient de s'afficher : Tab repart de là.
    landing: FocusHandle,
    /// Support ouvert en dernier depuis la liste : le clavier revient sur son bouton.
    opened: Option<SupportId>,
    opener: FocusHandle,
    /// Dialogue de fichier ouvert, ou fichier en cours de lecture ou d'écriture.
    pending: Option<Task<()>>,
    revision: u64,
    _changes: Subscription,
}

/// Morceaux d'un texte dont les passages `gaps` sont masqués.
fn segments(text: &str, gaps: &[Range<usize>]) -> Vec<Segment> {
    let mut segments = Vec::new();
    let mut done = 0;
    for gap in gaps {
        if gap.start > done {
            segments.push(Segment::Text(text[done..gap.start].to_owned()));
        }
        segments.push(Segment::Hidden(text[gap.clone()].to_owned()));
        done = gap.end;
    }
    if done < text.len() {
        segments.push(Segment::Text(text[done..].to_owned()));
    }
    segments
}

/// Inverse de [`segments`].
fn masked(segments: &[Segment]) -> (String, Vec<Range<usize>>) {
    let mut text = String::new();
    let mut gaps = Vec::new();
    for segment in segments {
        match segment {
            Segment::Text(part) => text.push_str(part),
            Segment::Hidden(part) => {
                gaps.push(text.len()..text.len() + part.len());
                text.push_str(part);
            }
        }
    }
    (text, gaps)
}

/// Chapitres, cours et notions d'une matière, auxquels une carte ou une fiche peut se lier.
pub(super) fn targets(library: &Library, subject: &SubjectId) -> Vec<(Target, String)> {
    let mut targets = Vec::new();
    let found = library.catalog.iter().filter(|(s, _)| s.id == *subject);
    for (chapter, courses) in found.flat_map(|(_, chapters)| chapters) {
        let title = &chapter.details.title;
        targets.push((
            Target::Chapter(chapter.id.clone()),
            format!("Chapitre : {title}"),
        ));
        for course in courses {
            let name = course.details.title_in(&chapter.details);
            let date = labels::short_date(course.details.date);
            targets.push((
                Target::Course(course.id.clone()),
                format!("{name}, cours du {date}"),
            ));
            let notions = library.notions.iter();
            for notion in notions.filter(|n| n.course_id == course.id) {
                let title = &notion.details.title;
                targets.push((
                    Target::Notion(notion.id.clone()),
                    format!("Notion : {title} ({name}, {date})"),
                ));
            }
        }
    }
    targets
}

impl Supports {
    fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let changes = cx.observe_in(&state, window, |this, state, _, cx| {
            if this.revision != state.read(cx).revision() {
                this.reload(cx);
            }
            cx.notify();
        });
        let mut view = Self {
            library: Err("".into()),
            kind: Kind::Card,
            filter: Filter::default(),
            mode: Mode::List,
            front: cx.new(|cx| TextField::area("Recto", "", cx)),
            back: cx.new(|cx| TextField::area("Verso", "", cx)),
            text: cx.new(|cx| TextField::area("Texte entier", "", cx)),
            deck_name: cx.new(|cx| TextField::new("Nouveau paquet (facultatif)", "", cx)),
            landing: cx.focus_handle(),
            opened: None,
            opener: cx.focus_handle().tab_stop(true),
            pending: None,
            revision: 0,
            _changes: changes,
            state,
        };
        view.reload(cx);
        view
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        self.revision = state.revision();
        self.library = state.load_with(|s| s.library(self.kind, &self.filter));
        cx.notify();
    }

    fn show(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        // Un fichier en cours garde aussi l'écran.
        let typing = matches!(mode, Mode::Form(_) | Mode::Sheet(..)) || self.pending.is_some();
        self.state
            .update(cx, |state, _| state.hold(SECTION.id, typing));
        self.mode = mode;
        back_to_top(cx);
        self.landing.focus(window, cx);
        cx.notify();
    }

    fn refine(&mut self, kind: Kind, filter: Filter, cx: &mut Context<Self>) {
        self.kind = kind;
        self.filter = filter;
        self.reload(cx);
    }

    fn open(&mut self, rank: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(library) = &self.library else { return };
        let supports = library.supports.clone();
        if rank < supports.len() {
            self.opened = Some(supports[rank].id.clone());
            self.read(supports, rank, window, cx);
        }
    }

    fn read(
        &mut self,
        supports: Vec<Support>,
        rank: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let state = self.state.clone();
        let back = "Revenir à la liste";
        let viewer = cx.new(|cx| CardViewer::new(state, supports, rank, back, cx));
        let left = cx.subscribe_in(&viewer, window, |this, _, _: &Left, window, cx| {
            this.show(Mode::List, window, cx);
            if this.opened.is_some() {
                focus_on(&this.opener, window, cx);
            }
        });
        // Les liaisons affichées sous la carte suivent celle qu'on lit.
        cx.observe(&viewer, |_, _, cx| cx.notify()).detach();
        self.show(Mode::Read(viewer.clone(), left), window, cx);
        viewer.update(cx, |viewer, cx| {
            viewer.reload(cx);
            viewer.focus(window, cx);
        });
    }

    /// Quitte la saisie : vers la lecture d'où elle vient, sinon vers la liste.
    fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let origin = match &mut self.mode {
            Mode::Form(form) => form.origin.take(),
            _ => None,
        };
        match origin {
            Some((supports, rank)) => self.read(supports, rank, window, cx),
            None => self.show(Mode::List, window, cx),
        }
    }

    fn create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(library) = &self.library else { return };
        let first = library.catalog.first().map(|(s, _)| s.id.clone());
        let Some(subject) = self.filter.subject.clone().or(first) else {
            return;
        };
        for field in [&self.front, &self.back, &self.text, &self.deck_name] {
            field.update(cx, |field, cx| field.set_text("", cx));
        }
        let form = Form {
            editing: None,
            subject,
            cloze: false,
            deck: self.filter.deck.clone(),
            links: self.filter.within.iter().cloned().collect(),
            origin: None,
        };
        self.show(Mode::Form(form), window, cx);
        focus_on(&self.front.focus_handle(cx), window, cx);
    }

    /// Ouvre l'éditeur : une nouvelle fiche, ou celle qu'on lit.
    fn write_sheet(
        &mut self,
        shown: Option<&Support>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Ok(library) = &self.library else { return };
        let first = library.catalog.first().map(|(s, _)| s.id.clone());
        let subject = shown.map(|support| support.subject_id.clone());
        let Some(subject) = subject.or_else(|| self.filter.subject.clone()).or(first) else {
            return;
        };
        let origin = match &self.mode {
            Mode::Read(viewer, _) => Some(viewer.read(cx).position()),
            _ => None,
        };
        let opened = match shown {
            Some(support) => {
                let id = support.id.clone();
                let opened = self.state.update(cx, |state, cx| {
                    state.consult(cx, |session| session.open_sheet(&id))
                });
                let Ok(opened) = opened else { return };
                Some((id, opened))
            }
            None => None,
        };
        let links = match shown {
            Some(_) => Vec::new(),
            None => self.filter.within.iter().cloned().collect(),
        };
        let state = self.state.clone();
        let editor = cx.new(|cx| SheetEditor::new(state, subject, links, opened, cx));
        let done = cx.subscribe_in(&editor, window, |this, _, done: &Done, window, cx| {
            this.written(done.0.clone(), window, cx);
        });
        self.show(Mode::Sheet(editor.clone(), origin, done), window, cx);
        editor.update(cx, |editor, cx| editor.focus(window, cx));
    }

    /// L'éditeur se ferme : vers la lecture d'où il vient, ou la fiche enregistrée.
    fn written(&mut self, saved: Option<Support>, window: &mut Window, cx: &mut Context<Self>) {
        let origin = match &mut self.mode {
            Mode::Sheet(_, origin, _) => origin.take(),
            _ => None,
        };
        let shown = match (origin, saved) {
            (Some((mut supports, rank)), saved) => {
                if let Some((slot, saved)) = supports.get_mut(rank).zip(saved) {
                    *slot = saved;
                }
                Some((supports, rank))
            }
            (None, saved) => saved.map(|saved| (vec![saved], 0)),
        };
        match shown {
            Some((supports, rank)) => self.read(supports, rank, window, cx),
            None => self.show(Mode::List, window, cx),
        }
    }

    /// Le temps d'un fichier, l'écran est gardé : le changer n'abandonne rien.
    fn wait(&mut self, task: Task<()>, cx: &mut Context<Self>) {
        self.pending = Some(task);
        self.state
            .update(cx, |state, _| state.hold(SECTION.id, true));
        cx.notify();
    }

    fn settle(&mut self, cx: &mut Context<Self>) {
        self.pending = None;
        let typing = matches!(self.mode, Mode::Form(_) | Mode::Sheet(..));
        self.state
            .update(cx, |state, _| state.hold(SECTION.id, typing));
        cx.notify();
    }

    fn refuse(&self, reason: &str, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| state.refuse(reason, cx));
    }

    fn announce(&self, text: String, cx: &mut Context<Self>) {
        self.state
            .update(cx, |state, cx| state.announce(text, None, cx));
    }

    fn import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending.is_some() {
            return;
        }
        let Ok(library) = &self.library else { return };
        let only = match library.catalog.as_slice() {
            [(subject, _)] => Some(subject.id.clone()),
            _ => None,
        };
        let Some(subject) = self.filter.subject.clone().or(only) else {
            return self.refuse("choisis d’abord la matière où ranger la fiche", cx);
        };
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Importer cette fiche".into()),
        });
        let task = cx.spawn_in(window, async move |this, cx| {
            let read = match chosen.await {
                Ok(Ok(paths)) => match paths.and_then(|paths| paths.into_iter().next()) {
                    Some(path) => {
                        let work = cx.background_executor().spawn(async move {
                            let bytes = files::read(&path, MAX_FILE_BYTES)
                                .map_err(|refused| refused.reason())?;
                            Sheet::decode(&bytes).map_err(|cause| cause.to_string())
                        });
                        let limit = cx.background_executor().timer(files::PATIENCE);
                        let done = files::within(limit, work).await;
                        Some(done.unwrap_or_else(|| Err(files::TOO_LONG.into())))
                    }
                    None => None,
                },
                Ok(Err(cause)) => Some(Err(format!("le sélecteur de fichiers a échoué : {cause}"))),
                Err(_) => None,
            };
            let _ = this.update_in(cx, |this, window, cx| {
                this.settle(cx);
                match read {
                    Some(Ok(sheet)) => this.imported(&subject, sheet, window, cx),
                    Some(Err(reason)) => this.refuse(&reason, cx),
                    None => {}
                }
            });
        });
        self.wait(task, cx);
    }

    fn imported(
        &mut self,
        subject: &SubjectId,
        sheet: Sheet,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Lue pendant une sauvegarde, elle ne peut pas être gardée : le dire.
        if self.state.read(cx).desk().blocks_writes() {
            return self.refuse(
                "la fiche n’a pas été importée : recommence après la sauvegarde",
                cx,
            );
        }
        let created = self.state.update(cx, |state, cx| {
            state.run(cx, |session| session.create_sheet(subject, sheet, &[]))
        });
        if let Ok(created) = created {
            self.announce("Fiche importée.".into(), cx);
            // Une saisie commencée entre-temps reste à l'écran, et un autre écran
            // garde son clavier.
            let shown = self.state.read(cx).on_screen() == SECTION.id;
            if shown && matches!(self.mode, Mode::List) {
                self.read(vec![created], 0, window, cx);
            }
        }
    }

    fn export(&mut self, support: &Support, cx: &mut Context<Self>) {
        let Face::Sheet { title, .. } = &support.face else {
            return;
        };
        if self.pending.is_some() {
            return;
        }
        let folder = paths::home_dir().unwrap_or_default();
        let chosen = cx.prompt_for_new_path(&folder, Some(&file_name(title)));
        let id = support.id.clone();
        let task = cx.spawn(async move |this, cx| {
            let path = match chosen.await {
                Ok(Ok(path)) => Ok(path),
                Ok(Err(cause)) => Err(format!("le sélecteur de fichiers a échoué : {cause}")),
                Err(_) => Ok(None),
            };
            // La fiche telle qu'elle est quand le nom est choisi.
            let opened = this.update(cx, |this, cx| match path {
                Ok(Some(path)) => {
                    let state = this.state.read(cx);
                    match state.load_with(|s| s.open_sheet(&id)) {
                        Ok(opened) => Some((path, opened.sheet)),
                        Err(cause) => {
                            this.refuse(&cause, cx);
                            None
                        }
                    }
                }
                Ok(None) => None,
                Err(reason) => {
                    this.refuse(&reason, cx);
                    None
                }
            });
            let written = match opened {
                Ok(Some((path, sheet))) => Some(
                    cx.background_executor()
                        .spawn(async move {
                            let file = sheets::file(&sheet).map_err(|cause| cause.to_string())?;
                            files::write(&path, file.as_bytes())
                                .map(|()| path)
                                .map_err(|cause| cause.to_string())
                        })
                        .await,
                ),
                _ => None,
            };
            let _ = this.update(cx, |this, cx| {
                this.settle(cx);
                match written {
                    Some(Ok(path)) => {
                        this.announce(format!("Fiche exportée : {}", path.display()), cx);
                    }
                    Some(Err(cause)) => {
                        this.refuse(&format!("la fiche n’a pas été écrite : {cause}"), cx);
                    }
                    None => {}
                }
            });
        });
        self.wait(task, cx);
    }

    /// Ouvre la page A4 du cœur dans l'application par défaut, qui l'imprime.
    fn print(&mut self, support: &Support, cx: &mut Context<Self>) {
        if self.pending.is_some() {
            return;
        }
        let id = support.id.clone();
        let page = self.state.update(cx, |state, cx| {
            state.consult(cx, |session| session.print_sheet(&id))
        });
        let Ok(page) = page else { return };
        let Some(data) = self.state.read(cx).data_folder().map(PathBuf::from) else {
            return;
        };
        let task = cx.spawn(async move |this, cx| {
            let written = cx
                .background_executor()
                .spawn(async move { files::print_file(&data, &page.html()) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.settle(cx);
                match written {
                    Ok(path) => {
                        cx.open_with_system(&path);
                        this.announce(
                            format!(
                                "Fiche ouverte pour l’impression : imprime-la depuis l’application qui s’affiche. Fichier temporaire : {}. Memora le supprime à la prochaine impression, à sa fermeture ou à son prochain lancement.",
                                path.display()
                            ),
                            cx,
                        );
                    }
                    Err(cause) => {
                        this.refuse(&format!("la page à imprimer n’a pas été écrite : {cause}"), cx);
                    }
                }
            });
        });
        self.wait(task, cx);
    }

    /// Ouvrir la saisie montre ce que la carte cache : c'est demandé.
    fn edit(&mut self, support: &Support, window: &mut Window, cx: &mut Context<Self>) {
        let id = support.id.clone();
        let found = self.state.update(cx, |state, cx| {
            state.consult(cx, |session| session.reveal(&id))
        });
        let Ok(answer) = found else { return };
        let (front, back, text, gaps) = match (&support.face, answer) {
            (Face::Card { front }, Answer::Back(back)) => {
                (front.clone(), back, String::new(), Vec::new())
            }
            (Face::Cloze { .. }, Answer::Cloze(segments)) => {
                let (text, gaps) = masked(&segments);
                (String::new(), String::new(), text, gaps)
            }
            // Changée de forme entre-temps.
            _ => return self.show(Mode::List, window, cx),
        };
        let cloze = matches!(support.face, Face::Cloze { .. });
        self.front
            .update(cx, |field, cx| field.set_text(&front, cx));
        self.back.update(cx, |field, cx| field.set_text(&back, cx));
        self.text
            .update(cx, |field, cx| field.set_masked(&text, gaps, cx));
        self.deck_name
            .update(cx, |field, cx| field.set_text("", cx));
        let form = Form {
            editing: Some((support.id.clone(), support.version, support.deck_id.clone())),
            subject: support.subject_id.clone(),
            cloze,
            deck: support.deck_id.clone(),
            links: Vec::new(),
            origin: match &self.mode {
                Mode::Read(viewer, _) => Some(viewer.read(cx).position()),
                _ => None,
            },
        };
        self.show(Mode::Form(form), window, cx);
        let first = if cloze { &self.text } else { &self.front };
        focus_on(&first.focus_handle(cx), window, cx);
    }

    fn mask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.text.update(cx, |field, cx| field.mask_selection(cx)) {
            let reason = "sélectionne d’abord le texte à masquer, avec Maj et les flèches";
            self.state.update(cx, |state, cx| state.refuse(reason, cx));
        }
        self.text
            .update(cx, |field, cx| field.focus_caret(window, cx));
        cx.notify();
    }

    fn content(&self, cloze: bool, cx: &Context<Self>) -> Content {
        if cloze {
            let field = self.text.read(cx);
            Content::Cloze {
                segments: segments(&field.text(), field.gaps()),
            }
        } else {
            Content::Card {
                front: self.front.read(cx).text(),
                back: self.back.read(cx).text(),
            }
        }
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Mode::Form(form) = &self.mode else {
            return;
        };
        let (subject, cloze, links) = (form.subject.clone(), form.cloze, form.links.clone());
        let (editing, mut deck) = (form.editing.clone(), form.deck.clone());
        let content = self.content(cloze, cx);
        // Vérifié avant de créer le paquet : un refus n'écrit rien.
        if let Err(cause) = content.clone().normalized() {
            let cause: Invalid = cause;
            self.state
                .update(cx, |state, cx| state.refuse(&cause.to_string(), cx));
            return;
        }
        let name = self.deck_name.read(cx).text();
        if !name.trim().is_empty() {
            let created = self.state.update(cx, |state, cx| {
                state.run(cx, |session| session.create_deck(&subject, &name))
            });
            let Ok(created) = created else { return };
            // Retenu : un nouvel essai ne le crée pas deux fois.
            deck = Some(created.id);
            self.deck_name
                .update(cx, |field, cx| field.set_text("", cx));
            if let Mode::Form(form) = &mut self.mode {
                form.deck = deck.clone();
            }
        }
        let saved = self.state.update(cx, |state, cx| {
            state.run(cx, |session| match &editing {
                None => session.create_support(Draft {
                    subject_id: subject.clone(),
                    deck_id: deck.clone(),
                    content,
                    links,
                }),
                Some((id, version, placed)) => {
                    let saved = session.edit_support(id, *version, content)?;
                    if *placed == deck {
                        Ok(saved)
                    } else {
                        session.place_card(id, deck.as_ref())
                    }
                }
            })
        });
        match saved {
            Ok(support) => {
                let text = if editing.is_some() {
                    "Carte modifiée."
                } else {
                    "Carte ajoutée."
                };
                self.state
                    .update(cx, |state, cx| state.announce(text.into(), None, cx));
                let origin = match &mut self.mode {
                    Mode::Form(form) => form.origin.take(),
                    _ => None,
                };
                let (mut supports, rank) = origin.unwrap_or_else(|| (vec![support.clone()], 0));
                if let Some(shown) = supports.get_mut(rank) {
                    *shown = support;
                }
                self.read(supports, rank, window, cx);
            }
            Err(crate::session::Problem::Conflict) => self.outdated(cx),
            Err(_) => {}
        }
    }

    /// La saisie reste. Un second enregistrement, voulu, remplace l'autre version.
    fn outdated(&mut self, cx: &mut Context<Self>) {
        let Mode::Form(form) = &mut self.mode else {
            return;
        };
        let Some((id, version, placed)) = &mut form.editing else {
            return;
        };
        let state = self.state.read(cx);
        let Ok(latest) = state.load_with(|s| s.support(id)) else {
            return;
        };
        (*version, *placed) = (latest.version, latest.deck_id);
        let reason = "cette carte a été modifiée ailleurs. Enregistre de nouveau pour la \
                      remplacer par ta saisie, ou annule pour garder l’autre version";
        self.state.update(cx, |state, cx| state.refuse(reason, cx));
    }

    fn link(&mut self, id: &SupportId, target: &Target, linked: bool, cx: &mut Context<Self>) {
        let (id, target) = (id.clone(), target.clone());
        self.state.update(cx, |state, cx| {
            let _ = state.run(cx, |session| session.link(&id, &target, linked));
        });
    }

    /// Boutons d'un choix de filtre. Le premier le retire.
    #[allow(clippy::too_many_arguments)]
    fn choices<T: Clone + PartialEq + 'static>(
        &self,
        key: &'static str,
        any: &'static str,
        values: Vec<(T, String)>,
        chosen: Option<T>,
        apply: fn(&mut Filter, Option<T>),
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Vec<Button> {
        let all = std::iter::once((None, any.to_owned()));
        let values = values.into_iter().map(|(value, name)| (Some(value), name));
        let buttons = all.chain(values).enumerate().map(|(rank, (value, name))| {
            let selected = value == chosen;
            let choose = cx.listener(move |this, event: &ClickEvent, _, cx| {
                if is_first(event) {
                    let mut filter = this.filter.clone();
                    apply(&mut filter, value.clone());
                    this.refine(this.kind, filter, cx);
                }
            });
            Button::new((key, rank), name, colors, choose).option(selected)
        });
        buttons.collect()
    }

    fn filters(&self, library: &Library, colors: Palette, cx: &mut Context<Self>) -> Div {
        let kinds = [(Kind::Card, "Cartes"), (Kind::Sheet, "Fiches")];
        let kinds = kinds.into_iter().enumerate().map(|(rank, (kind, name))| {
            let choose = cx.listener(move |this, _: &ClickEvent, _, cx| {
                // Les fiches n'ont pas de paquet.
                let filter = Filter {
                    deck: None,
                    ..this.filter.clone()
                };
                this.refine(kind, filter, cx);
            });
            Button::new(("genre", rank), name, colors, choose).option(kind == self.kind)
        });
        let kinds: Vec<_> = kinds.collect();
        let subjects = library.catalog.iter();
        let subjects = subjects.map(|(s, _)| (s.id.clone(), s.details.name.clone()));
        let subjects = self.choices(
            "filtre-matiere",
            "Toutes les matières",
            subjects.collect(),
            self.filter.subject.clone(),
            |filter, subject| {
                *filter = Filter {
                    subject,
                    ..Filter::default()
                }
            },
            colors,
            cx,
        );
        let within = self.filter.subject.as_ref().map(|subject| {
            let targets = targets(library, subject);
            self.choices(
                "filtre-cours",
                "Tout",
                targets,
                self.filter.within.clone(),
                |filter, within| filter.within = within,
                colors,
                cx,
            )
        });
        let decks = library.decks.iter();
        let decks = decks.filter(|d| Some(&d.subject_id) == self.filter.subject.as_ref());
        let decks: Vec<_> = decks.map(|d| (d.id.clone(), d.name.clone())).collect();
        let decks = (self.kind == Kind::Card && !decks.is_empty()).then(|| {
            self.choices(
                "filtre-paquet",
                "Tous les paquets",
                decks,
                self.filter.deck.clone(),
                |filter, deck| filter.deck = deck,
                colors,
                cx,
            )
        });
        panel(colors)
            .child(div().child(options("genres", "Bibliothèque", colors, kinds)))
            .child(div().child(options("filtre-matieres", "Matière", colors, subjects)))
            .children(within.filter(|choices| choices.len() > 1).map(|choices| {
                div().child(options(
                    "filtre-liaisons",
                    "Chapitre, cours ou notion",
                    colors,
                    choices,
                ))
            }))
            .children(
                decks.map(|decks| div().child(options("filtre-paquets", "Paquet", colors, decks))),
            )
    }

    fn list(&self, library: &Library, colors: Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let create = cx.listener(|this, event: &ClickEvent, window, cx| {
            if is_first(event) {
                this.create(window, cx);
            }
        });
        let entries = library.supports.iter().enumerate().map(|(rank, support)| {
            let open = cx.listener(move |this, event: &ClickEvent, window, cx| {
                if is_first(event) {
                    this.open(rank, window, cx);
                }
            });
            let key = format!("support-{}", support.id.as_str());
            let button = Button::new(
                gpui::SharedString::from(key),
                labels::support(&support.face),
                colors,
                open,
            );
            if self.opened.as_ref() == Some(&support.id) {
                button.tracked(&self.opener)
            } else {
                button
            }
        });
        let entries: Vec<_> = entries.collect();
        let empty = match self.kind {
            _ if !entries.is_empty() => None,
            Kind::Card => Some("Aucune carte ici."),
            Kind::Sheet => Some("Aucune fiche ici."),
        };
        let add = match self.kind {
            Kind::Card => row()
                .child(Button::new("nouvelle-carte", "Nouvelle carte", colors, create).primary()),
            Kind::Sheet => {
                let write = cx.listener(|this, event: &ClickEvent, window, cx| {
                    if is_first(event) {
                        this.write_sheet(None, window, cx);
                    }
                });
                let import = cx.listener(|this, event: &ClickEvent, window, cx| {
                    if is_first(event) {
                        this.import(window, cx);
                    }
                });
                row()
                    .child(Button::new("nouvelle-fiche", "Nouvelle fiche", colors, write).primary())
                    .child(Button::new(
                        "importer",
                        "Importer une fiche…",
                        colors,
                        import,
                    ))
            }
        };
        vec![
            self.filters(library, colors, cx).into_any_element(),
            panel(colors)
                .child(add)
                .children(empty.map(|text| paragraph("vide", text)))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_start()
                        .gap_2()
                        .children(entries),
                )
                .into_any_element(),
        ]
    }

    /// Sous la carte lue : sa modification et les cours auxquels elle est liée.
    fn beside(
        &self,
        library: &Library,
        support: &Support,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let actions = if matches!(support.face, Face::Sheet { .. }) {
            let (written, exported, printed) = (support.clone(), support.clone(), support.clone());
            let edit = cx.listener(move |this, event: &ClickEvent, window, cx| {
                if is_first(event) {
                    this.write_sheet(Some(&written), window, cx);
                }
            });
            let export = cx.listener(move |this, event: &ClickEvent, _, cx| {
                if is_first(event) {
                    this.export(&exported, cx);
                }
            });
            let print = cx.listener(move |this, event: &ClickEvent, _, cx| {
                if is_first(event) {
                    this.print(&printed, cx);
                }
            });
            row()
                .child(Button::new("modifier", "Modifier la fiche", colors, edit))
                .child(Button::new(
                    "exporter",
                    "Exporter la fiche…",
                    colors,
                    export,
                ))
                .child(Button::new("imprimer", "Imprimer la fiche", colors, print))
        } else {
            let shown = support.clone();
            let edit = cx.listener(move |this, event: &ClickEvent, window, cx| {
                if is_first(event) {
                    this.edit(&shown, window, cx);
                }
            });
            row().child(
                Button::new("modifier", "Modifier la carte", colors, edit)
                    .spoken("Modifier la carte, ce qui montre son verso ou ses solutions"),
            )
        };
        let targets = targets(library, &support.subject_id);
        let links = targets
            .into_iter()
            .enumerate()
            .map(|(rank, (target, name))| {
                let linked = support.links.contains(&target);
                let id = support.id.clone();
                let toggle = cx.listener(move |this, event: &ClickEvent, _, cx| {
                    if is_first(event) {
                        this.link(&id, &target, !linked, cx);
                    }
                });
                Button::new(("liaison", rank), name, colors, toggle).check(linked)
            });
        let links: Vec<_> = links.collect();
        panel(colors)
            .child(actions)
            .child(heading("titre-liaisons", 2, "Cours liés"))
            .child(paragraph(
                "aide-liaisons",
                "Décocher retire seulement le lien : la carte ou la fiche reste dans ta \
                 bibliothèque.",
            ))
            .child(row().children(links))
    }

    fn form(&self, form: &Form, library: &Library, colors: Palette, cx: &mut Context<Self>) -> Div {
        let adding = form.editing.is_none();
        // La matière d'une carte ne change plus ensuite.
        let subjects = adding.then(|| {
            let subjects = library.catalog.iter().enumerate();
            let subjects = subjects.map(|(rank, (subject, _))| {
                let id = subject.id.clone();
                let choose = cx.listener(move |this, _: &ClickEvent, _, cx| {
                    if let Mode::Form(form) = &mut this.mode
                        && form.subject != id
                    {
                        form.subject = id.clone();
                        (form.deck, form.links) = (None, Vec::new());
                        cx.notify();
                    }
                });
                Button::new(
                    ("matiere", rank),
                    subject.details.name.clone(),
                    colors,
                    choose,
                )
                .option(subject.id == form.subject)
                .swatch(subject.details.color)
            });
            let subjects: Vec<_> = subjects.collect();
            options("matieres", "Matière", colors, subjects)
        });
        let shapes = [(false, "Recto et verso"), (true, "Texte à trous")];
        let shapes = shapes.into_iter().enumerate().map(|(rank, (cloze, name))| {
            let choose = cx.listener(move |this, _: &ClickEvent, _, cx| {
                if let Mode::Form(form) = &mut this.mode {
                    form.cloze = cloze;
                    cx.notify();
                }
            });
            Button::new(("forme", rank), name, colors, choose).option(cloze == form.cloze)
        });
        let shapes: Vec<_> = shapes.collect();
        let decks = library.decks.iter();
        let decks = decks.filter(|d| d.subject_id == form.subject);
        let decks = std::iter::once((None, "Aucun paquet".to_owned()))
            .chain(decks.map(|d| (Some(d.id.clone()), d.name.clone())));
        let decks = decks.enumerate().map(|(rank, (deck, name))| {
            let selected = deck == form.deck;
            let choose = cx.listener(move |this, _: &ClickEvent, _, cx| {
                if let Mode::Form(form) = &mut this.mode {
                    form.deck = deck.clone();
                    cx.notify();
                }
            });
            Button::new(("paquet", rank), name, colors, choose).option(selected)
        });
        let decks: Vec<_> = decks.collect();
        let links = adding.then(|| {
            let targets = targets(library, &form.subject);
            let links = targets
                .into_iter()
                .enumerate()
                .map(|(rank, (target, name))| {
                    let linked = form.links.contains(&target);
                    let toggle = cx.listener(move |this, event: &ClickEvent, _, cx| {
                        if let Mode::Form(form) = &mut this.mode
                            && is_first(event)
                        {
                            if form.links.contains(&target) {
                                form.links.retain(|t| *t != target);
                            } else {
                                form.links.push(target.clone());
                            }
                            cx.notify();
                        }
                    });
                    Button::new(("liaison", rank), name, colors, toggle).check(linked)
                });
            let links: Vec<_> = links.collect();
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(paragraph("titre-liaisons", "Cours liés (facultatif)"))
                .child(row().children(links))
        });
        let fields = if form.cloze {
            self.cloze(colors, cx)
        } else {
            div()
                .flex()
                .flex_col()
                .gap_4()
                .child(self.front.clone())
                .child(self.back.clone())
        };
        let save = cx.listener(|this, event: &ClickEvent, window, cx| {
            if is_first(event) {
                this.save(window, cx);
            }
        });
        let cancel = cx.listener(|this, event: &ClickEvent, window, cx| {
            if is_first(event) {
                this.cancel(window, cx);
            }
        });
        let title = if adding {
            "Nouvelle carte"
        } else {
            "Modifier la carte"
        };
        panel(colors)
            .key_context(FORM)
            .on_action(cx.listener(|this, _: &Submit, window, cx| this.save(window, cx)))
            .child(heading("titre-saisie", 2, title))
            .children(subjects)
            .child(options("formes", "Forme", colors, shapes))
            .child(fields)
            .child(options("paquets", "Paquet", colors, decks))
            .child(self.deck_name.clone())
            .children(links)
            .child(
                row()
                    .child(Button::new("enregistrer", "Enregistrer", colors, save).primary())
                    .child(Button::new("annuler", "Annuler", colors, cancel)),
            )
    }

    fn cloze(&self, colors: Palette, cx: &mut Context<Self>) -> Div {
        let mask = cx.listener(|this, event: &ClickEvent, window, cx| {
            if is_first(event) {
                this.mask(window, cx);
            }
        });
        let field = self.text.read(cx);
        let text = field.text();
        let gaps = field.gaps().iter().enumerate().map(|(rank, gap)| {
            let word = labels::excerpt(&text[gap.clone()]);
            let unmask = cx.listener(move |this, event: &ClickEvent, window, cx| {
                if is_first(event) {
                    this.text.update(cx, |field, cx| field.unmask(rank, cx));
                    this.text
                        .update(cx, |field, cx| field.focus_caret(window, cx));
                    cx.notify();
                }
            });
            Button::new(
                ("trou", rank),
                format!("Démasquer « {word} »"),
                colors,
                unmask,
            )
        });
        let gaps: Vec<_> = gaps.collect();
        let count = match gaps.len() {
            0 => "Aucun trou pour l’instant.".to_owned(),
            1 => "1 trou.".to_owned(),
            count => format!("{count} trous."),
        };
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(paragraph(
                "aide-trous",
                "Écris tout le texte, sélectionne un passage, puis masque-le. Les passages \
                 masqués sont surlignés et soulignés.",
            ))
            .child(self.text.clone())
            .child(row().child(Button::new("masquer", "Masquer la sélection", colors, mask)))
            .child(paragraph("nombre-trous", count))
            .child(row().children(gaps))
    }
}

impl Render for Supports {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = self.state.read(cx).colors();
        for field in [&self.front, &self.back, &self.text, &self.deck_name] {
            field.update(cx, |field, cx| field.set_colors(colors, cx));
        }
        let page = div()
            .flex()
            .flex_col()
            .gap_5()
            .track_focus(&self.landing)
            .child(heading("titre", 1, SECTION.title));
        let library = match &self.library {
            Ok(library) => library,
            Err(cause) => return page.child(unreadable(cause.clone(), &self.state, colors)),
        };
        if library.catalog.is_empty() {
            return page.child(invite(
                "Cartes et fiches se rangent par matière.",
                ("ajouter-matiere", "Ajouter une matière"),
                subjects::SECTION.id,
                &self.state,
                colors,
            ));
        }
        match &self.mode {
            Mode::List => page.children(self.list(library, colors, cx)),
            Mode::Read(viewer, _) => {
                let shown = viewer.read(cx).support().cloned();
                let viewer = viewer.clone();
                let beside = shown.map(|shown| self.beside(library, &shown, colors, cx));
                page.child(viewer).children(beside)
            }
            Mode::Form(form) => page.child(self.form(form, library, colors, cx)),
            Mode::Sheet(editor, ..) => page.child(editor.clone()),
        }
        .children(self.pending.is_some().then(|| {
            paragraph("fichier-en-cours", "Fichier en cours de traitement…")
                .text_color(colors.muted)
        }))
    }
}
