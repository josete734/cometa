//! One turn around a point ahead of the drone, a radius away: it starts on the
//! circle already. Scene metres relative to the start, never a real place.
use std::f64::consts::FRAC_PI_2;

/// How far round is told in quarters of a turn.
const QUARTERS: u8 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Orbit {
    radius: u8,
    /// Seen from above.
    pub clockwise: bool,
}

impl Default for Orbit {
    fn default() -> Self {
        Self::new(4, true)
    }
}

impl Orbit {
    /// Metres. A wider one would brush the oak on the left of the clearing.
    pub const RADIUS: [u8; 2] = [3, 5];

    pub const fn new(radius: u8, clockwise: bool) -> Self {
        let [least, most] = Self::RADIUS;
        let radius = if radius < least {
            least
        } else if radius > most {
            most
        } else {
            radius
        };
        Self { radius, clockwise }
    }

    pub fn radius(self) -> f64 {
        f64::from(self.radius)
    }

    pub fn centre(self) -> [f64; 2] {
        [0., self.radius()]
    }

    /// The point of the circle `turned` radians after the start.
    pub fn at(self, turned: f64) -> [f64; 2] {
        self.polar(turned, self.radius())
    }

    fn polar(self, turned: f64, away: f64) -> [f64; 2] {
        let (sin, cos) = turned.sin_cos();
        let side = if self.clockwise { -away } else { away };
        [side * sin, self.radius() - away * cos]
    }

    /// Radians from the start to the direction in which `[x, y]` lies, the way
    /// it is flown. It wraps after half a turn.
    pub(super) fn turned(self, [x, y]: [f64; 2]) -> f64 {
        (if self.clockwise { -x } else { x }).atan2(self.radius() - y)
    }

    /// The circle in the order it is flown, a line for each quarter.
    pub fn quarters(self) -> Vec<Vec<[f64; 2]>> {
        (0..QUARTERS)
            .map(|quarter| {
                (0..=12)
                    .map(|i| self.at((f64::from(quarter) + f64::from(i) / 12.) * FRAC_PI_2))
                    .collect()
            })
            .collect()
    }

    /// An arrowhead in the middle of each quarter, to tell the direction.
    pub fn arrows(self) -> Vec<Vec<[f64; 2]>> {
        let (radius, back) = (self.radius(), 0.6 / self.radius());
        (0..QUARTERS)
            .map(|quarter| {
                let tip = (f64::from(quarter) + 0.5) * FRAC_PI_2;
                vec![
                    self.polar(tip - back, radius - 0.5),
                    self.at(tip),
                    self.polar(tip - back, radius + 0.5),
                ]
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Orbit; 6] = [
        Orbit::new(3, true),
        Orbit::new(4, true),
        Orbit::new(5, true),
        Orbit::new(3, false),
        Orbit::new(4, false),
        Orbit::new(5, false),
    ];

    fn near([a, b]: [f64; 2], [x, y]: [f64; 2]) -> bool {
        (a - x).hypot(b - y) < 1e-9
    }

    #[test]
    fn the_circle_starts_at_the_drone_and_turns_the_way_it_says() {
        for orbit in ALL {
            let r = orbit.radius();
            let left = if orbit.clockwise { -r } else { r };
            for (quarter, place) in [[0., 0.], [left, r], [0., 2. * r], [-left, r]]
                .into_iter()
                .enumerate()
            {
                assert!(near(orbit.at(quarter as f64 * FRAC_PI_2), place));
            }
            for degrees in -179..=180 {
                let turned = f64::from(degrees).to_radians();
                assert!((orbit.turned(orbit.at(turned)) - turned).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn the_quarters_join_and_the_arrows_point_the_way_it_flies() {
        for orbit in ALL {
            let quarters = orbit.quarters();
            for (i, line) in quarters.iter().enumerate() {
                assert!(near(
                    line[line.len() - 1],
                    quarters[(i + 1) % quarters.len()][0]
                ));
            }
            for arrow in orbit.arrows() {
                let [a, tip, b] = arrow[..] else { panic!() };
                assert!(orbit.turned(a) < orbit.turned(tip) || orbit.turned(tip) < -3.);
                assert!((orbit.turned(a) - orbit.turned(b)).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn a_radius_out_of_reach_is_brought_back() {
        assert_eq!(Orbit::new(0, true).radius(), 3.);
        assert_eq!(Orbit::new(u8::MAX, false).radius(), 5.);
    }
}
