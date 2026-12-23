//! Champ de texte, d'une ligne ou de plusieurs (voir `area`).
//!
//! Adapté de `examples/input.rs` de GPUI 0.3.0, Copyright 2022-2025 Zed
//! Industries, Inc., licence Apache-2.0 (voir `desktop/licenses/GPUI-APACHE-2.0`).
//! Modifié pour Memora : libellé, accessibilité, défilement horizontal, couleurs.
use super::{
    controls::{caption, reveal_on_focus, ring},
    palette::{Palette, palette},
};
use gpui::{
    App, Bounds, ClipboardItem, ContentMask, Context, CursorStyle, ElementId, ElementInputHandler,
    Entity, EntityInputHandler, FocusHandle, Focusable, GlobalElementId, KeyBinding, LayoutId,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Role, ShapedLine,
    SharedString, Style, TextRun, UTF16Selection, UnderlineStyle, Window, actions, div, fill,
    point, prelude::*, px, relative, rems, size,
};
use memora::domain::preferences::Theme;
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

mod area;
mod formats;

pub use formats::family;

actions!(
    text_field,
    [
        Backspace,
        Delete,
        Left,
        Right,
        SelectLeft,
        SelectRight,
        SelectAll,
        Home,
        End,
        SelectHome,
        SelectEnd,
        Paste,
        Cut,
        Copy,
        Up,
        Down,
        SelectUp,
        SelectDown,
        Newline,
        WordLeft,
        WordRight,
        SelectWordLeft,
        SelectWordRight,
    ]
);

const CONTEXT: Option<&str> = Some("TextField || TextArea");
/// Ce qui n'a de sens que sur plusieurs lignes. Entrée n'y valide pas le formulaire.
const AREA: Option<&str> = Some("TextArea");

pub fn key_bindings() -> Vec<KeyBinding> {
    let mut keys = vec![
        KeyBinding::new("backspace", Backspace, CONTEXT),
        KeyBinding::new("shift-backspace", Backspace, CONTEXT),
        KeyBinding::new("delete", Delete, CONTEXT),
        KeyBinding::new("left", Left, CONTEXT),
        KeyBinding::new("right", Right, CONTEXT),
        KeyBinding::new("shift-left", SelectLeft, CONTEXT),
        KeyBinding::new("shift-right", SelectRight, CONTEXT),
        KeyBinding::new("home", Home, CONTEXT),
        KeyBinding::new("end", End, CONTEXT),
        KeyBinding::new("shift-home", SelectHome, CONTEXT),
        KeyBinding::new("shift-end", SelectEnd, CONTEXT),
        KeyBinding::new("up", Up, AREA),
        KeyBinding::new("down", Down, AREA),
        KeyBinding::new("shift-up", SelectUp, AREA),
        KeyBinding::new("shift-down", SelectDown, AREA),
        KeyBinding::new("enter", Newline, AREA),
        KeyBinding::new("shift-enter", Newline, AREA),
    ];
    // Mot à mot : Option sur macOS, Contrôle ailleurs.
    let word = if cfg!(target_os = "macos") {
        ["alt-left", "alt-right", "alt-shift-left", "alt-shift-right"]
    } else {
        [
            "ctrl-left",
            "ctrl-right",
            "ctrl-shift-left",
            "ctrl-shift-right",
        ]
    };
    keys.extend([
        KeyBinding::new(word[0], WordLeft, CONTEXT),
        KeyBinding::new(word[1], WordRight, CONTEXT),
        KeyBinding::new(word[2], SelectWordLeft, CONTEXT),
        KeyBinding::new(word[3], SelectWordRight, CONTEXT),
    ]);
    if cfg!(target_os = "macos") {
        keys.extend([
            KeyBinding::new("cmd-left", Home, CONTEXT),
            KeyBinding::new("cmd-right", End, CONTEXT),
            KeyBinding::new("cmd-shift-left", SelectHome, CONTEXT),
            KeyBinding::new("cmd-shift-right", SelectEnd, CONTEXT),
            KeyBinding::new("cmd-a", SelectAll, CONTEXT),
            KeyBinding::new("cmd-v", Paste, CONTEXT),
            KeyBinding::new("cmd-c", Copy, CONTEXT),
            KeyBinding::new("cmd-x", Cut, CONTEXT),
        ]);
    } else {
        keys.extend([
            KeyBinding::new("ctrl-a", SelectAll, CONTEXT),
            KeyBinding::new("ctrl-v", Paste, CONTEXT),
            KeyBinding::new("ctrl-c", Copy, CONTEXT),
            KeyBinding::new("ctrl-x", Cut, CONTEXT),
        ]);
    }
    keys
}

