//! Historique des J d'une matière, ou d'un de ses chapitres. Affiché par l'écran
//! Statistiques.
use super::{review::is_first, unreadable};
use crate::{
    labels,
    session::{Catalog, HistoryBoard},
    state::{AppState, Loaded},
    ui::{
        controls::{Button, heading, options, panel, paragraph},
        palette::Palette,
    },
};
use gpui::{ClickEvent, Context, Div, Entity, Subscription, Window, div, prelude::*};
use memora::domain::{
    course::ChapterId,
    cycle::Target,
    history::{Entry, Summary},
    subject::SubjectId,
};

pub struct HistoryView {
    state: Entity<AppState>,
    subject: Option<SubjectId>,
    chapter: Option<ChapterId>,
    board: Loaded<HistoryBoard>,
    revision: u64,
    _changes: Subscription,
}

impl HistoryView {
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let changes = cx.observe(&state, |this, state, cx| {
            if this.revision != state.read(cx).revision() {
                this.reload(cx);
            }
            cx.notify();
        });
        let mut view = Self {
            board: Err("".into()),
            subject: None,
            chapter: None,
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
        self.board =
            state.load_with(|s| s.history_board(self.subject.as_ref(), self.chapter.as_ref()));
        cx.notify();
    }

    fn pick(
        &mut self,
        subject: Option<SubjectId>,
        chapter: Option<ChapterId>,
        cx: &mut Context<Self>,
    ) {
        (self.subject, self.chapter) = (subject, chapter);
        self.reload(cx);
    }

    fn filters(&self, board: &HistoryBoard, colors: Palette, cx: &mut Context<Self>) -> Div {
        let subjects = board
            .catalog
            .iter()
            .enumerate()
            .map(|(rank, (subject, _))| {
                let id = subject.id.clone();
                let choose = cx.listener(move |this, event: &ClickEvent, _, cx| {
                    if is_first(event) {
                        this.pick(Some(id.clone()), None, cx);
                    }
                });
                let name = subject.details.name.clone();
                Button::new(("matiere", rank), name, colors, choose)
                    .option(board.subject.as_ref() == Some(&subject.id))
                    .icon(subject.details.icon.clone(), subject.details.color)
            });
        let subjects: Vec<_> = subjects.collect();
        let chapters = board
            .catalog
            .iter()
            .filter(|(s, _)| Some(&s.id) == board.subject.as_ref())
            .flat_map(|(_, chapters)| chapters)
            .map(|(c, _)| (Some(c.id.clone()), c.details.title.clone()));
        let chapters = std::iter::once((None, "Tous les chapitres".to_owned())).chain(chapters);
        let chapters = chapters.enumerate().map(|(rank, (id, title))| {
            let chosen = self.chapter == id;
            let subject = board.subject.clone();
            let choose = cx.listener(move |this, event: &ClickEvent, _, cx| {
                if is_first(event) {
                    this.pick(subject.clone(), id.clone(), cx);
                }
            });
            Button::new(("chapitre", rank), title, colors, choose).option(chosen)
        });
        let chapters: Vec<_> = chapters.collect();
        panel(colors)
            .child(div().child(options("matieres", "Matière", colors, subjects)))
            .child(div().child(options("chapitres", "Chapitre", colors, chapters)))
    }
}

/// Les agrégats du cœur, en toutes lettres.
fn summary(found: &Summary) -> Vec<String> {
    let mut lines = vec![
        format!(
            "Réussite au premier essai : {}.",
            labels::ratio(found.first)
        ),
        format!("Réussite, tous essais : {}.", labels::ratio(found.passed)),
        format!("Rattrapages réussis : {}.", labels::ratio(found.retries)),
        format!(
            "Score moyen déclaré : {}.",
            labels::mean_score(found.mean_score)
        ),
    ];
    if found.late.total > 0 {
        lines.push(format!(
            "En retard : {}, {} au total.",
            labels::ratio(found.late),
            labels::days(found.days_late)
        ));
    }
    lines.push(format!("Apprentissages (J0) : {}.", found.learnings));
    if found.lists.total > 0 {
        lines.push(format!(
            "Listes, dernière séance de chaque J : {}.",
            labels::ratio(found.lists)
        ));
    }
    lines
}

fn line(catalog: &Catalog, entry: &Entry) -> String {
    let chapter = catalog
        .iter()
        .flat_map(|(_, chapters)| chapters)
        .find(|(c, _)| c.id == entry.chapter);
    let title = chapter.map_or("", |(c, _)| c.details.title.as_str());
    let course = chapter
        .into_iter()
        .flat_map(|(_, courses)| courses)
        .find(|c| Some(&c.id) == entry.course.as_ref());
    let course = course.map_or_else(String::new, |c| {
        format!(" · cours du {}", labels::short_date(c.details.date))
    });
    let notion = match entry.target {
        Target::Notion(_) => " · une notion",
        _ => "",
    };
    let late = match entry.days_late() {
        Some(days) if days > 0 => format!(" En retard de {}.", labels::days(days)),
        _ => String::new(),
    };
    let list = entry.checklist.filter(|list| list.total > 0);
    let list = list.map_or_else(String::new, |list| {
        format!(" Notions cochées : {} sur {}.", list.count, list.total)
    });
    format!(
        "{} · {title}{course}{notion} · {}.{late}{list}",
        labels::capitalized(&labels::long_date(entry.attempt.date)),
        labels::attempt(&entry.attempt)
    )
}

impl Render for HistoryView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = self.state.read(cx).colors();
        let page = div().flex().flex_col().gap_5();
        let board = match &self.board {
            Ok(board) => board,
            Err(cause) => return page.child(unreadable(cause.clone(), &self.state, colors)),
        };
        if board.subject.is_none() {
            return page.child(paragraph(
                "sans-matiere",
                "Aucune matière pour l’instant : l’historique se remplit avec tes séances.",
            ));
        }
        let page = page.child(self.filters(board, colors, cx));
        if board.history.entries.is_empty() {
            return page.child(paragraph("vide", "Aucune séance terminée pour ce choix."));
        }
        let lines = |key: &'static str, texts: Vec<String>| {
            let texts = texts.into_iter().enumerate();
            texts.map(move |(rank, text)| paragraph((key, rank), text))
        };
        let steps = board.history.by_step();
        let steps = steps.iter().map(|(day, found)| {
            format!(
                "J{day} : premier essai {}, tous essais {}, score moyen {}.",
                labels::ratio(found.first),
                labels::ratio(found.passed),
                labels::mean_score(found.mean_score)
            )
        });
        let entries = board.history.entries.iter();
        let entries = entries.map(|entry| line(&board.catalog, entry)).collect();
        let steps: Vec<_> = steps.collect();
        page.child(
            panel(colors)
                .child(heading("titre-bilan", 2, "Bilan"))
                .children(lines("bilan", summary(&board.history.summary()))),
        )
        .when(!steps.is_empty(), |el| {
            el.child(
                panel(colors)
                    .child(heading("titre-paliers", 2, "Par palier, entretien compris"))
                    .children(lines("palier", steps)),
            )
        })
        .child(
            panel(colors)
                .child(heading("titre-seances", 2, "Séances, de la plus ancienne"))
                .children(lines("seance", entries)),
        )
    }
}
