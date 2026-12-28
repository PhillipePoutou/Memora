//! Modèle permanent en coordonnées 3D, projection recalculée à chaque image.
//! Le défilement et la caméra ne modifient jamais la file de révisions.
use super::{Area, Color, Div, Palette, Surface, middle, paint, stroke};
use crate::ui::controls::{Button, PageScroll};
use gpui::{
    App, Bounds, Hsla, MouseButton, Pixels, Point, Window, canvas, div, fill, point, prelude::*,
    px, rems, size,
};
use std::{cell::RefCell, f32::consts::TAU, rc::Rc, sync::LazyLock, time::Instant};

type Vertex = [f32; 3];
#[derive(Default)]
struct Network {
    nodes: Vec<Vertex>,
    edges: Vec<(usize, usize)>,
}

// Anneaux décalés, reliés en triangles. Les sillons suivent la courbure
// des deux lobes, y compris sur la face arrière.
impl Network {
    fn rings(&mut self, rows: usize, columns: usize, sample: impl Fn(f32, f32) -> Vertex) {
        for row in 0..rows {
            let start = self.nodes.len();
            for col in 0..columns {
                let t = (row as f32 + 0.5) / rows as f32;
                let angle = TAU * (col as f32 + 0.5 * t + (row % 2) as f32 * 0.5) / columns as f32;
                let i = self.nodes.len();
                self.nodes.push(sample(t, angle));
                self.edges.push((i, start + (col + 1) % columns));
                if row > 0 {
                    self.edges.push((i, i - columns));
                    let adjacent = if row % 2 == 1 { 1 } else { columns - 1 };
                    self.edges
                        .push((i, start - columns + (col + adjacent) % columns));
                }
            }
        }
    }
}

static MODEL: LazyLock<Network> = LazyLock::new(|| {
    let mut net = Network::default();
    for sign in [-1., 1.] {
        net.rings(17, 26, |t, a| {
            let (s, c) = a.sin_cos();
            let (r, h) = (t * TAU / 2.).sin_cos();
            let fold = (t * TAU * 5. + 1.6 * (a * 3. + t * 7.).sin()).cos();
            let radius = r.powf(0.75) * (0.94 + 0.06 * fold);
            let x = 0.48 + 0.46 * radius * c;
            [
                sign * x,
                -0.15 + 0.68 * h + 0.045 * r * (4. * a + 9. * t).sin(),
                0.76 * radius * s,
            ]
        });
    }
    net.rings(10, 9, |t, a| {
        let width = 0.19 - 0.12 * t;
        [width * a.cos(), 0.29 + 0.62 * t, width * a.sin() - 0.12 * t]
    });
    net
});

#[derive(Default)]
struct Camera {
    ring: Point<Pixels>,
    yaw: f32,
    pitch: f32,
    phase: f32,
    paused: bool,
    drag: Option<Point<Pixels>>,
    last: Option<Instant>,
    light: f32,
    immersion: Option<Instant>,
    elapsed: f32,
    light_at_entry: f32,
    slow_frames: u8,
}

fn ramp(start: f32, end: f32, t: f32) -> f32 {
    let u = ((t - start) / (end - start)).clamp(0., 1.);
    u * u * (3. - 2. * u)
}

