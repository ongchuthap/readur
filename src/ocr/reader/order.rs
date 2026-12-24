//! The order in which the lines of a page are read: columns one after the other, tables along
//! their rows.

use super::shapes::Quad;

/// A line that leans more than this, in radians, is not text along the page.
const LEANING: f32 = 0.5;
/// White between columns is wider than this many lines are high.
const COLUMN_GAP: f32 = 0.6;
/// With this many gaps between columns through this many rows it is a table.
const TABLE_GAPS: usize = 2;
const TABLE_ROWS: usize = 3;
/// Two columns are a form, read along its rows, when so many of the rows have something in both.
const FORM: f32 = 0.4;
/// So few rows with something in both are the heads of letters, not a form.
const LETTERHEAD: usize = 2;
const DEEPEST: usize = 12;

/// The upright rectangle round a line.
#[derive(Debug, Clone, Copy)]
struct Frame {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

impl Frame {
    fn height(&self) -> f32 {
        self.bottom - self.top
    }

    fn middle(&self) -> [f32; 2] {
        [
            (self.left + self.right) / 2.0,
            (self.top + self.bottom) / 2.0,
        ]
    }

    fn beside(&self, other: &Self) -> bool {
        let shared = self.bottom.min(other.bottom) - self.top.max(other.top);
        shared > 0.5 * self.height().min(other.height())
    }
}

type Rows = Vec<Vec<usize>>;

/// Which lines make up each row, from left to right, and the rows as they are read.
pub fn rows(lines: &[Quad]) -> Rows {
    let page = Page(straightened(lines));
    page.read((0..lines.len()).collect(), 0)
}

/// The lines as they would be on a page that does not lean.
fn straightened(lines: &[Quad]) -> Vec<Frame> {
    let (sin, cos) = lean(lines).sin_cos();
    let frame = |line: &Quad| {
        let turned = line.0.map(|[x, y]| [x * cos + y * sin, y * cos - x * sin]);
        let ends = |axis: usize| {
            let on_axis = turned.map(|p| p[axis]);
            let low = on_axis.iter().copied().fold(f32::MAX, f32::min);
            (low, on_axis.iter().copied().fold(f32::MIN, f32::max))
        };
        let ((left, right), (top, bottom)) = (ends(0), ends(1));
        Frame {
            left,
            top,
            right,
            bottom,
        }
    };
    lines.iter().map(frame).collect()
}

/// How much the page leans: as much as the lines do that hold the middle of all their length.
fn lean(lines: &[Quad]) -> f32 {
    let mut leans: Vec<(f32, f32)> = lines
        .iter()
        .map(|line| {
            let [a, b, ..] = line.0;
            let angle = (b[1] - a[1]).atan2(b[0] - a[0]);
            let angle = if angle.abs() > LEANING { 0.0 } else { angle };
            (angle, line.width())
        })
        .collect();
    leans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let half = leans.iter().map(|(_, long)| long).sum::<f32>() / 2.0;
    let mut passed = 0.0;
    let middle = leans.iter().find(|(_, long)| {
        passed += long;
        passed >= half
    });
    middle.map_or(0.0, |(angle, _)| *angle)
}

struct Page(Vec<Frame>);

impl Page {
    /// Cuts a part of the page at its white gaps until each piece is read row by row.
    fn read(&self, part: Vec<usize>, depth: usize) -> Rows {
        let rows = self.rows(&part);
        if part.len() < 2 || depth > DEEPEST {
            return rows;
        }
        let halves = match self.between_columns(&part, rows.len()) {
            columns if columns.is_empty() => self.at_widest_gap(&part),
            columns => self.columns(&part, &rows, &columns),
        };
        let Some([first, second]) = halves else {
            return rows;
        };
        let mut read = self.read(first, depth + 1);
        read.extend(self.read(second, depth + 1));
        read
    }

    /// The lines of a part, row by row.
    fn rows(&self, part: &[usize]) -> Rows {
        let mut part = part.to_vec();
        part.sort_by(|a, b| self.0[*a].middle()[1].total_cmp(&self.0[*b].middle()[1]));
        let mut rows: Rows = Vec::new();
        for line in part {
            let last = rows.iter_mut().rev().take(3);
            let beside = |row: &&mut Vec<usize>| {
                let end = row.last().expect("no row is empty");
                self.0[line].beside(&self.0[*end])
            };
            match last.into_iter().find(beside) {
                Some(row) => row.push(line),
                None => rows.push(vec![line]),
            }
        }
        for row in &mut rows {
            row.sort_by(|a, b| self.0[*a].left.total_cmp(&self.0[*b].left));
        }
        rows
    }

    /// The white that runs down through all of a part of more than one row.
    fn between_columns(&self, part: &[usize], rows: usize) -> Vec<Gap> {
        if rows < 2 {
            return Vec::new();
        }
        let mut heights: Vec<f32> = self.0.iter().map(Frame::height).collect();
        heights.sort_by(f32::total_cmp);
        let usual = heights[heights.len() / 2];
        let across = part.iter().map(|i| (self.0[*i].left, self.0[*i].right));
        let mut gaps = gaps(across.collect());
        gaps.retain(|gap| gap.size > COLUMN_GAP * usual);
        gaps
    }

