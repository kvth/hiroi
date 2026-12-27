//! Port of the Kotlin core's `ocr/Inpaint.kt`.
//!
//! Text taken out of a picture, as Google Lens does before it draws what it read there: the
//! pixels under the text are filled in from those around them, smoothly (pull-push: the picture
//! halved again and again, each half the average of what's known in it, then the holes filled
//! from the smaller ones back up), so a gradient, screentone or photo behind the text goes on
//! under it, blurred, instead of a flat colour.

use crate::ocr::paddle_ocr::Picture;
use crate::screen_source::BoxF;

/// `picture` with the pixels `hole` marks filled in from the rest; as it was if there's no hole or nothing else
pub fn fill(picture: &Picture, hole: &[bool]) -> Picture {
    let w = picture.width as usize;
    let h = picture.height as usize;
    if !hole.iter().any(|&b| b) || hole.iter().all(|&b| b) {
        return picture.clone();
    }
    // Each level: red, green, blue, and how much of it is known (0 to 1)
    let mut first = Level::new(w, h);
    for i in 0..w * h {
        if hole[i] {
            continue;
        }
        let p = picture.pixels[i];
        first.r[i] = ((p >> 16) & 0xff) as f32;
        first.g[i] = ((p >> 8) & 0xff) as f32;
        first.b[i] = (p & 0xff) as f32;
        first.known[i] = 1.0;
    }
    let mut levels = vec![first];
    while levels[levels.len() - 1].width > 1 || levels[levels.len() - 1].height > 1 {
        let next = levels[levels.len() - 1].halved();
        levels.push(next);
    }
    // From the smallest back up: what isn't known taken from the level below, between its pixels
    for k in (0..levels.len() - 1).rev() {
        let (fine_levels, coarse_levels) = levels.split_at_mut(k + 1);
        let fine = &mut fine_levels[k];
        let coarse = &coarse_levels[0];
        for y in 0..fine.height {
            for x in 0..fine.width {
                let i = y * fine.width + x;
                let a = fine.known[i];
                if a >= 1.0 {
                    continue;
                }
                let cx = (x as f32 + 0.5) / 2.0 - 0.5;
                let cy = (y as f32 + 0.5) / 2.0 - 0.5;
                fine.r[i] += (1.0 - a) * coarse.sample(&coarse.r, cx, cy);
                fine.g[i] += (1.0 - a) * coarse.sample(&coarse.g, cx, cy);
                fine.b[i] += (1.0 - a) * coarse.sample(&coarse.b, cx, cy);
                fine.known[i] = 1.0;
            }
        }
    }
    let top = &levels[0];
    let mut out = picture.pixels.clone();
    for (i, pixel) in out.iter_mut().enumerate() {
        if hole[i] {
            *pixel = (0xff << 24)
                | ((top.r[i] as i32).clamp(0, 255) << 16)
                | ((top.g[i] as i32).clamp(0, 255) << 8)
                | (top.b[i] as i32).clamp(0, 255);
        }
    }
    Picture::new(picture.width, picture.height, out)
}

/// The pixels of a `width` by `height` picture whose top left is the screen's (`left`, `top`)
/// that `glyphs` cover (`margin` around each), the glyphs turned by `angle` degrees about
/// their middles ([crate::screen_text::TextLook::glyphs]).
pub fn covered(width: i32, height: i32, left: i32, top: i32, glyphs: &[BoxF], angle: f32, margin: f32) -> Vec<bool> {
    let mut out = vec![false; width as usize * height as usize];
    let radians = (angle as f64).to_radians();
    let c = radians.cos() as f32;
    let s = radians.sin() as f32;
    for glyph in glyphs {
        let hw = glyph.width() / 2.0 + margin;
        let hh = glyph.height() / 2.0 + margin;
        // Around the turned box, then each pixel's middle checked in the glyph's own directions
        let reach = hw * c.abs() + hh * s.abs();
        let reach_y = hw * s.abs() + hh * c.abs();
        let x0 = 0.max((glyph.center_x() - reach - left as f32) as i32);
        let x1 = width.min((glyph.center_x() + reach - left as f32) as i32 + 1);
        let y0 = 0.max((glyph.center_y() - reach_y - top as f32) as i32);
        let y1 = height.min((glyph.center_y() + reach_y - top as f32) as i32 + 1);
        for y in y0..y1 {
            for x in x0..x1 {
                let dx = (left + x) as f32 + 0.5 - glyph.center_x();
                let dy = (top + y) as f32 + 0.5 - glyph.center_y();
                let u = dx * c + dy * s;
                let v = -dx * s + dy * c;
                if u >= -hw && u <= hw && v >= -hh && v <= hh {
                    out[(y * width + x) as usize] = true;
                }
            }
        }
    }
    out
}

struct Level {
    width: usize,
    height: usize,
    r: Vec<f32>,
    g: Vec<f32>,
    b: Vec<f32>,
    known: Vec<f32>,
}

impl Level {
    fn new(width: usize, height: usize) -> Level {
        let n = width * height;
        Level { width, height, r: vec![0.0; n], g: vec![0.0; n], b: vec![0.0; n], known: vec![0.0; n] }
    }

    /// Half as big: each pixel the known ones of its four averaged, known as much as they are together (at most wholly)
    fn halved(&self) -> Level {
        let mut next = Level::new(self.width.div_ceil(2), self.height.div_ceil(2));
        for y in 0..next.height {
            for x in 0..next.width {
                let (mut sr, mut sg, mut sb, mut sk) = (0f32, 0f32, 0f32, 0f32);
                for dy in 0..=1 {
                    for dx in 0..=1 {
                        let xx = 2 * x + dx;
                        let yy = 2 * y + dy;
                        if xx >= self.width || yy >= self.height {
                            continue;
                        }
                        let i = yy * self.width + xx;
                        // Colours here are already weighted by how known they are
                        sr += self.r[i];
                        sg += self.g[i];
                        sb += self.b[i];
                        sk += self.known[i];
                    }
                }
                let i = y * next.width + x;
                if sk > 0.0 {
                    let k = sk.min(1.0);
                    next.r[i] = sr / sk * k;
                    next.g[i] = sg / sk * k;
                    next.b[i] = sb / sk * k;
                    next.known[i] = k;
                }
            }
        }
        next
    }

    /// `channel` between pixels at (`x`, `y`), mixed from the four nearest
    fn sample(&self, channel: &[f32], x: f32, y: f32) -> f32 {
        let fx = x.clamp(0.0, self.width as f32 - 1.0);
        let fy = y.clamp(0.0, self.height as f32 - 1.0);
        let x0 = fx as usize;
        let y0 = fy as usize;
        let x1 = (x0 + 1).min(self.width - 1);
        let y1 = (y0 + 1).min(self.height - 1);
        let wx = fx - x0 as f32;
        let wy = fy - y0 as f32;
        (channel[y0 * self.width + x0] * (1.0 - wx) + channel[y0 * self.width + x1] * wx) * (1.0 - wy)
            + (channel[y1 * self.width + x0] * (1.0 - wx) + channel[y1 * self.width + x1] * wx) * wy
    }
}

#[cfg(test)]
#[path = "inpaint_tests.rs"]
mod tests;
