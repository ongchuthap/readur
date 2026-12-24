//! Reads one line of text.

use anyhow::{Context, Result};
use image::{Rgb, RgbImage};
use std::path::Path;
use tract_onnx::prelude::*;

use super::{
    networks::{input, network, plan, Fitted, Plan},
    shapes::Quad,
};

/// The network takes strips of this height and any width.
const HEIGHT: usize = 48;
const NARROWEST: usize = 16;
const WIDEST: usize = 3200;
/// Strips from this width on are worth a network prepared for them. Their widths go in steps of
/// 4 %, so that few networks do for all; letters 2 % wider or narrower are read as well.
const FITTED_FROM: f32 = 960.0;
const FITTED_STEP: f32 = 1.04;
/// The lines of a text are mostly of one width.
const KEPT: usize = 8;
/// Space left round a line, as a share of its height: marks stand above and below the letters.
const MARGIN: f32 = 0.1;
/// Text at least so high for its width runs from top to bottom.
const TALL: f32 = 1.5;
const TALL_FROM: f32 = 60.0;

pub struct Letters {
    any: Plan,
    fitted: Fitted,
    /// What each answer of the network stands for. The first is nothing, the last a space.
    signs: Vec<String>,
}

/// A line as it was read, and how sure the network is of it, 0 to 1.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub text: String,
    pub sure: f32,
}

impl Letters {
    pub fn load(file: &Path, signs: &Path) -> Result<Self> {
        let listed = std::fs::read_to_string(signs).with_context(|| signs.display().to_string())?;
        let network = network(file)?;
        let any = network.symbols.sym("W").to_dim();
        Ok(Self {
            any: plan(network.clone(), HEIGHT.to_dim(), any)?,
            fitted: Fitted::new(network, KEPT),
            signs: signs_of(&listed),
        })
    }

    pub fn read(&self, picture: &RgbImage, place: &Quad) -> Result<Line> {
        let strip = Strip::new(place);
        let input = input(strip.width, HEIGHT, |x, y, plane| {
            strip.colour(picture, x, y)[2 - plane] / 127.5 - 1.0
        })?;
        let network = if strip.width as f32 >= FITTED_FROM {
            self.fitted.plan([HEIGHT, strip.width])?
        } else {
            self.any.clone()
        };
        let answer = network.run(tvec!(input.into()))?;
        let answer = answer.first().context("the reader gave no answer")?;
        let answer = answer.to_plain_array_view::<f32>()?;
        anyhow::ensure!(
            answer.shape().last() == Some(&self.signs.len()),
            "the list of signs is not of this network"
        );
        let answer: Vec<f32> = answer.iter().copied().collect();
        Ok(spell(&answer, &self.signs))
    }
}

/// One sign on each line of the list.
fn signs_of(listed: &str) -> Vec<String> {
    let listed = listed.lines().map(str::to_string);
    let nothing = std::iter::once(String::new());
    let space = std::iter::once(" ".to_string());
    nothing.chain(listed).chain(space).collect()
}

/// The network looks at a line in steps and says for each what it sees there: nothing, or a sign.
/// The same sign in steps next to each other is one.
fn spell(answer: &[f32], signs: &[String]) -> Line {
    let (mut text, mut sure, mut count) = (String::new(), 0.0, 0u32);
    let mut before = 0;
    for step in answer.chunks_exact(signs.len()) {
        let likeliest = step.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1));
        let (sign, likely) = likeliest.expect("there is a sign");
        if sign != 0 && sign != before {
            text.push_str(&signs[sign]);
            sure += likely;
            count += 1;
        }
        before = sign;
    }
    Line {
        text: text.trim().to_string(),
        sure: sure / count.max(1) as f32,
    }
}

/// How wide a strip is made that is `natural` wide when it is only straightened.
fn strip_width(natural: f32) -> usize {
    let steps = (natural / FITTED_FROM).log(FITTED_STEP).round();
    let width = if steps >= 0.0 {
        FITTED_FROM * FITTED_STEP.powf(steps)
    } else {
        natural
    };
    (width.ceil() as usize).clamp(NARROWEST, WIDEST)
}

/// A line of text straightened to the height the network takes.
struct Strip {
    place: Quad,
    width: usize,
    /// Its size in the picture.
    size: [f32; 2],
}

impl Strip {
    fn new(place: &Quad) -> Self {
        let mut place = place.with_margin(MARGIN);
        let mut size = [place.width(), place.height()].map(|side| side.round().max(2.0));
        if size[1] >= TALL * size[0] && size[1] > TALL_FROM {
            place = place.on_its_side();
            size.reverse();
        }
        Self {
            place,
            width: strip_width(HEIGHT as f32 * size[0] / size[1]),
            size,
        }
    }

