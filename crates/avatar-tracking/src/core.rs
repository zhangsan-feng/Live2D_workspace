mod hand;
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Debug, Deserialize)]
pub struct OpenPoseFrame {
    pub people: Vec<Person>,
}

#[derive(Debug, Default, Deserialize)]
pub struct Person {
    #[serde(default)]
    pose_keypoints_2d: Vec<f32>,
    #[serde(default)]
    face_keypoints_2d: Vec<f32>,
    hand_left_keypoints_2d: Option<Vec<f32>>,
    hand_right_keypoints_2d: Option<Vec<f32>>,
}

fn point(data: &[f32], i: usize) -> Option<[f32; 2]> {
    let p = data.get(i * 3..i * 3 + 3)?;
    (p.iter().all(|v| v.is_finite()) && p[2] >= 0.35).then_some([p[0], p[1]])
}
fn distance(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
fn ratio(data: &[f32], a: usize, b: usize, c: usize, d: usize) -> Option<f32> {
    let width = distance(point(data, c)?, point(data, d)?);
    let height = distance(point(data, a)?, point(data, b)?);
    (width > 0.001).then_some(height / width)
}

/// Project pupil onto the eye-corner coordinate frame, removing image roll.
fn eye_gaze(data: &[f32], a: usize, b: usize, pupil: usize) -> Option<[f32; 2]> {
    let (a, b, p) = (point(data, a)?, point(data, b)?, point(data, pupil)?);
    let width = distance(a, b);
    if width <= 0.001 {
        return None;
    }
    let axis = [(b[0] - a[0]) / width, (b[1] - a[1]) / width];
    let delta = [p[0] - (a[0] + b[0]) * 0.5, p[1] - (a[1] + b[1]) * 0.5];
    let x = (delta[0] * axis[0] + delta[1] * axis[1]) / width;
    let y = (-delta[0] * axis[1] + delta[1] * axis[0]) / width;
    // Implausible pupil positions indicate an occlusion or incorrect landmark.
    if x.abs() > 0.55 || y.abs() > 0.4 {
        return None;
    }
    Some([(x * 4.0).clamp(-1.0, 1.0), (-y * 5.0).clamp(-1.0, 1.0)])
}

impl OpenPoseFrame {
    /// The provider should select the subject and place them first.
    /// Coordinates are image-space (+x right, +y down), using BODY_25 and Face70.
    pub fn parameters(&self) -> BTreeMap<String, f32> {
        let mut out = BTreeMap::new();
        let Some(person) = self.people.first() else {
            return out;
        };
        let body = &person.pose_keypoints_2d;
        let face = &person.face_keypoints_2d;
        for (left, points) in [
            (true, &person.hand_left_keypoints_2d),
            (false, &person.hand_right_keypoints_2d),
        ] {
            if let Some(points) = points {
                hand::map_hand(&mut out, body, points, left);
            }
        }
        if let (Some(neck), Some(hip)) = (point(body, 1), point(body, 8)) {
            let tilt = (neck[0] - hip[0]).atan2(hip[1] - neck[1]).to_degrees();
            out.insert("ParamBodyAngleZ".into(), tilt.clamp(-12.0, 12.0));
        }
        for (shoulder, elbow, id) in [(5, 6, "ParamArmL"), (2, 3, "ParamArmR")] {
            if let (Some(s), Some(e)) = (point(body, shoulder), point(body, elbow)) {
                let len = distance(s, e);
                if len > 0.001 {
                    out.insert(id.into(), ((s[1] - e[1]) / len).clamp(-1.0, 1.0));
                }
            }
        }
        if let (Some(l), Some(r)) = (point(face, 36), point(face, 45)) {
            out.insert(
                "ParamAngleZ".into(),
                (r[1] - l[1])
                    .atan2(r[0] - l[0])
                    .to_degrees()
                    .clamp(-30.0, 30.0),
            );
        }
        for (a, b, c, d, id) in [
            (43, 47, 42, 45, "ParamEyeLOpen"),
            (37, 41, 36, 39, "ParamEyeROpen"),
        ] {
            if let Some(v) = ratio(face, a, b, c, d) {
                out.insert(id.into(), (v / 0.28).clamp(0.0, 1.25));
            }
        }
        // Face70 indices 68/69 are pupil landmarks. Require both eyes and consistent
        // directions; do not synthesize independent gaze when confidence is missing.
        if let (Some(r), Some(l)) = (eye_gaze(face, 36, 39, 68), eye_gaze(face, 42, 45, 69)) {
            if (r[0] - l[0]).abs() <= 0.65 && (r[1] - l[1]).abs() <= 0.65 {
                out.insert("ParamEyeBallX".into(), (r[0] + l[0]) * 0.5);
                out.insert("ParamEyeBallY".into(), (r[1] + l[1]) * 0.5);
            }
        }
        if let Some(v) = ratio(face, 62, 66, 60, 64) {
            out.insert("ParamMouthOpenY".into(), (v * 1.8).clamp(0.0, 1.0));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn face70_binocular_gaze_does_not_invent_cross_eye() {
        let mut face = vec![0.0; 210];
        for (i, p) in [
            (36, [0., 0., 1.]),
            (39, [10., 0., 1.]),
            (42, [20., 0., 1.]),
            (45, [30., 0., 1.]),
            (68, [7., 1., 1.]),
            (69, [27., 1., 1.]),
        ] {
            face[i * 3..i * 3 + 3].copy_from_slice(&p);
        }
        let mut frame = OpenPoseFrame {
            people: vec![Person {
                pose_keypoints_2d: vec![],
                face_keypoints_2d: face,
                ..Default::default()
            }],
        };
        let p = frame.parameters();
        assert!(p["ParamEyeBallX"] > 0.7 && p["ParamEyeBallY"] < 0.0);
        frame.people[0].face_keypoints_2d[69 * 3] = 23.0;
        assert!(!frame.parameters().contains_key("ParamEyeBallX"));
    }

    #[test]
    fn maps_confident_body_and_rejects_missing_points() {
        let mut body = vec![0.0; 75];
        for (i, p) in [
            (1, [10., 10., 1.]),
            (8, [10., 20., 1.]),
            (5, [10., 10., 1.]),
            (6, [10., 5., 1.]),
        ] {
            body[i * 3..i * 3 + 3].copy_from_slice(&p);
        }
        let frame = OpenPoseFrame {
            people: vec![Person {
                pose_keypoints_2d: body,
                face_keypoints_2d: vec![],
                ..Default::default()
            }],
        };
        let params = frame.parameters();
        assert_eq!(params["ParamBodyAngleZ"], 0.0);
        assert_eq!(params["ParamArmL"], 1.0);
        assert!(!params.contains_key("ParamArmR"));
    }
}
