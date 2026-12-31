//! A small painter for the pill: antialiased shapes on a premultiplied
//! canvas, each drawn from its distance to the edge. No toolkit and no GDI+;
//! the only thing Windows draws for the pill is its label.

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Colour {
    pub red: f32,
    pub green: f32,
    pub blue: f32,
    pub alpha: f32,
}

impl Colour {
    /// `0xRRGGBB` at this opacity.
    pub(crate) const fn rgb(hex: u32, alpha: f32) -> Colour {
        Colour {
            red: ((hex >> 16) & 0xFF) as f32 / 255.0,
            green: ((hex >> 8) & 0xFF) as f32 / 255.0,
            blue: (hex & 0xFF) as f32 / 255.0,
            alpha,
        }
    }

    pub(crate) fn mix(self, other: Colour, amount: f32) -> Colour {
        let blend = |a: f32, b: f32| a + (b - a) * amount;
        Colour {
            red: blend(self.red, other.red),
            green: blend(self.green, other.green),
            blue: blend(self.blue, other.blue),
            alpha: blend(self.alpha, other.alpha),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Premultiplied RGBA, top row first.
pub(crate) struct Canvas {
    pub width: usize,
    pub height: usize,
    pixels: Vec<[f32; 4]>,
}

impl Canvas {
    pub(crate) fn new(width: usize, height: usize) -> Canvas {
        Canvas {
            width,
            height,
            pixels: vec![[0.0; 4]; width * height],
        }
    }

    /// Lay `colour` over every pixel, by how much of the pixel `inside` says
    /// the shape covers. `inside` is the distance in pixels from the pixel's
    /// centre to the shape's edge, positive within it.
    fn cover(&mut self, bounds: Rect, colour: Colour, inside: impl Fn(f32, f32) -> f32) {
        let x0 = (bounds.x - 1.0).floor().max(0.0) as usize;
        let y0 = (bounds.y - 1.0).floor().max(0.0) as usize;
        let x1 = ((bounds.x + bounds.w + 1.0).ceil().max(0.0) as usize).min(self.width);
        let y1 = ((bounds.y + bounds.h + 1.0).ceil().max(0.0) as usize).min(self.height);
        for row in y0..y1 {
            for column in x0..x1 {
                let amount =
                    (inside(column as f32 + 0.5, row as f32 + 0.5) + 0.5).clamp(0.0, 1.0) * colour.alpha;
                if amount <= 0.0 {
                    continue;
                }
                let pixel = &mut self.pixels[row * self.width + column];
                pixel[0] = colour.red * amount + pixel[0] * (1.0 - amount);
                pixel[1] = colour.green * amount + pixel[1] * (1.0 - amount);
                pixel[2] = colour.blue * amount + pixel[2] * (1.0 - amount);
                pixel[3] = amount + pixel[3] * (1.0 - amount);
            }
        }
    }

    pub(crate) fn rounded_rect(&mut self, rect: Rect, radius: f32, colour: Colour) {
        let radius = radius.min(rect.w / 2.0).min(rect.h / 2.0);
        let (cx, cy) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
        let (hw, hh) = (rect.w / 2.0 - radius, rect.h / 2.0 - radius);
        self.cover(rect, colour, |x, y| {
            let (qx, qy) = ((x - cx).abs() - hw, (y - cy).abs() - hh);
            let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
            radius - outside - qx.max(qy).min(0.0)
        });
    }

    pub(crate) fn circle(&mut self, cx: f32, cy: f32, radius: f32, colour: Colour) {
        let bounds = Rect {
            x: cx - radius,
            y: cy - radius,
            w: radius * 2.0,
            h: radius * 2.0,
        };
        self.cover(bounds, colour, |x, y| {
            radius - ((x - cx).powi(2) + (y - cy).powi(2)).sqrt()
        });
    }

    /// The lower half of a circle, stroked with round ends: the cradle a
    /// microphone sits in.
    pub(crate) fn lower_arc(&mut self, cx: f32, cy: f32, radius: f32, stroke: f32, colour: Colour) {
        let reach = radius + stroke;
        let bounds = Rect {
            x: cx - reach,
            y: cy - stroke,
            w: reach * 2.0,
            h: reach + stroke,
        };
        self.cover(bounds, colour, |x, y| {
            let (dx, dy) = (x - cx, y - cy);
            let from_line = if dy >= 0.0 {
                ((dx * dx + dy * dy).sqrt() - radius).abs()
            } else {
                ((dx.abs() - radius).powi(2) + dy * dy).sqrt()
            };
            stroke / 2.0 - from_line
        });
    }

    pub(crate) fn triangle(&mut self, points: [(f32, f32); 3], colour: Colour) {
        let xs = points.map(|p| p.0);
        let ys = points.map(|p| p.1);
        let min = |v: [f32; 3]| v[0].min(v[1]).min(v[2]);
        let max = |v: [f32; 3]| v[0].max(v[1]).max(v[2]);
        let bounds = Rect {
            x: min(xs),
            y: min(ys),
            w: max(xs) - min(xs),
            h: max(ys) - min(ys),
        };
        let area: f32 = (0..3)
            .map(|i| {
                let (a, b) = (points[i], points[(i + 1) % 3]);
                a.0 * b.1 - b.0 * a.1
            })
            .sum();
        let turn = area.signum();
        self.cover(bounds, colour, |x, y| {
            (0..3)
                .map(|i| {
                    let (a, b) = (points[i], points[(i + 1) % 3]);
                    let (ex, ey) = (b.0 - a.0, b.1 - a.1);
                    turn * (ex * (y - a.1) - ey * (x - a.0)) / (ex * ex + ey * ey).sqrt()
                })
                .fold(f32::INFINITY, f32::min)
        });
    }

    /// Lay `colour` through a coverage mask, such as rendered text, with its
    /// top-left corner at `(x, y)`.
    pub(crate) fn mask(&mut self, x: i32, y: i32, width: usize, coverage: &[u8], colour: Colour) {
        if width == 0 {
            return;
        }
        for (index, amount) in coverage.iter().enumerate() {
            let (column, row) = (x + (index % width) as i32, y + (index / width) as i32);
            if *amount == 0
                || column < 0
                || row < 0
                || column as usize >= self.width
                || row as usize >= self.height
            {
                continue;
            }
            let amount = *amount as f32 / 255.0 * colour.alpha;
            let pixel = &mut self.pixels[row as usize * self.width + column as usize];
            pixel[0] = colour.red * amount + pixel[0] * (1.0 - amount);
            pixel[1] = colour.green * amount + pixel[1] * (1.0 - amount);
            pixel[2] = colour.blue * amount + pixel[2] * (1.0 - amount);
            pixel[3] = amount + pixel[3] * (1.0 - amount);
        }
    }

    /// The canvas as premultiplied BGRA bytes, which is what a layered
    /// window takes.
    pub(crate) fn bgra(&self) -> Vec<u8> {
        self.pixels
            .iter()
            .flat_map(|p| [p[2], p[1], p[0], p[3]].map(|c| (c * 255.0).round().clamp(0.0, 255.0) as u8))
            .collect()
    }

    #[cfg(test)]
    pub(crate) fn at(&self, x: usize, y: usize) -> [f32; 4] {
        self.pixels[y * self.width + x]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHITE: Colour = Colour::rgb(0xFFFFFF, 1.0);

    #[test]
    fn a_colour_reads_as_red_green_blue() {
        let c = Colour::rgb(0x336699, 0.5);
        assert!((c.red - 0.2).abs() < 1e-6 && (c.green - 0.4).abs() < 1e-6 && (c.blue - 0.6).abs() < 1e-6);
        let half = Colour::rgb(0x000000, 1.0).mix(WHITE, 0.5);
        assert!((half.red - 0.5).abs() < 1e-6);
    }

    #[test]
    fn a_capsule_has_clear_corners_soft_edges_and_a_solid_middle() {
        let mut canvas = Canvas::new(40, 20);
        canvas.rounded_rect(
            Rect {
                x: 0.0,
                y: 0.0,
                w: 40.0,
                h: 20.0,
            },
            10.0,
            WHITE,
        );
        assert_eq!(canvas.at(0, 0)[3], 0.0);
        assert_eq!(canvas.at(39, 19)[3], 0.0);
        assert_eq!(canvas.at(20, 10)[3], 1.0);
        assert_eq!(canvas.at(20, 0)[3], 1.0);
        let edge = canvas.at(2, 3)[3];
        assert!(edge > 0.0 && edge < 1.0, "{edge}");
        for pixel in canvas.bgra().chunks_exact(4) {
            assert!(pixel[..3].iter().all(|c| *c <= pixel[3]), "premultiplied");
        }
    }

    #[test]
    fn shapes_land_where_they_are_asked_to() {
        let mut canvas = Canvas::new(48, 48);
        canvas.circle(10.0, 10.0, 4.0, WHITE);
        assert_eq!(canvas.at(10, 10)[3], 1.0);
        assert_eq!(canvas.at(16, 10)[3], 0.0);

        canvas.lower_arc(30.0, 10.0, 8.0, 2.0, WHITE);
        assert!(canvas.at(30, 18)[3] > 0.9, "the bottom of the cradle");
        assert_eq!(canvas.at(30, 10)[3], 0.0, "its middle is open");
        assert_eq!(canvas.at(30, 4)[3], 0.0, "and so is its top");
        assert!(canvas.at(22, 10)[3] > 0.5, "its ends are level with the centre");

        canvas.triangle([(24.0, 26.0), (44.0, 46.0), (4.0, 46.0)], WHITE);
        assert_eq!(canvas.at(24, 40)[3], 1.0);
        assert_eq!(canvas.at(6, 28)[3], 0.0);
    }

    #[test]
    fn a_mask_lays_colour_by_coverage_and_clips_at_the_edge() {
        let mut canvas = Canvas::new(4, 2);
        canvas.mask(2, 0, 3, &[255, 128, 255, 0, 0, 255], Colour::rgb(0xFF0000, 1.0));
        assert_eq!(canvas.at(2, 0), [1.0, 0.0, 0.0, 1.0]);
        assert!((canvas.at(3, 0)[3] - 128.0 / 255.0).abs() < 1e-6);
        assert_eq!(canvas.at(2, 1)[3], 0.0);
        assert_eq!(canvas.at(0, 0)[3], 0.0);
    }
}