pub struct TextField {
    focus: FocusHandle,
    label: SharedString,
    colors: Palette,
    content: SharedString,
    selected: Range<usize>,
    /// Le curseur est au début de la sélection.
    reversed: bool,
    /// Texte en cours de composition (accents, saisie asiatique).
    marked: Option<Range<usize>>,
    line: Option<ShapedLine>,
    bounds: Option<Bounds<Pixels>>,
    /// Partie du texte sortie par la gauche.
    scroll: Pixels,
    selecting: bool,
    multiline: bool,
    /// Passages masqués d'un texte à trous, en octets, dans l'ordre et sans
    /// chevauchement. Ils suivent les modifications du texte.
    gaps: Vec<Range<usize>>,
    /// Mise en forme des passages, dans un champ de fiche seulement.
    formats: Option<formats::Runs>,
    /// Lignes mises en page d'un champ de plusieurs lignes.
    rows: area::Rows,
    /// Le curseur vient de bouger : la page doit le suivre.
    follow_caret: bool,
}

impl TextField {
    pub fn new(label: impl Into<SharedString>, content: &str, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle().tab_stop(true),
            label: label.into(),
            colors: palette(Theme::default()),
            content: content.to_owned().into(),
            selected: content.len()..content.len(),
            reversed: false,
            marked: None,
            line: None,
            bounds: None,
            scroll: px(0.),
            selecting: false,
            multiline: false,
            gaps: Vec::new(),
            formats: None,
            rows: area::Rows::default(),
            follow_caret: false,
        }
    }

    /// Champ de plusieurs lignes, où les retours à la ligne sont gardés.
    pub fn area(label: impl Into<SharedString>, content: &str, cx: &mut Context<Self>) -> Self {
        Self {
            multiline: true,
            ..Self::new(label, content, cx)
        }
    }

    pub fn gaps(&self) -> &[Range<usize>] {
        &self.gaps
    }

    /// Remplace le texte et ses passages masqués.
    pub fn set_masked(&mut self, text: &str, gaps: Vec<Range<usize>>, cx: &mut Context<Self>) {
        self.set_text(text, cx);
        self.gaps = gaps;
    }

    /// Masque la sélection, avec les trous qu'elle chevauche. Faux sans sélection.
    pub fn mask_selection(&mut self, cx: &mut Context<Self>) -> bool {
        let mut masked = self.selected.clone();
        if masked.is_empty() {
            return false;
        }
        self.gaps.retain(|gap| {
            let apart = gap.end <= masked.start || gap.start >= masked.end;
            if !apart {
                masked = masked.start.min(gap.start)..masked.end.max(gap.end);
            }
            apart
        });
        let rank = self.gaps.partition_point(|gap| gap.start < masked.start);
        self.gaps.insert(rank, masked);
        cx.notify();
        true
    }

    /// Rend le clavier au champ en ne montrant que son curseur : un long texte ne
    /// revient pas à son début.
    pub fn focus_caret(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.follow_caret = true;
        self.focus.focus(window, cx);
        cx.notify();
    }

    pub fn unmask(&mut self, rank: usize, cx: &mut Context<Self>) {
        if rank < self.gaps.len() {
            self.gaps.remove(rank);
            cx.notify();
        }
    }

    pub fn text(&self) -> String {
        self.content.to_string()
    }

    /// Remplace tout le texte, curseur à la fin.
    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.content = text.to_owned().into();
        self.selected = text.len()..text.len();
        self.reversed = false;
        self.marked = None;
        self.gaps.clear();
        if let Some(formats) = &mut self.formats {
            *formats = formats::Runs::plain(text.len());
        }
        cx.notify();
    }

    pub fn set_colors(&mut self, colors: Palette, cx: &mut Context<Self>) {
        if self.colors != colors {
            self.colors = colors;
            cx.notify();
        }
    }

    fn cursor(&self) -> usize {
        if self.reversed {
            self.selected.start
        } else {
            self.selected.end
        }
    }

    fn move_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        self.selected = offset..offset;
        self.reversed = false;
        self.follow_caret = true;
        window.notify_text_selection_changed(&self.focus);
        cx.notify();
    }

    fn select_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        if self.reversed {
            self.selected.start = offset;
        } else {
            self.selected.end = offset;
        }
        if self.selected.end < self.selected.start {
            self.reversed = !self.reversed;
            self.selected = self.selected.end..self.selected.start;
        }
        self.follow_caret = true;
        window.notify_text_selection_changed(&self.focus);
        cx.notify();
    }

    fn before(&self, offset: usize) -> usize {
        let mut starts = self.content.grapheme_indices(true).rev();
        starts.find(|(i, _)| *i < offset).map_or(0, |(i, _)| i)
    }

    fn after(&self, offset: usize) -> usize {
        let mut starts = self.content.grapheme_indices(true);
        let next = starts.find(|(i, _)| *i > offset);
        next.map_or(self.content.len(), |(i, _)| i)
    }

    fn left(&mut self, _: &Left, window: &mut Window, cx: &mut Context<Self>) {
        let target = if self.selected.is_empty() {
            self.before(self.cursor())
        } else {
            self.selected.start
        };
        self.move_to(target, window, cx);
    }

    fn right(&mut self, _: &Right, window: &mut Window, cx: &mut Context<Self>) {
        let target = if self.selected.is_empty() {
            self.after(self.cursor())
        } else {
            self.selected.end
        };
        self.move_to(target, window, cx);
    }

    fn select_left(&mut self, _: &SelectLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.before(self.cursor()), window, cx);
    }

    fn select_right(&mut self, _: &SelectRight, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.after(self.cursor()), window, cx);
    }

    fn select_all(&mut self, _: &SelectAll, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, window, cx);
        self.select_to(self.content.len(), window, cx);
    }

    fn home(&mut self, _: &Home, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.line_start(), window, cx);
    }

    fn end(&mut self, _: &End, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.line_end(), window, cx);
    }

    fn select_home(&mut self, _: &SelectHome, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.line_start(), window, cx);
    }

    fn select_end(&mut self, _: &SelectEnd, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.line_end(), window, cx);
    }

    /// Début de la ligne saisie où se trouve le curseur.
    fn line_start(&self) -> usize {
        if !self.multiline {
            return 0;
        }
        self.content[..self.cursor()]
            .rfind('\n')
            .map_or(0, |at| at + 1)
    }

    fn line_end(&self) -> usize {
        if !self.multiline {
            return self.content.len();
        }
        let cursor = self.cursor();
        let found = self.content[cursor..].find('\n');
        found.map_or(self.content.len(), |at| cursor + at)
    }

    fn word_before(&self) -> usize {
        let cursor = self.cursor();
        let mut words = self.content.unicode_word_indices().rev();
        words.find(|(at, _)| *at < cursor).map_or(0, |(at, _)| at)
    }

    fn word_after(&self) -> usize {
        let cursor = self.cursor();
        let mut ends = self.content.unicode_word_indices();
        let found = ends.find(|(at, word)| at + word.len() > cursor);
        found.map_or(self.content.len(), |(at, word)| at + word.len())
    }

    fn word_left(&mut self, _: &WordLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.word_before(), window, cx);
    }

    fn word_right(&mut self, _: &WordRight, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.word_after(), window, cx);
    }

    fn select_word_left(
        &mut self,
        _: &SelectWordLeft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.select_to(self.word_before(), window, cx);
    }

    fn select_word_right(
        &mut self,
        _: &SelectWordRight,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.select_to(self.word_after(), window, cx);
    }

    fn up(&mut self, _: &Up, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.vertically(-1.), window, cx);
    }

    fn down(&mut self, _: &Down, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.vertically(1.), window, cx);
    }

    fn select_up(&mut self, _: &SelectUp, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.vertically(-1.), window, cx);
    }

    fn select_down(&mut self, _: &SelectDown, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.vertically(1.), window, cx);
    }

    fn newline(&mut self, _: &Newline, window: &mut Window, cx: &mut Context<Self>) {
        self.insert(None, "\n", window, cx);
    }

    fn backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected.is_empty() {
            self.select_to(self.before(self.cursor()), window, cx);
        }
        self.insert(None, "", window, cx);
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected.is_empty() {
            self.select_to(self.after(self.cursor()), window, cx);
        }
        self.insert(None, "", window, cx);
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            let joined = if self.multiline { "\n" } else { " " };
            self.insert(None, &text.replace("\r\n", joined), window, cx);
        }
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if !self.selected.is_empty() {
            let text = self.content[self.selected.clone()].to_string();
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if !self.selected.is_empty() {
            self.copy(&Copy, window, cx);
            self.insert(None, "", window, cx);
        }
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.selecting = true;
        let offset = self.offset_at(event.position);
        if event.modifiers.shift {
            self.select_to(offset, window, cx);
        } else {
            self.move_to(offset, window, cx);
        }
    }

    fn mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.selecting = false;
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.selecting {
            self.select_to(self.offset_at(event.position), window, cx);
        }
    }

    fn offset_at(&self, position: Point<Pixels>) -> usize {
        if self.multiline {
            return self.row_offset_at(position);
        }
        match (&self.bounds, &self.line) {
            (Some(bounds), Some(line)) if line.text == self.content => {
                line.closest_index_for_x(position.x - bounds.left() + self.scroll)
            }
            _ => 0,
        }
    }

    fn utf8(&self, utf16: usize) -> usize {
        let mut units = 0;
        let mut chars = self.content.char_indices();
        let found = chars.find(|(_, c)| {
            let here = units >= utf16;
            units += c.len_utf16();
            here
        });
        found.map_or(self.content.len(), |(i, _)| i)
    }

    fn utf16(&self, utf8: usize) -> usize {
        self.content[..utf8].encode_utf16().count()
    }

    fn range_utf8(&self, range: &Range<usize>) -> Range<usize> {
        self.utf8(range.start)..self.utf8(range.end)
    }

    fn range_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.utf16(range.start)..self.utf16(range.end)
    }

    /// Remplace la plage donnée, sinon la composition en cours, sinon la sélection.
    /// Rend le début du texte inséré et sa longueur. Sur une seule ligne, un saut de
    /// ligne, même dicté, devient une espace de même longueur.
    fn splice(&mut self, range: Option<Range<usize>>, text: &str) -> (usize, usize) {
        let text = if self.multiline {
            text.replace("\r\n", "\n").replace('\r', "\n")
        } else {
            text.replace(['\n', '\r'], " ")
        };
        let range = range
            .map(|range| self.range_utf8(&range))
            .or(self.marked.take())
            .unwrap_or(self.selected.clone());
        let (head, tail) = (&self.content[..range.start], &self.content[range.end..]);
        self.content = format!("{head}{text}{tail}").into();
        shift(&mut self.gaps, &range, text.len());
        if let Some(formats) = &mut self.formats {
            formats.replace(&range, text.len());
        }
        self.follow_caret = true;
        (range.start, text.len())
    }

    fn insert(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (start, length) = self.splice(range, text);
        let end = start + length;
        self.selected = end..end;
        self.reversed = false;
        self.marked = None;
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }

    /// Une méthode de saisie se réinitialise en envoyant un texte vide. Sans
    /// composition en cours, cela ne doit pas effacer la sélection.
    fn is_reset(&self, range: &Option<Range<usize>>, text: &str) -> bool {
        range.is_none() && text.is_empty() && self.marked.is_none()
    }
}