impl Camera {
    fn turn(&mut self, x: f32, y: f32) {
        self.yaw = (self.yaw + x) % TAU;
        self.pitch = (self.pitch + y).clamp(-1.3, 1.3);
    }
    fn reset(&mut self) {
        self.phase = 0.;
        self.yaw = 0.;
        self.pitch = 0.;
        self.drag = None;
    }
    fn tick(&mut self, now: Instant, rest: bool, reduced: bool) -> bool {
        let last = self.last.replace(now);
        if let Some(start) = self.immersion {
            // Le délai de mise en page ne doit pas avancer la première image.
            let start = if last.is_none() {
                self.immersion = Some(now);
                now
            } else {
                start
            };
            self.elapsed = now.duration_since(start).as_secs_f32();
            if reduced || self.elapsed >= 10. {
                self.immersion = None;
                self.elapsed = 0.;
                self.light = if rest { 0.49 } else { 1. };
                return !rest && !reduced && !self.paused;
            }
            if last.is_some_and(|then| now.duration_since(then).as_millis() > 45) {
                self.slow_frames = self.slow_frames.saturating_add(1);
            }
            self.light = self.light_at_entry
                + (1. - self.light_at_entry) * ramp(0., 1., self.elapsed)
                - 0.51 * ramp(8.9, 10., self.elapsed);
            return true;
        }
        let dt = last.map_or(0., |then| now.duration_since(then).as_secs_f32().min(0.08));
        self.light = if !rest {
            1.
        } else if reduced || last.is_none() {
            0.49
        } else {
            (self.light - dt * 0.65).max(0.49)
        };
        let moving = !rest && !reduced && !self.paused && self.drag.is_none();
        if moving {
            self.phase += dt;
        }
        moving || (rest && self.light > 0.49)
    }
    fn project(&self, [x, y, z]: Vertex) -> Vertex {
        let (s, c) = (self.yaw + 0.15 * (self.phase * 0.65).sin()).sin_cos();
        let (x, z) = (c * x + s * z, c * z - s * x);
        let (s, c) = self.pitch.sin_cos();
        let (y, z) = (c * y - s * z, s * y + c * z);
        let travel = ramp(0., 5.15, self.elapsed) * (1. - ramp(5.15, 8.65, self.elapsed));
        if travel == 0. {
            let perspective = 1. / (1. - 0.15 * z);
            return [x * perspective, y * perspective, z];
        }
        let approach = (-4.2 * travel).exp();
        let distance = 6.666667 * approach - 0.16 * (1. - approach) - z;
        let perspective = (0.32 + 6.346667 * approach) / distance.max(0.06);
        let sweep = ramp(2., 7., self.elapsed);
        [
            (x - travel * (0.28 + 0.19 * sweep)) * perspective,
            (y + travel * (0.14 - 0.13 * sweep)) * perspective,
            if distance < 0.06 {
                f32::NEG_INFINITY
            } else {
                z
            },
        ]
    }
}

fn progress(offset: f32, reduced: bool) -> f32 {
    if reduced { 0. } else { offset.clamp(0., 1.) }
}

pub(super) fn scroll(cx: &mut App, diameter: Pixels) -> f32 {
    let offset = -cx.default_global::<PageScroll>().handle.offset().y;
    progress(offset / diameter.max(px(1.)), cx.reduce_motion())
}

#[derive(Default, Clone)]
pub struct Brain(Rc<RefCell<Camera>>);

type Orbit<'a> = (Surface, &'a [(Area, Color)]);

impl Brain {
    pub fn immerse(&self) {
        let mut camera = self.0.borrow_mut();
        camera.light_at_entry = camera.light;
        camera.immersion = Some(Instant::now());
        camera.last = None;
        camera.slow_frames = 0;
    }