    /// The two sides of the widest gap, unless they belong together row by row.
    fn columns(&self, part: &[usize], rows: &Rows, gaps: &[Gap]) -> Option<[Vec<usize>; 2]> {
        if gaps.len() >= TABLE_GAPS && rows.len() >= TABLE_ROWS {
            return None;
        }
        let [left, right] = self.halves(part, 0, widest(gaps)?);
        let in_both = |row: &&Vec<usize>| {
            row.iter().any(|i| left.contains(i)) && row.iter().any(|i| right.contains(i))
        };
        let both = rows.iter().filter(in_both).count();
        let longer = self.rows(&left).len().max(self.rows(&right).len());
        let is_form = both > LETTERHEAD && both as f32 >= FORM * longer as f32;
        (!is_form).then_some([left, right])
    }

    /// What is above and below the widest gap between the rows.
    fn at_widest_gap(&self, part: &[usize]) -> Option<[Vec<usize>; 2]> {
        // Marks of one row reach into the next.
        let down = part.iter().map(|i| {
            let (line, height) = (&self.0[*i], self.0[*i].height());
            (line.top + 0.15 * height, line.bottom - 0.15 * height)
        });
        let halves = self.halves(part, 1, widest(&gaps(down.collect()))?);
        halves.iter().all(|half| !half.is_empty()).then_some(halves)
    }

    fn halves(&self, part: &[usize], axis: usize, gap: &Gap) -> [Vec<usize>; 2] {
        let before = |i: &usize| self.0[*i].middle()[axis] < gap.middle;
        let (first, second) = part.iter().copied().partition(before);
        [first, second]
    }
}

#[derive(Debug, Clone, Copy)]
struct Gap {
    size: f32,
    middle: f32,
}

fn widest(gaps: &[Gap]) -> Option<&Gap> {
    gaps.iter().max_by(|a, b| a.size.total_cmp(&b.size))
}

/// What the stretches leave free between the first and the last.
fn gaps(mut stretches: Vec<(f32, f32)>) -> Vec<Gap> {
    stretches.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut end = stretches.first().map_or(0.0, |first| first.1);
    let mut gaps = Vec::new();
    for (from, to) in stretches {
        if from > end {
            gaps.push(Gap {
                size: from - end,
                middle: (from + end) / 2.0,
            });
        }
        end = end.max(to);
    }
    gaps
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lines 20 high at `(left, top, width)`, on a page turned by `lean`.
    fn page(lines: &[(f32, f32, f32)], lean: f32) -> Vec<Quad> {
        let (sin, cos) = lean.sin_cos();
        let turn = |x: f32, y: f32| [x * cos - y * sin, x * sin + y * cos];
        let line = |(left, top, width): &(f32, f32, f32)| {
            Quad([
                turn(*left, *top),
                turn(left + width, *top),
                turn(left + width, top + 20.0),
                turn(*left, top + 20.0),
            ])
        };
        lines.iter().map(line).collect()
    }

    #[test]
    fn the_heads_of_a_letter_are_read_one_after_the_other() {
        let letter = [
            (500.0, 10.0, 400.0),
            (50.0, 12.0, 300.0),
            (550.0, 40.0, 300.0),
            (80.0, 42.0, 200.0),
            (50.0, 120.0, 850.0),
            (50.0, 150.0, 400.0),
        ];
        let expected = [[1], [3], [0], [2], [4], [5]];
        for lean in [0.0, 0.05, -0.05] {
            assert_eq!(rows(&page(&letter, lean)), expected, "{lean}");
        }
    }

    #[test]
    fn a_table_is_read_along_its_rows() {
        let cells = (0..5).flat_map(|row| {
            [50.0, 300.0, 600.0].map(|left| (left, 10.0 + 40.0 * row as f32, 120.0))
        });
        let read = rows(&page(&cells.collect::<Vec<_>>(), 0.02));
        let expected: Rows = (0..5).map(|r| (3 * r..3 * r + 3).collect()).collect();
        assert_eq!(read, expected);
    }

    #[test]
    fn a_form_is_read_along_its_rows_and_columns_are_not() {
        let form: Vec<_> = (0..4)
            .flat_map(|row| [50.0, 400.0].map(|left| (left, 10.0 + 40.0 * row as f32, 200.0)))
            .collect();
        assert_eq!(rows(&page(&form, 0.0)).len(), 4);

        // The rows of two columns do not stand side by side.
        let columns: Vec<_> = (0..12)
            .map(|i| match i % 2 {
                0 => (50.0, 10.0 + 15.0 * i as f32, 300.0),
                _ => (400.0, 10.0 + 15.0 * i as f32, 300.0),
            })
            .collect();
        let read = rows(&page(&columns, 0.0));
        let expected: Rows = [0, 2, 4, 6, 8, 10, 1, 3, 5, 7, 9, 11]
            .map(|i| vec![i])
            .into();
        assert_eq!(read, expected);
    }

    #[test]
    fn a_page_without_lines_has_no_rows() {
        assert!(rows(&[]).is_empty());
        assert_eq!(rows(&page(&[(10.0, 10.0, 50.0)], 0.0)), [[0]]);
    }
}