impl EntityInputHandler for TextField {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_utf8(&range);
        actual.replace(self.range_utf16(&range));
        Some(self.content[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.range_utf16(&self.selected),
            reversed: self.reversed,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selected = self.range_utf8(&range);
        self.reversed = false;
        window.notify_text_selection_changed(&self.focus);
        cx.notify();
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.utf16(self.content.len()))
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.as_ref().map(|range| self.range_utf16(range))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.is_reset(&range, text) {
            self.insert(range, text, window, cx);
        }
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_reset(&range, text) {
            return;
        }
        let (start, length) = self.splice(range, text);
        let end = start + length;
        self.marked = (length > 0).then_some(start..end);
        // La sélection demandée est relative au texte inséré.
        self.selected = selected.map_or(end..end, |inner| {
            let base = self.utf16(start);
            let within = |offset| self.utf8(base + offset).min(end);
            within(inner.start)..within(inner.end)
        });
        self.reversed = false;
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = self.range_utf8(&range);
        if self.multiline {
            return self.row_bounds(&range, bounds);
        }
        let line = self.line.as_ref().filter(|l| l.text == self.content)?;
        let x = |offset| bounds.left() - self.scroll + line.x_for_index(offset);
        Some(Bounds::from_corners(
            point(x(range.start), bounds.top()),
            point(x(range.end), bounds.bottom()),
        ))
    }