    /// The colour the picture has where a point of the strip comes from.
    fn colour(&self, picture: &RgbImage, x: usize, y: usize) -> [f32; 3] {
        let share = |at: usize, sides: usize, size: f32| {
            let at = (at as f32 + 0.5) * size / sides as f32 - 0.5;
            at.clamp(0.0, size - 1.0) / size
        };
        let (right, down) = (
            share(x, self.width, self.size[0]),
            share(y, HEIGHT, self.size[1]),
        );
        let [a, b, c, d] = self.place.0;
        let on_axis = |axis: usize| {
            let top = a[axis] + (b[axis] - a[axis]) * right;
            let bottom = d[axis] + (c[axis] - d[axis]) * right;
            top + (bottom - top) * down
        };
        between(picture, on_axis(0), on_axis(1))
    }
}

/// The colour of a picture between four of its points.
fn between(picture: &RgbImage, x: f32, y: f32) -> [f32; 3] {
    let (last_x, last_y) = (picture.width() - 1, picture.height() - 1);
    let (x, y) = (x.clamp(0.0, last_x as f32), y.clamp(0.0, last_y as f32));
    let (left, top) = (x as u32, y as u32);
    let (right, bottom) = ((left + 1).min(last_x), (top + 1).min(last_y));
    let (dx, dy) = (x - left as f32, y - top as f32);
    let at = |x, y| -> &Rgb<u8> { picture.get_pixel(x, y) };
    let (above, below) = (
        [at(left, top), at(right, top)],
        [at(left, bottom), at(right, bottom)],
    );
    std::array::from_fn(|colour| {
        let [above, below] = [above, below].map(|[a, b]| {
            let (a, b) = (f32::from(a.0[colour]), f32::from(b.0[colour]));
            a + (b - a) * dx
        });
        above + (below - above) * dy
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sign_seen_twice_in_a_row_is_one_unless_something_is_between() {
        let signs = signs_of("đ\nồ\r\nn\ng\n");
        assert_eq!(signs, ["", "đ", "ồ", "n", "g", " "]);
        let seen = [1, 1, 2, 0, 3, 0, 3, 4, 5, 0];
        let mut answer = vec![0.0; seen.len() * signs.len()];
        for (step, sign) in seen.iter().enumerate() {
            answer[step * signs.len() + sign] = 0.9;
        }
        answer[1] = 0.6;
        let line = spell(&answer, &signs);
        assert_eq!(line.text, "đồnng");
        assert!((line.sure - (0.6 + 5.0 * 0.9) / 6.0).abs() < 1e-5);
        assert_eq!(spell(&[], &signs).text, "");
    }

    #[test]
    fn long_strips_come_in_few_widths() {
        assert_eq!(strip_width(3.0), 16);
        assert_eq!(strip_width(700.2), 701);
        assert_eq!(strip_width(955.0), 960);
        assert_eq!(strip_width(2070.0), strip_width(2140.0));
        assert_eq!(strip_width(9000.0), 3200);
        for natural in 1..3200 {
            let width = strip_width(natural as f32) as f32;
            assert!(
                natural < 16 || (width / natural as f32 - 1.0).abs() < 0.025,
                "{natural}"
            );
        }
    }

    #[test]
    fn a_strip_is_the_line_straightened() {
        // Left half red, right half blue, on a line that climbs to the right
        let picture = RgbImage::from_fn(200, 200, |x, _| {
            Rgb(if x < 100 { [255, 0, 0] } else { [0, 0, 255] })
        });
        let line = Quad([[20.0, 100.0], [180.0, 60.0], [185.0, 80.0], [25.0, 120.0]]);
        let strip = Strip::new(&line);
        // 169 by 24.7 with its margin
        assert_eq!(strip.width, (48.0_f32 * 169.0 / 25.0).ceil() as usize);
        assert_eq!(strip.colour(&picture, 5, 24), [255.0, 0.0, 0.0]);
        assert_eq!(
            strip.colour(&picture, strip.width - 5, 24),
            [0.0, 0.0, 255.0]
        );
    }

    #[test]
    fn a_tall_line_is_read_from_top_to_bottom() {
        let picture = RgbImage::from_fn(100, 300, |_, y| {
            Rgb(if y < 150 { [255, 0, 0] } else { [0, 0, 255] })
        });
        let strip = Strip::new(&Quad([
            [40.0, 50.0],
            [60.0, 50.0],
            [60.0, 250.0],
            [40.0, 250.0],
        ]));
        // 60 by 240 with its margin
        assert_eq!(strip.width, 48 * 240 / 60);
        assert_eq!(strip.colour(&picture, 5, 24), [255.0, 0.0, 0.0]);
        assert_eq!(
            strip.colour(&picture, strip.width - 5, 24),
            [0.0, 0.0, 255.0]
        );
    }
}
