use super::{BTreeMap, point};
use avatar_core::live2d::skeleton2d::{Point, angle_between, length, sub};

fn direction(data: &[f32], a: usize, b: usize) -> Option<Point> {
    let vector = sub(point(data, b)?, point(data, a)?);
    (length(vector) > 0.001).then_some(vector)
}

fn curl(hand: &[f32], first: usize) -> Option<f32> {
    let a = direction(hand, first, first + 1)?;
    let b = direction(hand, first + 1, first + 2)?;
    let c = direction(hand, first + 2, first + 3)?;
    let bend = angle_between(a, b).abs() + angle_between(b, c).abs();
    Some((bend / 2.8).clamp(0.0, 1.0))
}

pub(super) fn map_hand(out: &mut BTreeMap<String, f32>, body: &[f32], hand: &[f32], left: bool) {
    if hand.len() < 21 * 3 {
        return;
    }
    let (side, shoulder, elbow, wrist, sign) = if left {
        ('L', 5, 6, 7, -1.0)
    } else {
        ('R', 2, 3, 4, 1.0)
    };
    if let Some(forearm) = direction(body, elbow, wrist) {
        if let Some(upper) = direction(body, shoulder, elbow) {
            let bend = angle_between(upper, forearm).abs();
            out.insert(format!("ParamElbow{side}"), (bend / 1.65).min(1.0));
        }
        if let Some(palm) = direction(hand, 0, 9) {
            let twist = angle_between(forearm, palm) * sign;
            out.insert(format!("ParamWrist{side}"), (twist / 0.65).clamp(-1.0, 1.0));
        }
    }
    for i in 0..5 {
        if let Some(value) = curl(hand, 1 + i * 4) {
            out.insert(format!("ParamHand{side}Finger{}Curl", i + 1), value);
        }
    }
    if let (Some(index), Some(pinky)) = (direction(hand, 5, 8), direction(hand, 17, 20)) {
        let fan = angle_between(index, pinky).abs();
        out.insert(
            format!("ParamHand{side}Spread"),
            ((fan - 0.22) / 0.46).clamp(-1.0, 1.0),
        );
    }
}
