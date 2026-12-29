use super::*;
use avatar_core::live2d::strand::StrandSpec;

fn spec(compress: bool) -> StrandSpec {
    StrandSpec {
        anchor: [0., 0.],
        rest: vec![[0., 60.]; 4],
        damping: 4.,
        restore: 36.,
        gravity: [0., 190.],
        wind: [0.; 2],
        angle_limit: 0.75,
        compress,
        depth: 0.,
        keep_out: vec![],
        channels: vec![],
        output_scales: vec![],
        compression_gain: 0.000012,
        compression_limit: 0.035,
    }
}

fn replay(fps: usize) -> (f32, f32, f32, [f32; 4]) {
    let mut solver = Pendulum::new(spec(false));
    let mut peak = [0.; 4];
    let mut time = [0.; 4];
    let mut error: f32 = 0.;
    let mut reversed = false;
    for i in 0..=fps * 2 {
        let t = i as f32 / fps as f32;
        let x = 58. * (t * 5.).min(1.);
        solver.advance(
            1. / fps as f32,
            Anchor {
                position: [x, 0.],
                angle: 0.,
            },
        );
        let motion = solver.motion();
        for k in 0..4 {
            let shift = motion.offsets[k + 1][0].abs();
            if shift > peak[k] {
                peak[k] = shift;
                time[k] = t;
            }
            let a = solver.positions()[k];
            let b = solver.positions()[k + 1];
            error = error.max(((b[0] - a[0]).hypot(b[1] - a[1]) / 60. - 1.).abs());
        }
        let points = solver.positions();
        let slope = |i: usize| points[i + 1][0] - points[i][0];
        reversed |= t > 0.2 && slope(0) * slope(3) < -1.;
    }
    println!("fps={fps} peak={peak:?} time={time:?} length_error={error} reverse={reversed}");
    assert!(reversed);
    (peak[3], time[3], error, time)
}

#[test]
fn replay_and_phase() {
    let reference = replay(120);
    for fps in [30, 60] {
        let other = replay(fps);
        assert!((other.0 / reference.0 - 1.).abs() <= 0.05);
        assert!((other.1 - reference.1).abs() <= 0.0167);
        assert!(other.2 <= 0.01);
    }
    assert!(reference.2 <= 0.01);
    assert!(reference.3.windows(2).all(|pair| pair[1] > pair[0]));
}

#[test]
fn nod_and_reset() {
    let mut hair = Pendulum::new(spec(true));
    let mut pendant = Pendulum::new(spec(false));
    let mut min = 0_f32;
    let mut max = 0_f32;
    for i in 0..=240 {
        let y = 28. * (i as f32 / 120. * 10.).sin();
        let root = Anchor {
            position: [0., y],
            angle: 0.,
        };
        hair.advance(1. / 120., root);
        pendant.advance(1. / 120., root);
        let motion = hair.motion();
        min = min.min(motion.compression);
        max = max.max(motion.compression);
        assert_eq!(pendant.motion().compression, 0.);
        assert!(pendant.motion().offsets[4][1].abs() < 0.001);
    }
    println!("nod compression {min}..{max}, rigid=0");
    assert!(min < -0.002 && max > 0.002);
    hair.advance(
        1. / 120.,
        Anchor {
            position: [1000., 0.],
            angle: 0.,
        },
    );
    assert_eq!(hair.motion().offsets[4], [0.; 2]);
    assert_eq!(hair.motion().compression, 0.);
}
