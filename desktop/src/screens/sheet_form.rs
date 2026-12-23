//! Éditeur d'une fiche en blocs : ajouter, écrire, mettre en forme, déplacer et retirer.
//! Rien n'est écrit avant « Enregistrer », et la fiche part entière, blocs inconnus compris.
use super::{
    FORM, Submit,
    review::is_first,
    row,
    sheet_view::{self, UNSUPPORTED},
    supports::{self, targets},
};
use crate::{
    files, labels, pictures,
    session::{Library, Problem},
    state::{AppState, Loaded},
    ui::{
        controls::{Button, focus_on, heading, options, panel, paragraph},
        palette::Palette,
        text_field::TextField,
    },
};
use gpui::{
    AppContext, ClickEvent, Context, Div, Entity, EventEmitter, Focusable, Image,
    PathPromptOptions, Role, SharedString, Stateful, Task, Window, div, prelude::*,
};
use memora::domain::{
    cycle::Target,
    sheet::{Block, Figure, Font, MAX_PICTURES, Picture, Sheet, Span, Unknown},
    subject::SubjectId,
    support::{Filter, Kind, Support, SupportId},
};
use memora::usecases::sheets::Opened;
use std::{path::PathBuf, sync::Arc};

/// Pictogrammes dessinés par le cœur, et leur nom à l'écran.
const PICTOGRAMS: [(&str, &str); 6] = [
    ("attention", "Attention"),
    ("important", "Important"),
    ("idee", "Idée"),
    ("question", "Question"),
    ("valide", "Validé"),
    ("fleche", "Flèche"),
];

/// L'éditeur se ferme, avec la fiche enregistrée le cas échéant.
pub struct Done(pub Option<Support>);

impl EventEmitter<Done> for SheetEditor {}

type Field = Entity<TextField>;

enum Part {
    Heading {
        level: u8,
        text: Field,
    },
    Text(Field),
    Example(Field),
    Definition {
        term: Field,
        text: Field,
    },
    Figure {
        schema: bool,
        picture: Picture,
        shown: Arc<Image>,
        alt: Field,
        caption: Field,
    },
    Pictogram {
        name: String,
        label: Field,
    },
    Unknown(Unknown),
}

impl Part {
    fn title(&self) -> &'static str {
        match self {
            Self::Heading { .. } => "Titre",
            Self::Text(_) => "Texte",
            Self::Example(_) => "Exemple",
            Self::Definition { .. } => "Définition",
            Self::Figure { schema: true, .. } => "Schéma",
            Self::Figure { .. } => "Illustration",
            Self::Pictogram { .. } => "Pictogramme",
            Self::Unknown(_) => "Bloc non pris en charge",
        }
    }

    /// Premier champ où écrire.
    fn first(&self) -> Option<&Field> {
        match self {
            Self::Heading { text, .. } | Self::Text(text) | Self::Example(text) => Some(text),
            Self::Definition { term, .. } => Some(term),
            Self::Figure { alt, .. } => Some(alt),
            Self::Pictogram { label, .. } => Some(label),
            Self::Unknown(_) => None,
        }
    }

    fn fields(&self) -> Vec<&Field> {
        match self {
            Self::Definition { term, text } => vec![term, text],
            Self::Figure { alt, caption, .. } => vec![alt, caption],
            other => other.first().into_iter().collect(),
        }
    }

    fn block(&self, cx: &Context<SheetEditor>) -> Block {
        let spans = |field: &Field| field.read(cx).spans();
        let text = |field: &Field| field.read(cx).text();
        match self {
            Self::Heading { level, text } => Block::Heading {
                level: *level,
                text: spans(text),
            },
            Self::Text(field) => Block::Text(spans(field)),
            Self::Example(field) => Block::Example(spans(field)),
            Self::Definition { term, text } => Block::Definition {
                term: spans(term),
                text: spans(text),
            },
            Self::Figure {
                schema,
                picture,
                alt,
                caption,
                ..
            } => {
                let figure = Figure {
                    picture: picture.clone(),
                    alt: text(alt),
                    caption: text(caption),
                };
                if *schema {
                    Block::Schema(figure)
                } else {
                    Block::Illustration(figure)
                }
            }
            Self::Pictogram { name, label } => Block::Pictogram {
                name: name.clone(),
                label: text(label),
            },
            Self::Unknown(unknown) => Block::Unknown(unknown.clone()),
        }
    }
}