    pub fn settle(&self) {
        let mut camera = self.0.borrow_mut();
        camera.immersion = None;
        camera.elapsed = 0.;
    }
    pub fn core(&self, surface: Surface, content: impl IntoElement) -> Div {
        let camera = self.clone();
        super::core(surface, content).child(
            canvas(
                move |bounds, _, _| {
                    camera.0.borrow_mut().ring = bounds.center();
                },
                |_, _, _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
    }
    pub fn controls(&self, colors: Palette, cx: &App) -> gpui::Stateful<Div> {
        let mut bar = div().flex().flex_wrap().justify_center().gap_2();
        for (id, label, dx, dy) in [
            ("gauche", "←", -0.25, 0.),
            ("haut", "↑", 0., -0.2),
            ("bas", "↓", 0., 0.2),
            ("droite", "→", 0.25, 0.),
            ("recentrer", "Recentrer", 0., 0.),
            (
                "pause-cerveau",
                if self.0.borrow().paused {
                    "Animer"
                } else {
                    "Pause"
                },
                0.,
                0.,
            ),
        ] {
            if id == "pause-cerveau" && cx.reduce_motion() {
                continue;
            }
            let camera = self.clone();
            let spoken = match id {
                "gauche" | "droite" => format!("Tourner vers la {id}"),
                "haut" | "bas" => format!("Tourner vers le {id}"),
                _ => label.to_owned(),
            };
            bar = bar.child(
                Button::new(id, label, colors, move |_, window, _| {
                    let mut camera = camera.0.borrow_mut();
                    match id {
                        "recentrer" => camera.reset(),
                        "pause-cerveau" => {
                            camera.paused = !camera.paused;
                            camera.immersion = None;
                            camera.elapsed = 0.;
                        }
                        _ => camera.turn(dx, dy),
                    }
                    window.refresh();
                })
                .spoken(spoken),
            );
        }
        let camera = self.clone();
        div()
            .id("rotation-cerveau")
            .role(gpui::Role::Group)
            .aria_label("Rotation du réseau neuronal avec les flèches")
            .on_key_down(move |event, window, cx| {
                let mut camera = camera.0.borrow_mut();
                match event.keystroke.key.as_str() {
                    "left" => camera.turn(-0.2, 0.),
                    "right" => camera.turn(0.2, 0.),
                    "up" => camera.turn(0., -0.2),
                    "down" => camera.turn(0., 0.2),
                    "home" => camera.reset(),
                    _ => return,
                }
                cx.stop_propagation();
                window.refresh();
            })
            .child(bar)
    }

    pub fn view(&self, side: f32, rest: bool, orbit: Option<Orbit<'_>>) -> Div {
        let down = self.clone();
        let drag = self.clone();
        let up = self.clone();
        let outside = self.clone();
        let brain = self.clone();
        let diameter = orbit.map_or(side, |(surface, _)| surface.brain_diameter as f32 / 16.);
        let links: Vec<_> = orbit
            .into_iter()
            .flat_map(|(surface, links)| {
                let (x, y) = middle(super::center(surface));
                links.iter().map(move |&(area, color)| {
                    let (u, v) = middle(area);
                    let ratio = surface.brain_diameter as f32 * 0.5 / (u - x).hypot(v - y);
                    (point((u - x) * ratio, (v - y) * ratio), paint(color))
                })
            })
            .collect();
        div()
            .size(rems(side))
            .debug_selector(|| "dessin-reseau".into())
            .flex_none()
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, move |e, _, _| {
                down.0.borrow_mut().drag = Some(e.position)
            })
            .on_mouse_move(move |e, window, _| {
                let mut camera = drag.0.borrow_mut();
                if let Some(start) = camera.drag {
                    if !e.dragging() {
                        camera.drag = None;
                        return;
                    }
                    let delta = e.position - start;
                    let scale = window.rem_size() * side;
                    camera.turn(delta.x / scale * 3., delta.y / scale * 3.);
                    camera.drag = Some(e.position);
                    window.refresh();
                }
            })
            .on_mouse_up(MouseButton::Left, move |_, w, _| {
                up.0.borrow_mut().drag = None;
                w.refresh();
            })
            .on_mouse_up_out(MouseButton::Left, move |_, w, _| {
                if outside.0.borrow_mut().drag.take().is_some() {
                    w.refresh();
                }
            })
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, cx| {
                        let scroll = scroll(cx, window.rem_size() * diameter);
                        let mut camera = brain.0.borrow_mut();
                        let still = cx.reduce_motion() || !window.is_window_active();
                        if camera.tick(Instant::now(), rest, still) && scroll < 1. {
                            window.request_animation_frame();
                        }
                        if camera.immersion.is_some() {
                            window.with_content_mask(
                                Some(gpui::ContentMask { bounds }),
                                |window| {
                                    camera.draw(bounds, scroll, &links, window);
                                },
                            );
                        } else {
                            camera.draw(bounds, scroll, &links, window);
                        }
                    },
                )
                .size_full(),
            )
    }
}