    fn selection_bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        let found = self.bounds_for_range(range, bounds, window, cx);
        found.into_iter().collect()
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        self.bounds.filter(|bounds| bounds.contains(&point))?;
        Some(self.utf16(self.offset_at(point)))
    }
}

impl Focusable for TextField {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for TextField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = self.colors;
        div()
            .flex()
            .flex_col()
            .gap(rems(0.375))
            .w_full()
            // Une ligne courte se remplit mieux dans un champ à sa mesure.
            .when(!self.multiline, |el| el.max_w(rems(36.)))
            .child(caption(self.label.clone(), c))
            .child(
                div()
                    .id("champ")
                    .role(if self.multiline {
                        Role::MultilineTextInput
                    } else {
                        Role::TextInput
                    })
                    .aria_label(self.label.clone())
                    .aria_value(self.content.clone())
                    .key_context(if self.multiline {
                        "TextArea"
                    } else {
                        "TextField"
                    })
                    .track_focus(&self.focus)
                    .cursor(CursorStyle::IBeam)
                    .relative()
                    .w_full()
                    .px_3()
                    .py_2()
                    .rounded(rems(0.625))
                    .border_1()
                    .border_color(c.border)
                    .bg(c.background)
                    .hover(|style| style.border_color(c.accent))
                    .focus(|style| style.border_color(c.focus).shadow(ring(c)))
                    .on_action(cx.listener(Self::backspace))
                    .on_action(cx.listener(Self::delete))
                    .on_action(cx.listener(Self::left))
                    .on_action(cx.listener(Self::right))
                    .on_action(cx.listener(Self::select_left))
                    .on_action(cx.listener(Self::select_right))
                    .on_action(cx.listener(Self::select_all))
                    .on_action(cx.listener(Self::home))
                    .on_action(cx.listener(Self::end))
                    .on_action(cx.listener(Self::select_home))
                    .on_action(cx.listener(Self::select_end))
                    .on_action(cx.listener(Self::paste))
                    .on_action(cx.listener(Self::cut))
                    .on_action(cx.listener(Self::copy))
                    .on_action(cx.listener(Self::up))
                    .on_action(cx.listener(Self::down))
                    .on_action(cx.listener(Self::select_up))
                    .on_action(cx.listener(Self::select_down))
                    .on_action(cx.listener(Self::newline))
                    .on_action(cx.listener(Self::word_left))
                    .on_action(cx.listener(Self::word_right))
                    .on_action(cx.listener(Self::select_word_left))
                    .on_action(cx.listener(Self::select_word_right))
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
                    .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(Self::mouse_up))
                    .on_mouse_move(cx.listener(Self::mouse_move))
                    .map(|el| {
                        if self.multiline {
                            el.child(area::Area(cx.entity()))
                        } else {
                            el.child(Line(cx.entity()))
                        }
                    })
                    .child(reveal_on_focus(self.focus.clone(), window)),
            )
    }
}

