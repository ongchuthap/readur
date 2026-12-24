//! Rectangles at any angle.

pub type Point = [f32; 2];

/// Where a line of text stands: its corners clockwise from the top left one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quad(pub [Point; 4]);

/// A rectangle by its centre, the direction of its width, and its sides.
#[derive(Clone, Copy, Debug)]
pub struct Rectangle {
    pub centre: Point,
    pub along: Point,
    pub width: f32,
    pub height: f32,
}

fn minus(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}

fn dot(a: Point, b: Point) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}

/// `from`, moved `by` times `direction`.
fn moved(from: Point, direction: Point, by: f32) -> Point {
    [from[0] + direction[0] * by, from[1] + direction[1] * by]
}

pub fn distance(a: Point, b: Point) -> f32 {
    minus(a, b)[0].hypot(minus(a, b)[1])
}

impl Quad {
    pub fn width(&self) -> f32 {
        let [a, b, c, d] = self.0;
        distance(a, b).max(distance(d, c))
    }

    pub fn height(&self) -> f32 {
        let [a, b, c, d] = self.0;
        distance(a, d).max(distance(b, c))
    }

    /// With a margin of `share` of its height on every side.
    pub fn with_margin(&self, share: f32) -> Self {
        let [a, b, c, d] = self.0;
        let height = distance(a, d);
        let wide = distance(a, b).max(1e-3);
        let right = minus(b, a).map(|v| v / wide * height * share);
        let down = minus(d, a).map(|v| v * share);
        let shift = |p: Point, x: f32, y: f32| moved(moved(p, right, x), down, y);
        Self([
            shift(a, -1.0, -1.0),
            shift(b, 1.0, -1.0),
            shift(c, 1.0, 1.0),
            shift(d, -1.0, 1.0),
        ])
    }

    /// The same place for text that runs from its top to its bottom.
    pub fn on_its_side(&self) -> Self {
        let [a, b, c, d] = self.0;
        Self([b, c, d, a])
    }
}

impl Rectangle {
    /// The smallest one round `points`, or `None` when they are all on one line.
    pub fn around(points: &[Point]) -> Option<Self> {
        let hull = hull(points);
        let edges = (0..hull.len()).map(|i| (hull[i], hull[(i + 1) % hull.len()]));
        let along_edge = |(a, b): (Point, Point)| {
            let long = distance(a, b);
            let along = minus(b, a).map(|v| v / long);
            let across = [-along[1], along[0]];
            let [(left, right), (top, bottom)] = [along, across].map(|axis| {
                let on_axis = hull.iter().map(|p| dot(*p, axis));
                on_axis.fold((f32::MAX, f32::MIN), |(low, high), v| {
                    (low.min(v), high.max(v))
                })
            });
            let middle = moved([0.0; 2], along, (left + right) / 2.0);
            Self {
                centre: moved(middle, across, (top + bottom) / 2.0),
                along,
                width: right - left,
                height: bottom - top,
            }
        };
        let all = edges.filter(|_| hull.len() > 2).map(along_edge);
        all.min_by(|a, b| (a.width * a.height).total_cmp(&(b.width * b.height)))
    }

    pub fn grown(self, by: f32) -> Self {
        Self {
            width: self.width + 2.0 * by,
            height: self.height + 2.0 * by,
            ..self
        }
    }

    pub fn contains(&self, point: Point) -> bool {
        let from_centre = minus(point, self.centre);
        let across = [-self.along[1], self.along[0]];
        dot(from_centre, self.along).abs() <= self.width / 2.0
            && dot(from_centre, across).abs() <= self.height / 2.0
    }

    pub fn corners(&self) -> [Point; 4] {
        let across = [-self.along[1], self.along[0]];
        [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)].map(|(x, y)| {
            let side = moved(self.centre, self.along, x * self.width);
            moved(side, across, y * self.height)
        })
    }
}

/// Four corners in any order as a [`Quad`].
pub fn upright(corners: [Point; 4]) -> Quad {
    let least = |of: fn(&Point) -> f32| {
        let found = corners.iter().min_by(|a, b| of(a).total_cmp(&of(b)));
        *found.expect("there are four")
    };
    Quad([
        least(|p| p[0] + p[1]),
        least(|p| p[1] - p[0]),
        least(|p| -p[0] - p[1]),
        least(|p| p[0] - p[1]),
    ])
}

/// The corners of the convex outline of `points`.
fn hull(points: &[Point]) -> Vec<Point> {
    let mut points = points.to_vec();
    points.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    points.dedup();
    if points.len() < 3 {
        return points;
    }
    let half = |points: &mut dyn Iterator<Item = Point>| {
        let mut side: Vec<Point> = Vec::new();
        for p in points {
            while let [.., a, b] = side[..] {
                let (ab, ap) = (minus(b, a), minus(p, a));
                if ab[0] * ap[1] - ab[1] * ap[0] > 0.0 {
                    break;
                }
                side.pop();
            }
            side.push(p);
        }
        side.pop();
        side
    };
    let mut hull = half(&mut points.iter().copied());
    hull.extend(half(&mut points.iter().rev().copied()));
    hull
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: Point, b: Point) -> bool {
        distance(a, b) < 0.01
    }

    #[test]
    fn a_leaning_rectangle_is_found_from_the_points_in_it() {
        let leaning = Rectangle {
            centre: [50.0, 30.0],
            along: [0.8, 0.6],
            width: 40.0,
            height: 10.0,
        };
        let mut points = leaning.corners().to_vec();
        points.extend([[50.0, 30.0], [52.0, 31.0], [40.0, 24.0]]);
        let found = Rectangle::around(&points).unwrap();
        let (long, short) = (found.width.max(found.height), found.width.min(found.height));
        assert!((long - 40.0).abs() < 0.01 && (short - 10.0).abs() < 0.01);
        assert!(near(found.centre, [50.0, 30.0]));
        assert!(found.contains([52.0, 31.0]) && !found.contains([50.0, 40.0]));

        assert!(Rectangle::around(&[[0.0, 0.0], [5.0, 5.0], [9.0, 9.0]]).is_none());
        assert!(Rectangle::around(&[]).is_none());
    }

    #[test]
    fn corners_are_told_apart() {
        let quad = Quad([[10.0, 10.0], [90.0, 14.0], [89.0, 34.0], [9.0, 30.0]]);
        let [a, b, c, d] = quad.0;
        assert_eq!(upright([c, a, d, b]), quad);
        assert_eq!(quad.on_its_side().0[0], b);
    }

    #[test]
    fn a_margin_is_a_share_of_the_height_on_every_side() {
        let quad = Quad([[10.0, 10.0], [110.0, 10.0], [110.0, 30.0], [10.0, 30.0]]);
        let [a, b, c, d] = quad.with_margin(0.1).0;
        assert!(near(a, [8.0, 8.0]) && near(b, [112.0, 8.0]));
        assert!(near(c, [112.0, 32.0]) && near(d, [8.0, 32.0]));
    }
}