impl Camera {
    fn draw(
        &self,
        bounds: Bounds<Pixels>,
        scroll: f32,
        links: &[(Point<f32>, Hsla)],
        window: &mut Window,
    ) {
        let radius = bounds.size.width * 0.46;
        let origin = bounds.center() - point(px(0.), radius * scroll * 0.3);
        let scale = radius * (1. - 0.4 * scroll);
        let nodes: Vec<_> = MODEL
            .nodes
            .iter()
            .map(|&node| {
                let [x, y, z] = self.project(node);
                (origin + point(scale * x, scale * y), z)
            })
            .collect();
        let tint = |i: usize| gpui::hsla(0.65 + 0.085 * MODEL.nodes[i][0], 0.88, 0.63, 1.);
        let fade = 1. - scroll;
        for &(offset, color) in links {
            let unit = window.rem_size() / 16.;
            let edge = self.ring + point(unit * offset.x, unit * offset.y);
            let distance = |p: Point<Pixels>| {
                let delta = p - edge;
                f32::from(delta.x).hypot(f32::from(delta.y))
            };
            if let Some((target, _)) = nodes
                .iter()
                .min_by(|(p, _), (q, _)| distance(*p).total_cmp(&distance(*q)))
            {
                stroke(
                    &[edge, *target],
                    unit * 1.5,
                    color.opacity(0.68 * fade),
                    window,
                );
            }
        }
        // Regrouper les arêtes par profondeur pour limiter les appels de dessin.
        let mut paths: [gpui::PathBuilder; 6] =
            std::array::from_fn(|_| gpui::PathBuilder::stroke(px(0.75)));
        let stride = if self.immersion.is_some() && self.slow_frames >= 3 {
            2
        } else {
            1
        };
        for &(i, j) in MODEL.edges.iter().step_by(stride) {
            let (p, z) = nodes[i];
            if !z.is_finite() || !nodes[j].1.is_finite() {
                continue;
            }
            let bucket =
                usize::from(MODEL.nodes[i][0] > 0.) * 3 + ((z + 1.) * 1.5).clamp(0., 2.) as usize;
            paths[bucket].move_to(p);
            paths[bucket].line_to(nodes[j].0);
        }
        // Fibres traversant les lobes, avec une impulsion qui parcourt chaque connexion.
        let detail = ramp(0.4, 2.8, self.elapsed) * (1. - ramp(7., 8.65, self.elapsed));
        if detail > 0. {
            for i in (0..17 * 26).step_by(13 * stride) {
                let a = MODEL.nodes[i];
                let b = MODEL.nodes[17 * 26 + (i + 117) % (17 * 26)];
                let t = (self.elapsed * 0.68 + i as f32 * 0.073).fract();
                let pulse = std::array::from_fn(|k| a[k] + t * (b[k] - a[k]));
                let screen = |v| {
                    let [x, y, z] = self.project(v);
                    z.is_finite()
                        .then_some(origin + point(scale * x, scale * y))
                };
                let color = tint(i);
                if let (Some(a), Some(b)) = (screen(a), screen(b)) {
                    stroke(&[a, b], px(1.), color.opacity(0.36 * detail * fade), window);
                }
                if let Some(p) = screen(pulse) {
                    let r = px(2.);
                    window.paint_quad(
                        fill(
                            Bounds::new(p - point(r, r), size(r * 2., r * 2.)),
                            color.opacity(detail * fade),
                        )
                        .corner_radii(r),
                    );
                }
            }
        }
        for (i, path) in paths.into_iter().enumerate() {
            let color = gpui::hsla(
                if i < 3 { 0.61 } else { 0.71 },
                0.86,
                0.62,
                (0.08 + 0.12 * (i % 3) as f32) * fade * self.light,
            );
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        }
        for (i, (p, z)) in nodes.into_iter().enumerate().step_by(stride) {
            if !z.is_finite() || !bounds.contains(&p) {
                continue;
            }
            let pulse = (self.phase * 3. - MODEL.nodes[i][1] * 5. - MODEL.nodes[i][0] * 3.)
                .cos()
                .max(0.)
                .powi(12);
            let intensity = (0.61 + 0.32 * z + 0.25 * pulse).clamp(0.12, 1.) * self.light;
            let r = (scale * 0.014).max(px(0.72)) * (1. + 0.5 * pulse + 0.25 * z);
            let mut dot = |r: Pixels, alpha: f32| {
                let b = Bounds::new(p - point(r, r), size(r * 2., r * 2.));
                window.paint_quad(fill(b, tint(i).opacity(alpha)).corner_radii(r));
            };
            if pulse > 0.4 {
                dot(r * 2.8, intensity * 0.19);
            }
            dot(r, intensity);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn immersion_enters_the_volume_then_lights_and_puts_the_same_view_to_sleep() {
        let start = Instant::now();
        let mut camera = Camera::default();
        camera.turn(0.31, -0.12);
        camera.tick(start, false, false);
        let initial = camera.project(MODEL.nodes[20]);
        camera.light_at_entry = camera.light;
        camera.immersion = Some(start);
        let frame =
            |camera: &mut Camera, ms| camera.tick(start + Duration::from_millis(ms), true, false);
        assert!(frame(&mut camera, 0));
        assert_eq!(camera.project(MODEL.nodes[20]), initial);
        assert_eq!(camera.light, 1.);
        assert!(frame(&mut camera, 5150));
        assert!(
            MODEL
                .nodes
                .iter()
                .any(|&v| !camera.project(v)[2].is_finite())
        );
        assert!(frame(&mut camera, 8800));
        assert_eq!(camera.project(MODEL.nodes[20]), initial);
        assert_eq!(camera.light, 1.);
        assert!(frame(&mut camera, 9500));
        assert!((0.49..1.).contains(&camera.light));
        assert!(!frame(&mut camera, 10000));
        assert!(!frame(&mut camera, 11000));
        assert_eq!(camera.light, 0.49);
        camera.immersion = Some(start + Duration::from_secs(11));
        assert!(!camera.tick(start + Duration::from_secs(12), true, true));
        assert!(camera.immersion.is_none());
    }

    #[test]
    fn scroll_is_reversible_and_never_zooms_in_reduced_motion() {
        let offsets = [-0.1, 0., 0.01, 0.2, 3., 0.2, 0.01, 0.];
        assert_eq!(
            offsets.map(|y| progress(y, false)),
            [0., 0., 0.01, 0.2, 1., 0.2, 0.01, 0.]
        );
        assert_eq!(offsets.map(|y| progress(y, true)), [0.; 8]);
    }

    #[test]
    fn sleep_wake_and_pause_do_not_reset_the_camera() {
        let mut camera = Camera::default();
        let mut now = Instant::now();
        let mut tick = |c: &mut Camera, rest, reduced| {
            now += Duration::from_millis(50);
            c.tick(now, rest, reduced)
        };
        assert!(!tick(&mut camera, true, false));
        let dim = camera.light;
        assert!(tick(&mut camera, false, false));
        assert_eq!(camera.light, 1.);
        camera.turn(0.7, 0.3);
        camera.paused = true;
        let view = camera.project(MODEL.nodes[20]);
        assert!(!tick(&mut camera, false, false));
        camera.paused = false;
        assert!(!tick(&mut camera, false, true));
        assert!(tick(&mut camera, true, false));
        assert!((dim..1.).contains(&camera.light));
        for _ in 0..20 {
            tick(&mut camera, true, false);
        }
        assert!(!tick(&mut camera, true, false));
        assert_eq!(camera.light, dim);
        assert_eq!(camera.project(MODEL.nodes[20]), view);
        camera.reset();
        assert_eq!(
            camera.project(MODEL.nodes[20]),
            Camera::default().project(MODEL.nodes[20])
        );
    }

    #[test]
    fn every_edge_projects_at_extreme_angles() {
        let mut camera = Camera::default();
        for _ in 0..32 {
            camera.turn(TAU / 32., 0.2);
            for &(a, b) in &MODEL.edges {
                let [x, y, _] = camera.project(MODEL.nodes[a]);
                assert!(x.abs() < 1.09 && y.abs() < 1.09);
                assert_ne!(a, b);
                assert!(b < MODEL.nodes.len());
            }
        }
    }
}
