//! La mascotte (#34), à poser sur un écran. Quel état montrer se décide dans le cœur
//! (`domain::mascot`), et le choix de la masquer dans `AppState::mascot`.
//!
//! Chaque état a deux dessins par thème : la pose, et celle du milieu du mouvement. Changer
//! les fichiers d'`assets/mascotte` suffit à changer la mascotte.
use super::drawing::{Drawing, colored};
use gpui::{
    Animation, AnimationExt, AnyElement, App, Entity, IntoElement, RenderOnce, Role, Window, div,
    prelude::*, relative, rems,
};
use memora::domain::{mascot::Mood, preferences::Theme};
use std::{
    f32::consts::PI,
    time::{Duration, Instant},
};

/// Côté dans un écran, en rem.
pub const GUIDE: f32 = 7.;
/// Côté à côté d'un titre, et celui prévu pour un widget (#36).
pub const SMALL: f32 = 4.;

/// Un seul mouvement, à l'arrivée d'un état, puis plus rien ne tourne.
pub const MOVE: Duration = Duration::from_millis(1100);
/// Images par seconde, au plus.
const PACE: f32 = 30.;

/// Un état dans un thème.
struct Poses {
    rest: Drawing,
    moving: Drawing,
}

macro_rules! poses {
    ($name:literal) => {
        Poses {
            rest: poses!(@ $name),
            moving: poses!(@ concat!($name, "-mouvement")),
        }
    };
    (@ $name:expr) => {
        Drawing {
            name: concat!("mascotte-", $name),
            svg: include_str!(concat!("../../../assets/mascotte/", $name, ".svg")),
        }
    };
}

fn poses(mood: Mood, theme: Theme) -> Poses {
    match (mood, theme) {
        (Mood::Neutral, Theme::Dark) => poses!("neutre-nuit"),
        (Mood::Neutral, Theme::Light) => poses!("neutre-jour"),
        (Mood::Focus, Theme::Dark) => poses!("concentration-nuit"),
        (Mood::Focus, Theme::Light) => poses!("concentration-jour"),
        (Mood::Concern, Theme::Dark) => poses!("contrariete-nuit"),
        (Mood::Concern, Theme::Light) => poses!("contrariete-jour"),
        (Mood::Help, Theme::Dark) => poses!("aide-nuit"),
        (Mood::Help, Theme::Light) => poses!("aide-jour"),
        (Mood::Victory, Theme::Dark) => poses!("victoire-nuit"),
        (Mood::Victory, Theme::Light) => poses!("victoire-jour"),
    }
}

/// Hauteur gagnée à cet instant, en part du côté, et vrai pour la pose du milieu. Le
/// mouvement part de la pose de repos et y revient.
fn motion(mood: Mood, time: f32) -> (f32, bool) {
    let height = match mood {
        Mood::Neutral | Mood::Help => 0.03,
        // Seules les étoiles de ses souvenirs s’allument.
        Mood::Focus => 0.,
        // Elle s'affaisse à peine.
        Mood::Concern => -0.02,
        Mood::Victory => 0.08,
    };
    let lift = height * (PI * time.clamp(0., 1.)).sin();
    (lift, (0.25..0.7).contains(&time))
}

#[derive(IntoElement)]
pub struct Mascot {
    mood: Mood,
    theme: Theme,
    side: f32,
    still: bool,
    played: Option<Entity<Played>>,
}

pub fn mascot(mood: Mood, theme: Theme) -> Mascot {
    Mascot {
        mood,
        theme,
        side: GUIDE,
        still: false,
        played: None,
    }
}

impl Mascot {
    pub fn small(mut self) -> Self {
        self.side = SMALL;
        self
    }

    /// Sans mouvement, quand ce qu'elle dit n'est pas nouveau.
    pub fn still(mut self, still: bool) -> Self {
        self.still = still;
        self
    }

    /// Retient ailleurs qu'à cette place ce qui a été joué, si la mise en page peut changer.
    pub fn remembered(mut self, played: &Entity<Played>) -> Self {
        self.played = Some(played.clone());
        self
    }
}

/// État déjà montré, le début de son mouvement, et s'il est fini ou écarté.
#[derive(Default)]
pub struct Played {
    mood: Option<Mood>,
    started: Option<Instant>,
    over: bool,
}

