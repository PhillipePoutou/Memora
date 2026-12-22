//! Emplacements des bulles autour du cerveau. Leur nombre vient du cœur : ici, on
//! ne fait que les disposer dans les deux découpages qu'il a comptés.
use memora::domain::{
    preferences::CardSize,
    today::{GAP, Surface, visible_capacity},
};

/// Pixels logiques, depuis le coin supérieur gauche de la surface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// Un cerveau d'au plus 420 pixels laisse la place aux bulles.
pub fn surface(width: f32, height: f32) -> Surface {
    let (width, height) = (width.max(0.) as u32, height.max(0.) as u32);
    Surface {
        width,
        height,
        brain_diameter: (width.min(height) * 55 / 100).min(420),
    }
}

pub fn place(surface: Surface, size: CardSize) -> Vec<Area> {
    let count = visible_capacity(surface, size) as usize;
    let gap = GAP as f32;
    let (w, h) = (surface.width as f32, surface.height as f32);
    let brain = surface.brain_diameter as f32;
    let beside = ((surface.width - surface.brain_diameter.min(surface.width)) / 2) as f32 - gap;
    let above = ((surface.height - surface.brain_diameter.min(surface.height)) / 2) as f32 - gap;
    let area = |x, y, width, height| Area {
        x,
        y,
        width,
        height,
    };
    // Côtés sur toute la hauteur, ou bandes sur toute la largeur.
    let columns = [
        area(0., 0., beside, h),
        area(w - beside, 0., beside, h),
        area((w - brain) / 2., 0., brain, above),
        area((w - brain) / 2., h - above, brain, above),
    ];
    let rows = [
        area(0., 0., w, above),
        area(0., h - above, w, above),
        area(0., (h - brain) / 2., beside, brain),
        area(w - beside, (h - brain) / 2., beside, brain),
    ];
    let mut best = Vec::new();
    for zones in [columns, rows] {
        let placed = fill(&zones, count, size);
        if placed.len() > best.len() {
            best = placed;
        }
    }
    best
}

/// Remplit les zones deux par deux pour garder l'équilibre.
fn fill(zones: &[Area; 4], count: usize, size: CardSize) -> Vec<Area> {
    let (card_w, card_h) = size.dimensions();
    let (card_w, card_h, gap) = (card_w as f32, card_h as f32, GAP as f32);
    let along = |room: f32, card: f32| ((room + gap) / (card + gap)).max(0.) as usize;
    let grids = zones.map(|z| (along(z.width, card_w), along(z.height, card_h)));
    let mut shares = [0; 4];
    let mut left = count;
    for pair in [[0, 1], [2, 3]] {
        while left > 0 {
            let before = left;
            for zone in pair {
                if left > 0 && shares[zone] < grids[zone].0 * grids[zone].1 {
                    shares[zone] += 1;
                    left -= 1;
                }
            }
            if left == before {
                break;
            }
        }
    }
    let mut placed = Vec::new();
    for ((zone, (cols, rows)), share) in zones.iter().zip(grids).zip(shares) {
        if share == 0 {
            continue;
        }
        // Étaler selon la plus grande dimension de la zone.
        let (cols, rows) = if zone.height > zone.width {
            (share.div_ceil(rows), share.min(rows))
        } else {
            (share.min(cols), share.div_ceil(cols))
        };
        let step_x = (zone.width + gap) / cols as f32;
        let step_y = (zone.height + gap) / rows as f32;
        for index in 0..share {
            let (col, row) = (index % cols, index / cols);
            placed.push(Area {
                x: zone.x + (col as f32 + 0.5) * step_x - (gap + card_w) / 2.,
                y: zone.y + (row as f32 + 0.5) * step_y - (gap + card_h) / 2.,
                width: card_w,
                height: card_h,
            });
        }
    }
    placed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_announced_card_has_a_free_place() {
        for width in (0..2000).step_by(61) {
            for height in (0..1400).step_by(53) {
                let surface = surface(width as f32, height as f32);
                for size in CardSize::ALL {
                    let cards = place(surface, size);
                    assert_eq!(cards.len(), visible_capacity(surface, size) as usize);
                    check(surface, &cards);
                }
            }
        }
    }

    fn check(surface: Surface, cards: &[Area]) {
        let (w, h) = (surface.width as f32, surface.height as f32);
        let brain = surface.brain_diameter as f32;
        let brain = Area {
            x: (w - brain) / 2.,
            y: (h - brain) / 2.,
            width: brain,
            height: brain,
        };
        let apart = |a: &Area, b: &Area| {
            let gap = GAP as f32 - 1.; // arrondi au pixel
            a.x + a.width + gap <= b.x
                || b.x + b.width + gap <= a.x
                || a.y + a.height + gap <= b.y
                || b.y + b.height + gap <= a.y
        };
        for (i, card) in cards.iter().enumerate() {
            assert!(card.x >= -0.5 && card.y >= -0.5, "{surface:?} {card:?}");
            assert!(card.x + card.width <= w + 0.5 && card.y + card.height <= h + 0.5);
            assert!(apart(card, &brain), "{surface:?} {card:?}");
            assert!(cards[..i].iter().all(|other| apart(card, other)));
        }
    }

    #[test]
    fn a_computer_window_shows_the_three_references() {
        let surface = surface(956., 760.);
        let counts = CardSize::ALL.map(|size| place(surface, size).len());
        assert_eq!(counts, [6, 4, 3]);
    }
}