/// Déplace les passages masqués quand `replaced` devient `length` octets. Une
/// saisie dans un trou le complète, une saisie à son bord reste visible, et un
/// trou vidé disparaît.
fn shift(gaps: &mut Vec<Range<usize>>, replaced: &Range<usize>, length: usize) {
    let (a, b) = (replaced.start, replaced.end);
    gaps.retain_mut(|gap| {
        let (start, end) = (gap.start, gap.end);
        *gap = if b <= start {
            start - b + a + length..end - b + a + length
        } else if a >= end {
            start..end
        } else if a >= start && b <= end {
            start..end - (b - a) + length
        } else if a < start && b < end {
            a + length..end - b + a + length
        } else if a > start {
            start..a
        } else {
            a..a
        };
        gap.start < gap.end
    });
}

/// Texte, curseur et sélection, avec l'accès à la saisie du système.
struct Line(Entity<TextField>);

impl Element for Line {
    type RequestLayoutState = ();
    type PrepaintState = ShapedLine;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = window.line_height().into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> ShapedLine {
        let style = window.text_style();
        let font_size = style.font_size.to_pixels(window.rem_size());
        self.0.update(cx, |field, _| {
            let run = |range: Range<usize>, underlined: bool| TextRun {
                len: range.len(),
                font: style.font(),
                color: field.colors.text,
                background_color: None,
                underline: underlined.then_some(UnderlineStyle {
                    color: None,
                    thickness: px(1.),
                    wavy: false,
                }),
                strikethrough: None,
            };
            let end = field.content.len();
            let marked = field.marked.clone().unwrap_or(end..end);
            let mut runs = vec![
                run(0..marked.start, false),
                run(marked.clone(), true),
                run(marked.end..end, false),
            ];
            runs.retain(|run| run.len > 0);
            let text = field.content.clone();
            let line = window
                .text_system()
                .shape_line(text, font_size, &runs, None);
            // Garder le curseur visible, sans vide à droite d'un texte long.
            let caret = line.x_for_index(field.cursor());
            let room = bounds.size.width - px(2.);
            let longest = (line.x_for_index(end) - room).max(px(0.));
            field.scroll = field.scroll.max(caret - room).min(caret).min(longest);
            line
        })
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        line: &mut ShapedLine,
        window: &mut Window,
        cx: &mut App,
    ) {
        let field = self.0.read(cx);
        let (focus, c, scroll) = (field.focus.clone(), field.colors, field.scroll);
        let (selected, cursor) = (field.selected.clone(), field.cursor());
        let handler = ElementInputHandler::new(bounds, self.0.clone());
        window.handle_input(&focus, handler, cx);

        let origin = point(bounds.left() - scroll, bounds.top());
        let bar = |from: Pixels, width: Pixels| {
            let corner = point(origin.x + from, bounds.top());
            Bounds::new(corner, size(width, bounds.size.height))
        };
        let focused = focus.is_focused(window);
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            if focused && !selected.is_empty() {
                let (from, to) = (
                    line.x_for_index(selected.start),
                    line.x_for_index(selected.end),
                );
                window.paint_quad(fill(bar(from, to - from), c.accent.opacity(0.35)));
            }
            let height = window.line_height();
            // Un texte que le moteur graphique refuse reste modifiable.
            let _ = line.paint(origin, height, gpui::TextAlign::Left, None, window, cx);
            if focused && selected.is_empty() {
                window.paint_quad(fill(bar(line.x_for_index(cursor), px(2.)), c.focus));
            }
        });
        self.0.update(cx, |field, _| {
            field.line = Some(line.clone());
            field.bounds = Some(bounds);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    #[test]
    fn hidden_passages_follow_what_is_typed() {
        let after = |replaced: Range<usize>, length| {
            let mut gaps: Vec<_> = std::iter::once(4..8).collect();
            shift(&mut gaps, &replaced, length);
            gaps.first().cloned()
        };
        assert_eq!(after(0..0, 2), Some(6..10)); // avant
        assert_eq!(after(4..4, 1), Some(5..9)); // au bord gauche
        assert_eq!(after(8..8, 1), Some(4..8)); // au bord droit
        assert_eq!(after(6..6, 3), Some(4..11)); // dedans
        assert_eq!(after(4..8, 2), Some(4..6)); // corrigé en entier
        assert_eq!(after(4..8, 0), None); // effacé
        assert_eq!(after(2..6, 1), Some(3..5)); // à cheval à gauche
        assert_eq!(after(6..10, 1), Some(4..6)); // à cheval à droite
        assert_eq!(after(2..10, 1), None);
    }

    #[gpui::test]
    fn an_input_method_reset_keeps_the_selection(cx: &mut TestAppContext) {
        let (field, cx) = cx.add_window_view(|_, cx| TextField::new("Nom", "Zoé", cx));
        field.update_in(cx, |field, window, cx| {
            field.select_all(&SelectAll, window, cx);
            field.replace_and_mark_text_in_range(None, "", None, window, cx);
            field.replace_text_in_range(None, "", window, cx);
            assert_eq!(
                (field.text().as_str(), field.selected.clone()),
                ("Zoé", 0..4)
            );

            // Une composition abandonnée disparaît, une touche d'effacement efface.
            field.end(&End, window, cx);
            field.replace_and_mark_text_in_range(None, "^", None, window, cx);
            assert_eq!(field.text(), "Zoé^");
            field.replace_and_mark_text_in_range(None, "", None, window, cx);
            assert_eq!(field.text(), "Zoé");
            field.backspace(&Backspace, window, cx);
            assert_eq!(field.text(), "Zo");
            field.select_all(&SelectAll, window, cx);
            field.delete(&Delete, window, cx);
            assert_eq!(field.text(), "");
        });
    }

    #[gpui::test]
    fn an_area_keeps_its_lines_and_moves_through_them(cx: &mut TestAppContext) {
        let (field, cx) =
            cx.add_window_view(|_, cx| TextField::area("Texte", "un deux\ntrois quatre", cx));
        cx.run_until_parked();
        field.update_in(cx, |field, window, cx| {
            field.up(&Up, window, cx);
            assert!(field.cursor() <= "un deux".len());
            field.down(&Down, window, cx);
            assert!(field.cursor() > "un deux".len());
            field.home(&Home, window, cx);
            assert_eq!(field.cursor(), "un deux\n".len());
            field.word_left(&WordLeft, window, cx);
            assert_eq!(field.cursor(), "un ".len());
            field.select_word_right(&SelectWordRight, window, cx);
            assert_eq!(field.selected, 3..7);

            // Un trou chevauché est absorbé, un saut de ligne collé est gardé.
            assert!(field.mask_selection(cx));
            field.selected = 5..11;
            assert!(field.mask_selection(cx));
            assert_eq!(field.gaps(), std::slice::from_ref(&(3..11)));
            field.end(&End, window, cx);
            field.insert(None, "\r\n!", window, cx);
            assert_eq!(field.text(), "un deux\ntrois quatre\n!");

            // Un clic sous le texte vise sa dernière ligne, pas son début.
            field.set_text("abc", cx);
        });
        cx.run_until_parked();
        field.update_in(cx, |field, window, cx| {
            let bounds = field.bounds.unwrap();
            let below = point(bounds.right() - px(1.), bounds.bottom() - px(1.));
            assert_eq!(field.offset_at(below), 3);

            field.set_text(&"mot ".repeat(400), cx);
            field.move_to(0, window, cx);
        });
        cx.run_until_parked();
        field.update_in(cx, |field, window, cx| {
            // Au repli, le curseur descend ligne par ligne.
            field.down(&Down, window, cx);
            let first = field.cursor();
            field.down(&Down, window, cx);
            assert!(first > 0 && field.cursor() == first * 2, "{first}");
            field.up(&Up, window, cx);
            assert_eq!(field.cursor(), first);
        });
    }
}