impl RenderOnce for Mascot {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            mood,
            theme,
            side,
            still,
            played,
        } = self;
        let played = played.unwrap_or_else(|| {
            window.use_keyed_state("mascotte-jouee", cx, |_, _| Played::default())
        });
        // La fenêtre se redessine quand elle devient inactive : le mouvement s'arrête là, et
        // ne reprend pas au retour. Pas encore commencé, il attend la fenêtre.
        let active = window.is_window_active();
        let still = still || cx.reduce_motion();
        let now = cx.background_executor().now();
        let moves = played.update(cx, |played, _| {
            if played.mood != Some(mood) {
                *played = Played {
                    mood: Some(mood),
                    ..Default::default()
                };
            }
            let started = played.started;
            let ended = started.is_some_and(|start| !active || now >= start + MOVE);
            played.over |= still || ended;
            let moves = active && !played.over;
            if moves {
                played.started.get_or_insert(now);
            }
            moves
        });
        let Poses { rest, moving } = poses(mood, theme);
        let drawn: AnyElement = if !moves {
            colored(rest, side).into_any_element()
        } else {
            let animation = Animation::new(MOVE).with_max_fps(PACE);
            div()
                .absolute()
                .size_full()
                .with_animation(("mascotte", mood as usize), animation, move |el, time| {
                    let (lift, middle) = motion(mood, time);
                    el.top(relative(-lift))
                        .child(colored(if middle { moving } else { rest }, side))
                })
                .into_any_element()
        };
        div()
            .id("mascotte")
            .role(Role::Image)
            .aria_label(mood.description())
            .relative()
            .flex_none()
            .size(rems(side))
            .child(drawn)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{drawing::tests::seen, palette::grounds};
    use memora::domain::color::Color;

    const THEMES: [Theme; 2] = [Theme::Dark, Theme::Light];

    fn all() -> Vec<(Mood, Theme, Poses)> {
        let moods = Mood::ALL.into_iter();
        let all = moods.flat_map(|mood| THEMES.map(|theme| (mood, theme, poses(mood, theme))));
        all.collect()
    }

    #[test]
    fn every_file_is_used_and_holds_nothing_foreign() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/mascotte");
        let files = std::fs::read_dir(folder).unwrap();
        let mut files: Vec<_> = files
            .map(|file| file.unwrap().file_name().into_string().unwrap())
            .filter(|name| name.ends_with(".svg"))
            .map(|name| format!("mascotte-{}", name.trim_end_matches(".svg")))
            .collect();
        files.sort();
        let all = all();
        let drawings = || all.iter().flat_map(|(_, _, p)| [&p.rest, &p.moving]);
        let mut names: Vec<_> = drawings().map(|drawing| drawing.name).collect();
        names.sort_unstable();
        assert_eq!(files, names);
        for drawing in drawings() {
            for foreign in ["<text", "<image", "href", "<style", "<script", "<animate"] {
                assert!(!drawing.svg.contains(foreign), "{} {foreign}", drawing.name);
            }
        }
    }

    /// Du widget au guide, la moitié au moins de la silhouette garde 3:1 sur chaque fond : le
    /// reste est le visage et les reflets, clairs et entourés de sombre.
    #[test]
    fn it_stands_out_in_both_themes_at_every_size() {
        for (mood, theme, poses) in all() {
            // Le quatrième fond n'est que celui du centre d'Aujourd'hui.
            let central = matches!(mood, Mood::Neutral | Mood::Victory);
            let grounds = &grounds(theme)[..if central { 4 } else { 3 }];
            for drawing in [poses.rest, poses.moving] {
                for side in [40, 64, 112, 224] {
                    let all = seen(&drawing, side, 250);
                    let area = all.len() as f32 / (side * side) as f32;
                    assert!((0.2..0.8).contains(&area), "{} {side} {area}", drawing.name);
                    for ground in grounds {
                        let clear = all.iter().filter(|p| p.contrast(*ground) >= 3.).count();
                        let share = clear as f32 / all.len() as f32;
                        assert!(share >= 0.5, "{} {side}: {share}", drawing.name);
                    }
                    let light = all.iter().filter(|p| p.contrast(Color::rgb(0, 0, 0)) > 15.);
                    assert!(light.count() > 3, "{} {side}: visage perdu", drawing.name);
                }
            }
        }
    }

    /// Deux états diffèrent par leur silhouette, sans compter la couleur.
    #[test]
    fn moods_are_told_apart_by_their_shape_alone() {
        const SIDE: i32 = 40;
        let shape = |drawing: &Drawing| -> Vec<bool> {
            let alpha = crate::ui::drawing::tests::alpha(drawing, SIDE);
            alpha.into_iter().map(|alpha| alpha > 200).collect()
        };
        for theme in THEMES {
            let shapes = Mood::ALL.map(|mood| (mood, shape(&poses(mood, theme).rest)));
            for (rank, (mood, one)) in shapes.iter().enumerate() {
                for (other, two) in &shapes[..rank] {
                    let apart = one.iter().zip(two).filter(|(a, b)| a != b).count();
                    let share = apart as f32 / one.iter().filter(|full| **full).count() as f32;
                    assert!(share > 0.15, "{mood:?} {other:?} {theme:?}: {share}");
                }
            }
        }
    }

    #[test]
    fn a_move_is_short_small_and_ends_where_it_began() {
        assert!(MOVE < Duration::from_millis(1500));
        for mood in Mood::ALL {
            for end in [0., 1.] {
                let (lift, middle) = motion(mood, end);
                assert!(lift.abs() < 1e-4 && !middle, "{mood:?}");
            }
            let mut changes = 0;
            let mut before = false;
            for step in 0..=100 {
                let (lift, middle) = motion(mood, step as f32 / 100.);
                assert!(lift.abs() <= 0.08, "{mood:?} {lift}");
                changes += usize::from(middle != before);
                before = middle;
            }
            assert_eq!(changes, 2, "la pose change une fois, puis revient");
        }
    }
}