/// Image demandée au système : un nouveau bloc, ou le remplacement de celle d'un bloc.
#[derive(Clone, Copy)]
enum Wanted {
    Illustration,
    Schema,
    Replace(usize),
}

pub struct SheetEditor {
    state: Entity<AppState>,
    /// De quoi choisir la matière et les cours d'une nouvelle fiche.
    library: Loaded<Library>,
    /// Fiche modifiée et la version ouverte. Absente d'une nouvelle.
    editing: Option<(SupportId, i64)>,
    subject: SubjectId,
    links: Vec<Target>,
    title: Field,
    /// Chaque bloc garde son numéro quand il se déplace : le clavier le suit.
    blocks: Vec<(usize, Part)>,
    next: usize,
    /// Image en cours de choix ou de réduction.
    pending: Option<Task<()>>,
}

impl SheetEditor {
    pub fn new(
        state: Entity<AppState>,
        subject: SubjectId,
        links: Vec<Target>,
        opened: Option<(SupportId, Opened)>,
        cx: &mut Context<Self>,
    ) -> Self {
        let library = state
            .read(cx)
            .load_with(|s| s.library(Kind::Sheet, &Filter::default()));
        let (editing, sheet) = match opened {
            Some((id, opened)) => (Some((id, opened.version)), Some(opened.sheet)),
            None => (None, None),
        };
        let title = sheet.as_ref().map_or("", |sheet| &sheet.title);
        let title = cx.new(|cx| TextField::new("Titre de la fiche", title, cx));
        let mut editor = Self {
            state,
            library,
            editing,
            subject,
            links,
            title,
            blocks: Vec::new(),
            next: 0,
            pending: None,
        };
        for block in sheet.into_iter().flat_map(|sheet| sheet.blocks) {
            let part = Self::part(block, cx);
            editor.push(part);
        }
        cx.on_release(|this, cx| {
            for (_, part) in &this.blocks {
                if let Part::Figure { shown, .. } = part {
                    sheet_view::forget(shown.clone(), cx);
                }
            }
        })
        .detach();
        editor
    }

