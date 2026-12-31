//! Read-only F4 review of the most recent simulator exercise. Playback only
//! moves a local clock. The guide, simulator, flight journal and map stay put.
use cometa_core::demo_guide::Sample;

/// Clamp at the last actual observation. Never extrapolate a lost reference.
pub(crate) fn interpolate(samples: &[Sample], at: f64) -> Option<Sample> {
    let i = samples.partition_point(|s| s.t <= at);
    if i == 0 {
        return samples.first().copied();
    }
    let a = samples[i - 1];
    let Some(b) = samples.get(i) else {
        return Some(a);
    };
    let u = (at - a.t) / (b.t - a.t);
    let between = |a: [f64; 2], b: [f64; 2]| std::array::from_fn(|i| a[i] + u * (b[i] - a[i]));
    Some(Sample {
        t: at,
        drone: between(a.drone, b.drone),
        target: between(a.target, b.target),
        height: a.height + u * (b.height - a.height),
        air: std::array::from_fn(|i| a.air[i] + u * (b.air[i] - a.air[i])),
        // The short way round, also across north.
        yaw: (a.yaw + u * ((b.yaw - a.yaw + 180.).rem_euclid(360.) - 180.)).rem_euclid(360.),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_interpolates_but_never_extrapolates_the_target_after_loss() {
        let first = Sample {
            t: 0.,
            drone: [1., 2.],
            target: [2., 4.],
            height: 3.,
            air: [2., 0., 1.],
            yaw: 350.,
        };
        let last = Sample {
            t: 1.,
            drone: [5., 6.],
            target: [6., 8.],
            height: 7.,
            air: [6., -4., -1.],
            yaw: 30.,
        };
        assert_eq!(interpolate(&[], 3.), None);
        assert_eq!(interpolate(&[first], 0.), Some(first));
        let samples = [first, last];
        let middle = interpolate(&samples, 0.25).unwrap();
        assert_eq!(middle.target, [3., 5.]);
        assert_eq!(middle.drone, [2., 3.]);
        assert_eq!(middle.height, 4.);
        assert_eq!(middle.air, [3., -1., 0.5]);
        assert_eq!(middle.yaw, 0.);
        assert_eq!(interpolate(&samples, 0.5).unwrap().yaw, 10.);
        // The other way round it does not turn through the south either.
        let back = [Sample { yaw: 30., ..first }, Sample { yaw: 350., ..last }];
        assert_eq!(interpolate(&back, 0.75).unwrap().yaw, 0.);
        assert_eq!(interpolate(&samples, 3.), Some(last));
    }
}