    pub fn focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        focus_on(&self.title.focus_handle(cx), window, cx);
    }

    fn push(&mut self, part: Part) -> usize {
        self.next += 1;
        self.blocks.push((self.next, part));
        self.next
    }

    fn rich(label: &'static str, spans: &[Span], cx: &mut Context<Self>) -> Field {
        let field = cx.new(|cx| TextField::rich(label, spans, cx));
        // Les boutons de mise en forme suivent la sélection.
        cx.observe(&field, |_, _, cx| cx.notify()).detach();
        field
    }

    fn line(label: &'static str, text: &str, cx: &mut Context<Self>) -> Field {
        cx.new(|cx| TextField::new(label, text, cx))
    }

    fn figure(
        schema: bool,
        picture: Picture,
        figure: (&str, &str),
        cx: &mut Context<Self>,
    ) -> Part {
        Part::Figure {
            schema,
            shown: sheet_view::image(&picture),
            picture,
            alt: Self::line("Description de l’image (lue à sa place)", figure.0, cx),
            caption: Self::line("Légende (facultative)", figure.1, cx),
        }
    }

    fn part(block: Block, cx: &mut Context<Self>) -> Part {
        match block {
            Block::Heading { level, text } => Part::Heading {
                level,
                text: Self::rich("Intertitre", &text, cx),
            },
            Block::Text(text) => Part::Text(Self::rich("Texte", &text, cx)),
            Block::Example(text) => Part::Example(Self::rich("Exemple", &text, cx)),
            Block::Definition { term, text } => Part::Definition {
                term: Self::rich("Terme (facultatif)", &term, cx),
                text: Self::rich("Définition", &text, cx),
            },
            Block::Illustration(value) => {
                let written = (value.alt.as_str(), value.caption.as_str());
                Self::figure(false, value.picture, written, cx)
            }
            Block::Schema(value) => {
                let written = (value.alt.as_str(), value.caption.as_str());
                Self::figure(true, value.picture, written, cx)
            }
            Block::Pictogram { name, label } => Part::Pictogram {
                name,
                label: Self::line("Libellé du pictogramme", &label, cx),
            },
            Block::Unknown(unknown) => Part::Unknown(unknown),
        }
    }

    fn add(&mut self, block: Block, window: &mut Window, cx: &mut Context<Self>) {
        let part = Self::part(block, cx);
        self.push(part);
        self.focus_block(self.blocks.len() - 1, window, cx);
    }

    fn focus_block(&mut self, rank: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(field) = self.blocks.get(rank).and_then(|(_, part)| part.first()) {
            focus_on(&field.focus_handle(cx), window, cx);
        }
        cx.notify();
    }

    fn rank(&self, key: usize) -> Option<usize> {
        self.blocks.iter().position(|(k, _)| *k == key)
    }

    fn refuse(&self, reason: &str, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| state.refuse(reason, cx));
    }

    fn choose_picture(&mut self, wanted: Wanted, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending.is_some() {
            return;
        }
        let pictures = self.blocks.iter();
        let count = pictures
            .filter(|(_, part)| matches!(part, Part::Figure { .. }))
            .count();
        if !matches!(wanted, Wanted::Replace(_)) && count >= MAX_PICTURES {
            return self.refuse("une fiche a douze images au plus", cx);
        }
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Ajouter cette image".into()),
        });
        self.pending = Some(cx.spawn_in(window, async move |this, cx| {
            let found: Result<Option<PathBuf>, String> = match chosen.await {
                Ok(Ok(paths)) => Ok(paths.and_then(|paths| paths.into_iter().next())),
                Ok(Err(cause)) => Err(format!("le sélecteur de fichiers a échoué : {cause}")),
                Err(_) => Ok(None),
            };
            let prepared = match found {
                Ok(None) => None,
                Ok(Some(path)) => {
                    let work = cx.background_executor().spawn(async move {
                        let bytes = files::read(&path, pictures::MAX_SOURCE_BYTES)
                            .map_err(|refused| refused.reason())?;
                        pictures::prepare(&bytes).map_err(str::to_owned)
                    });
                    let limit = cx.background_executor().timer(files::PATIENCE);
                    let done = files::within(limit, work).await;
                    Some(done.unwrap_or_else(|| Err(files::TOO_LONG.into())))
                }
                Err(reason) => Some(Err(reason)),
            };
            let _ = this.update_in(cx, |this, window, cx| {
                this.pending = None;
                match prepared {
                    Some(Ok(picture)) => this.place(wanted, picture, window, cx),
                    Some(Err(reason)) => this.refuse(&reason, cx),
                    None => {}
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn place(
        &mut self,
        wanted: Wanted,
        picture: Picture,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match wanted {
            Wanted::Illustration | Wanted::Schema => {
                let schema = matches!(wanted, Wanted::Schema);
                let part = Self::figure(schema, picture, ("", ""), cx);
                self.push(part);
                if self.state.read(cx).on_screen() == supports::SECTION.id {
                    self.focus_block(self.blocks.len() - 1, window, cx);
                }
            }
            // Retiré entre-temps, il n'attend plus rien.
            Wanted::Replace(key) => {
                let Some(rank) = self.rank(key) else { return };
                if let Part::Figure {
                    picture: kept,
                    shown,
                    ..
                } = &mut self.blocks[rank].1
                {
                    let replaced = std::mem::replace(shown, sheet_view::image(&picture));
                    sheet_view::forget(replaced, cx);
                    *kept = picture;
                }
            }
        }
    }

    fn sheet(&self, cx: &Context<Self>) -> Sheet {
        Sheet {
            title: self.title.read(cx).text(),
            blocks: self.blocks.iter().map(|(_, part)| part.block(cx)).collect(),
        }
    }

    /// Le bloc fautif est nommé : le cœur vérifie la fiche entière.
    fn check(sheet: &Sheet, titles: &[&str]) -> Result<(), String> {
        for (rank, (block, title)) in sheet.blocks.iter().zip(titles).enumerate() {
            let alone = Sheet {
                title: "-".into(),
                blocks: vec![block.clone()],
            };
            if let Err(cause) = alone.normalized() {
                return Err(format!("bloc {} ({title}) : {cause}", rank + 1));
            }
        }
        let checked = sheet.clone().normalized();
        checked.map(drop).map_err(|cause| cause.to_string())
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        if self.pending.is_some() {
            return self.refuse("attends que l’image soit prête", cx);
        }
        let sheet = self.sheet(cx);
        let titles: Vec<_> = self.blocks.iter().map(|(_, part)| part.title()).collect();
        if let Err(reason) = Self::check(&sheet, &titles) {
            return self.refuse(&reason, cx);
        }
        let (editing, subject, links) = (&self.editing, &self.subject, &self.links);
        let saved = self.state.update(cx, |state, cx| {
            state.run(cx, |session| match editing {
                None => session.create_sheet(subject, sheet, links),
                Some((id, version)) => session.save_sheet(id, *version, sheet),
            })
        });
        match saved {
            Ok(support) => {
                let text = if self.editing.is_some() {
                    "Fiche modifiée."
                } else {
                    "Fiche ajoutée."
                };
                self.state
                    .update(cx, |state, cx| state.announce(text.into(), None, cx));
                cx.emit(Done(Some(support)));
            }
            Err(Problem::Conflict) => self.outdated(cx),
            Err(_) => {}
        }
    }

    /// La saisie reste. Un second enregistrement, voulu, remplace l'autre version.
    fn outdated(&mut self, cx: &mut Context<Self>) {
        let Some((id, version)) = &mut self.editing else {
            return;
        };
        let state = self.state.read(cx);
        let Ok(latest) = state.load_with(|s| s.support(id)) else {
            return;
        };
        *version = latest.version;
        self.refuse(
            "cette fiche a été modifiée ailleurs. Enregistre de nouveau pour la remplacer par \
             ta saisie, ou annule pour garder l’autre version",
            cx,
        );
    }

    /// Change le gras (0), le surlignage (1) ou la police (2) de la sélection.
    fn restyle(&self, field: &Field, change: u8, window: &mut Window, cx: &mut Context<Self>) {
        let done = field.update(cx, |field, cx| {
            let common = field.selection_format();
            let font = match common.font {
                Font::Sans => Font::Serif,
                Font::Serif => Font::Mono,
                Font::Mono => Font::Sans,
            };
            let done = field.format(
                |format| match change {
                    0 => format.bold = !common.bold,
                    1 => format.highlight = !common.highlight,
                    _ => format.font = font,
                },
                cx,
            );
            // La sélection reste : on enchaîne gras puis surlignage.
            field.focus_caret(window, cx);
            done
        });
        if !done {
            let reason = "sélectionne d’abord le texte à mettre en forme, avec Maj et les flèches";
            self.refuse(reason, cx);
        }
        cx.notify();
    }

    /// Gras, surlignage et police de la sélection d'un champ.
    fn formatting(
        &self,
        key: (usize, usize),
        field: &Field,
        name: String,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let format = field.read(cx).selection_format();
        let id = |action: &str| SharedString::from(format!("{action}-{}-{}", key.0, key.1));
        let font = match format.font {
            Font::Sans => "sans empattement",
            Font::Serif => "avec empattements",
            Font::Mono => "à chasse fixe",
        };
        let [bold, highlight, next_font] = [0_u8, 1, 2].map(|change| {
            let field = field.clone();
            cx.listener(move |this: &mut Self, event: &ClickEvent, window, cx| {
                if is_first(event) {
                    this.restyle(&field, change, window, cx);
                }
            })
        });
        row()
            .child(
                Button::new(id("gras"), "Gras", colors, bold)
                    .spoken(format!("Gras, {name}"))
                    .check(format.bold),
            )
            .child(
                Button::new(id("surligner"), "Surligné", colors, highlight)
                    .spoken(format!("Surligné, {name}"))
                    .check(format.highlight),
            )
            .child(
                Button::new(id("police"), format!("Police : {font}"), colors, next_font)
                    .spoken(format!("Police : {font}, {name}")),
            )
    }

    fn block(&self, rank: usize, colors: Palette, cx: &mut Context<Self>) -> Stateful<Div> {
        let (key, part) = &self.blocks[rank];
        let key = *key;
        let name = format!("bloc {}", rank + 1);
        let title = format!("Bloc {} : {}", rank + 1, part.title());
        let mut body = panel(colors)
            .id(("bloc", key))
            .role(Role::Group)
            .aria_label(title.clone())
            .child(
                div()
                    .id(("titre-bloc", key))
                    .role(Role::Heading)
                    .aria_level(3)
                    .aria_label(title.clone())
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(gpui::Text::new_inaccessible(title.into())),
            );
        match part {
            Part::Heading { level, text } => {
                let levels = (1..=3_u8).map(|choice| {
                    let choose = cx.listener(move |this, _: &ClickEvent, _, cx| {
                        let found = this.blocks.iter_mut().find(|(k, _)| *k == key);
                        if let Some((_, Part::Heading { level, .. })) = found {
                            *level = choice;
                            cx.notify();
                        }
                    });
                    let id = SharedString::from(format!("niveau-{key}-{choice}"));
                    Button::new(id, format!("Niveau {choice}"), colors, choose)
                        .spoken(format!("Niveau {choice}, {name}"))
                        .option(choice == *level)
                });
                let levels: Vec<_> = levels.collect();
                body = body
                    .child(options("niveaux", "Niveau du titre", colors, levels))
                    .child(text.clone())
                    .child(self.formatting((key, 0), text, name.clone(), colors, cx));
            }
            Part::Text(text) | Part::Example(text) => {
                body = body.child(text.clone()).child(self.formatting(
                    (key, 0),
                    text,
                    name.clone(),
                    colors,
                    cx,
                ));
            }
            Part::Definition { term, text } => {
                let of = |what: &str| format!("{what} du {name}");
                body = body
                    .child(term.clone())
                    .child(self.formatting((key, 0), term, of("terme"), colors, cx))
                    .child(text.clone())
                    .child(self.formatting((key, 1), text, of("définition"), colors, cx));
            }
            Part::Figure {
                shown,
                alt,
                caption,
                ..
            } => {
                let replace = cx.listener(move |this, event: &ClickEvent, window, cx| {
                    if is_first(event) {
                        this.choose_picture(Wanted::Replace(key), window, cx);
                    }
                });
                let description = alt.read(cx).text();
                body = body
                    .child(sheet_view::picture(key, shown, &description, colors))
                    .child(alt.clone())
                    .child(caption.clone())
                    .child(
                        row().child(
                            Button::new(("remplacer", key), "Changer d’image…", colors, replace)
                                .spoken(format!("Changer l’image du {name}")),
                        ),
                    );
            }
            Part::Pictogram { name: kept, label } => {
                let choices = PICTOGRAMS.iter().enumerate().map(|(at, (glyph, shown))| {
                    let choose = cx.listener(move |this, _: &ClickEvent, _, cx| {
                        let found = this.blocks.iter_mut().find(|(k, _)| *k == key);
                        if let Some((_, Part::Pictogram { name, .. })) = found {
                            *name = (*glyph).to_owned();
                            cx.notify();
                        }
                    });
                    let id = SharedString::from(format!("dessin-{key}-{at}"));
                    Button::new(id, *shown, colors, choose)
                        .spoken(format!("{shown}, {name}"))
                        .option(kept == glyph)
                });
                let choices: Vec<_> = choices.collect();
                body = body
                    .child(options("dessins", "Dessin", colors, choices))
                    .child(label.clone());
            }
            Part::Unknown(_) => {
                body = body.child(paragraph(("inconnu", key), UNSUPPORTED));
            }
        }
        let moving = |to: isize| {
            cx.listener(move |this: &mut Self, event: &ClickEvent, _, cx| {
                let Some(from) = this.rank(key) else { return };
                let to = from.checked_add_signed(to);
                if let Some(to) = to.filter(|to| is_first(event) && *to < this.blocks.len()) {
                    this.blocks.swap(from, to);
                    cx.notify();
                }
            })
        };
        let remove = cx.listener(move |this, event: &ClickEvent, window, cx| {
            let Some(rank) = this.rank(key) else { return };
            if is_first(event) {
                if let (_, Part::Figure { shown, .. }) = this.blocks.remove(rank) {
                    sheet_view::forget(shown, cx);
                }
                // Le clavier reste à la même hauteur de la fiche.
                if this.blocks.is_empty() {
                    this.focus(window, cx);
                } else {
                    this.focus_block(rank.min(this.blocks.len() - 1), window, cx);
                }
                cx.notify();
            }
        });
        let up = Button::new(("monter", key), "Monter", colors, moving(-1))
            .spoken(format!("Monter le {name}"));
        let down = Button::new(("descendre", key), "Descendre", colors, moving(1))
            .spoken(format!("Descendre le {name}"));
        body.child(
            row().child(up).child(down).child(
                Button::new(("retirer", key), "Retirer", colors, remove)
                    .spoken(format!("Retirer le {name}")),
            ),
        )
    }

    fn additions(&self, colors: Palette, cx: &mut Context<Self>) -> Div {
        let empty = || vec![Span::plain("")];
        let text_blocks: [(&str, &str, Block); 5] = [
            (
                "ajouter-titre",
                "Titre",
                Block::Heading {
                    level: 1,
                    text: empty(),
                },
            ),
            ("ajouter-texte", "Texte", Block::Text(empty())),
            (
                "ajouter-definition",
                "Définition",
                Block::Definition {
                    term: empty(),
                    text: empty(),
                },
            ),
            ("ajouter-exemple", "Exemple", Block::Example(empty())),
            (
                "ajouter-pictogramme",
                "Pictogramme",
                Block::Pictogram {
                    name: PICTOGRAMS[0].0.into(),
                    label: String::new(),
                },
            ),
        ];
        let buttons = text_blocks.into_iter().map(|(id, name, block)| {
            let add = cx.listener(move |this, event: &ClickEvent, window, cx| {
                if is_first(event) {
                    this.add(block.clone(), window, cx);
                }
            });
            Button::new(id, name, colors, add).spoken(format!("Ajouter un bloc : {name}"))
        });
        let buttons: Vec<_> = buttons.collect();
        let pictures = [
            (
                "ajouter-illustration",
                "Illustration…",
                Wanted::Illustration,
            ),
            ("ajouter-schema", "Schéma…", Wanted::Schema),
        ];
        let pictures = pictures.into_iter().map(|(id, name, wanted)| {
            let add = cx.listener(move |this, event: &ClickEvent, window, cx| {
                if is_first(event) {
                    this.choose_picture(wanted, window, cx);
                }
            });
            Button::new(id, name, colors, add).spoken(format!("Ajouter un bloc : {name}"))
        });
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(paragraph("ajouts", "Ajouter un bloc"))
            .child(row().children(buttons).children(pictures))
            .children(self.pending.is_some().then(|| {
                paragraph("preparation", "Préparation de l’image…").text_color(colors.muted)
            }))
    }

    /// Matière et cours d'une nouvelle fiche.
    fn place_of(&self, colors: Palette, cx: &mut Context<Self>) -> Option<Div> {
        let library = self.library.as_ref().ok()?;
        let subjects = library.catalog.iter().enumerate();
        let subjects = subjects.map(|(rank, (subject, _))| {
            let id = subject.id.clone();
            let choose = cx.listener(move |this, _: &ClickEvent, _, cx| {
                if this.subject != id {
                    this.subject = id.clone();
                    this.links.clear();
                    cx.notify();
                }
            });
            let name = subject.details.name.clone();
            Button::new(("matiere", rank), name, colors, choose)
                .option(subject.id == self.subject)
                .swatch(subject.details.color)
        });
        let subjects: Vec<_> = subjects.collect();
        let links = targets(library, &self.subject).into_iter().enumerate();
        let links = links.map(|(rank, (target, name))| {
            let linked = self.links.contains(&target);
            let toggle = cx.listener(move |this, event: &ClickEvent, _, cx| {
                if is_first(event) {
                    if this.links.contains(&target) {
                        this.links.retain(|t| *t != target);
                    } else {
                        this.links.push(target.clone());
                    }
                    cx.notify();
                }
            });
            Button::new(("liaison", rank), name, colors, toggle).check(linked)
        });
        let links: Vec<_> = links.collect();
        Some(
            div()
                .flex()
                .flex_col()
                .gap_4()
                .child(options("matieres", "Matière", colors, subjects))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(paragraph("titre-liaisons", "Cours liés (facultatif)"))
                        .child(row().children(links)),
                ),
        )
    }
}

impl Render for SheetEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = self.state.read(cx).colors();
        let fields = self.blocks.iter().flat_map(|(_, part)| part.fields());
        let fields: Vec<_> = fields.cloned().chain([self.title.clone()]).collect();
        for field in fields {
            field.update(cx, |field, cx| field.set_colors(colors, cx));
        }
        let adding = self.editing.is_none();
        let place = adding.then(|| self.place_of(colors, cx)).flatten();
        let mut blocks = Vec::new();
        for rank in 0..self.blocks.len() {
            blocks.push(self.block(rank, colors, cx));
        }
        let save = cx.listener(|this, event: &ClickEvent, _, cx| {
            if is_first(event) {
                this.save(cx);
            }
        });
        let cancel = cx.listener(|_, event: &ClickEvent, _, cx| {
            if is_first(event) {
                cx.emit(Done(None));
            }
        });
        let title = if adding {
            "Nouvelle fiche"
        } else {
            "Modifier la fiche"
        };
        let count = match blocks.len() {
            0 => "Aucun bloc pour l’instant.".to_owned(),
            1 => "1 bloc.".to_owned(),
            count => format!("{count} blocs."),
        };
        div()
            .flex()
            .flex_col()
            .gap_4()
            .key_context(FORM)
            .on_action(cx.listener(|this, _: &Submit, _, cx| this.save(cx)))
            .child(heading("titre-saisie", 2, title))
            .children(place)
            .child(self.title.clone())
            .child(paragraph("nombre-blocs", count))
            .children(blocks)
            .child(self.additions(colors, cx))
            .child(
                row()
                    .child(Button::new("enregistrer", "Enregistrer", colors, save).primary())
                    .child(Button::new("annuler", "Annuler", colors, cancel)),
            )
    }
}

/// Nom proposé pour le fichier d'une fiche : son titre, sans ce qu'un système refuse.
pub fn file_name(title: &str) -> String {
    let kept: String = labels::excerpt(title)
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
        .collect();
    let kept = kept.trim();
    let kept = if kept.is_empty() { "fiche" } else { kept };
    format!("{kept}.memora.json")
}
