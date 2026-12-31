//! Hand layer naming and automatic wrist → finger chains.
use super::{core::*, spring::BoneParamDriver};
use crate::live2d::{PartMeta, motion::classify_hand_part, params::Live2DParams};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Finger {
    pub index: usize,
    pub segment: usize,
    pub paired: bool,
}

pub(crate) fn finger(part: &PartMeta) -> Option<Finger> {
    let (_, gesture) = classify_hand_part(&part.id)?;
    let suffix = part.id.get(7..)?.trim_start_matches('_');
    let suffix = if gesture == 0 {
        suffix
    } else {
        suffix.split_once('_')?.1
    };
    let suffix = suffix
        .strip_prefix("palm_")
        .or_else(|| suffix.strip_prefix("back_"))
        .unwrap_or(suffix);
    if matches!(suffix, "" | "2" | "palm" | "back" | "wrist") {
        return None;
    }
    let zh = &part.name_zh;
    if gesture != 0 && suffix.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let names = [
        ("thumb", "拇指"),
        ("index", "食指"),
        ("middle", "中指"),
        ("ring", "无名指"),
        ("pinky", "小指"),
    ];
    let named = names.iter().enumerate().find(|(i, (name, chinese))| {
        suffix.starts_with(name)
            || suffix.starts_with(chinese)
            || (*i == 0 && suffix.starts_with("大拇指"))
            || suffix.strip_prefix("finger").is_some_and(|n| {
                n.as_bytes().first() == Some(&(b'1' + *i as u8))
                    && !n.as_bytes().get(1).is_some_and(u8::is_ascii_digit)
            })
    });
    let (index, paired) = if gesture == 0 && matches!(suffix, "3" | "4" | "5") {
        let i = (suffix.as_bytes()[0] - b'3') as usize;
        ([0, 1, 3][i], i != 0)
    } else if suffix.contains("食中指") || (suffix.contains("食指") && suffix.contains("中指"))
    {
        (1, true)
    } else if suffix.contains("无名小指") || (suffix.contains("无名指") && suffix.contains("小指"))
    {
        (3, true)
    } else if let Some((i, _)) = named {
        (i, false)
    } else if zh.contains("食中指") || (zh.contains("食指") && zh.contains("中指")) {
        (1, true)
    } else if zh.contains("无名小指") || (zh.contains("无名指") && zh.contains("小指")) {
        (3, true)
    } else {
        (names.iter().position(|(_, name)| zh.contains(name))?, false)
    };
    let segment = if suffix.contains("distal")
        || suffix.contains("指尖")
        || suffix.contains("末节")
        || zh.contains("指尖")
        || zh.contains("末节")
    {
        if index == 0 { 1 } else { 2 }
    } else if suffix
        .strip_prefix("middle")
        .unwrap_or(suffix)
        .contains("mid")
        || suffix.contains("中节")
        || zh.contains("中节")
    {
        1
    } else {
        0
    };
    Some(Finger {
        index,
        segment: if paired { 0 } else { segment },
        paired,
    })
}

pub(crate) fn wrist_part(part: &PartMeta) -> bool {
    matches!(
        part.id.as_str(),
        "hand_L" | "hand_R" | "hand_L_2" | "hand_R_2"
    ) || part.id.ends_with("_wrist")
        || part.id.ends_with("_palm")
        || part.id.ends_with("_back")
}

pub(crate) fn finger_curl(params: &Live2DParams, side: char, index: usize) -> f32 {
    let raw = params
        .get(crate::live2d::params::CURL_IDS[usize::from(side == 'L')][index])
        .clamp(0.0, 1.0);
    let breath = (params.get("ParamBreath") - 0.5) * 0.035;
    (raw + breath * (1.0 - raw)).clamp(0.0, 1.0)
}

fn finger_channel(id: &str) -> Option<(char, usize)> {
    let side = id.strip_prefix("ParamHand")?.as_bytes().first()?;
    let side = match side {
        b'L' => 'L',
        b'R' => 'R',
        _ => return None,
    };
    let ids = crate::live2d::params::CURL_IDS[usize::from(side == 'L')];
    ids.iter()
        .position(|&key| key == id)
        .map(|index| (side, index))
}

/// Rotate only the root of each finger chain. All segments then share the
/// same fan angle, including at the joints of a foreshortened finger.
pub fn finger_spread(rig: &SkeletonRig, bone: &TreeBone, params: &Live2DParams) -> f32 {
    let Some((side, index)) = bone.driver.as_ref().and_then(|d| finger_channel(&d.param)) else {
        return 0.0;
    };
    let (wrist, spread, sign) = if side == 'L' {
        ("ParamWristL", "ParamHandLSpread", -1.0)
    } else {
        ("ParamWristR", "ParamHandRSpread", 1.0)
    };
    if !bone
        .parent
        .and_then(|i| rig.bones[i].driver.as_ref())
        .is_some_and(|d| d.param == wrist)
    {
        return 0.0;
    }
    let offset = index as f32
        + if bone.name.contains("双指") {
            0.5
        } else {
            0.0
        };
    (offset - 2.0) * sign * 0.14 * params.get(spread).clamp(-1.0, 1.0)
}

/// The driver input is shared by immediate FK and the spring-filtered runtime.
pub fn driver_value(bone: &TreeBone, driver: &BoneParamDriver, params: &Live2DParams) -> f32 {
    let Some((side, index)) = finger_channel(&driver.param) else {
        let raw = params.get(&driver.param);
        return match driver.param.as_str() {
            "ParamBodyAngleX" => raw / 15.0,
            "ParamBodyAngleY" => raw / 10.0,
            "ParamBodyAngleZ" => raw / 12.0,
            "ParamBreath" => (raw - 0.5) * 2.0,
            "ParamAngleX" | "ParamAngleY" | "ParamAngleZ" => raw / 30.0,
            _ => raw,
        };
    };
    let curl = finger_curl(params, side, index);
    if bone.name.contains("双指") && index < 4 {
        (curl + finger_curl(params, side, index + 1)) * 0.5
    } else {
        curl
    }
}

/// Returns `true` when `part` is a numeric soft-feathered slice (`hand_*_3/4/5`) sharing the
/// exact full-hand bounds and wrist pivot of its base hand strip (`hand_*` / `hand_*_2`), rather
/// than a separately cropped, independently pivoted finger mesh. Splitting such co-bounded slices
/// onto diverging finger bones tears feathered seams apart.
fn is_shared_canvas_slice(part: &PartMeta, parts: &[PartMeta], left: bool) -> bool {
    let prefix = if left { "hand_L" } else { "hand_R" };
    let Some(suffix) = part.id.strip_prefix(prefix).and_then(|s| s.strip_prefix('_')) else {
        return false;
    };
    if !matches!(suffix, "3" | "4" | "5") {
        return false;
    }
    let Some(base) = parts.iter().find(|p| {
        p.id == prefix || p.id == format!("{prefix}_2")
    }) else {
        return false;
    };
    let same_bounds = (part.bounds.x - base.bounds.x).abs() < 1.5
        && (part.bounds.y - base.bounds.y).abs() < 1.5
        && (part.bounds.w - base.bounds.w).abs() < 1.5
        && (part.bounds.h - base.bounds.h).abs() < 1.5;
    let same_pivot = length(sub(part.pivot, base.pivot)) < 2.0;
    same_bounds && same_pivot
}

/// Upgrade a generated or persisted skeleton in memory. Only rigid wrist
/// bindings are candidates, so painted weights and existing chains win.
pub fn bind_hand_fingers(rig: &mut SkeletonRig, parts: &[PartMeta]) {
    for (left, side, label) in [(true, 'L', "左"), (false, 'R', "右")] {
        let wrist_id = format!("ParamWrist{side}");
        let Some(wrist) = rig
            .bones
            .iter()
            .position(|b| b.driver.as_ref().is_some_and(|d| d.param == wrist_id))
        else {
            continue;
        };
        let wrist_skin = LayerSkin::rigid(wrist);
        let mut layers = Vec::new();
        for part in parts {
            let Some((is_left, gesture)) = classify_hand_part(&part.id) else {
                continue;
            };
            if is_left == left
                && rig.layers.get(&part.id) == Some(&wrist_skin)
                && !is_shared_canvas_slice(part, parts, left)
                && let Some(f) = finger(part)
            {
                layers.push((part, f, gesture));
            }
        }
        if layers.is_empty() {
            continue;
        }
        let origin = rig.bones[wrist].head;
        let axis = sub(rig.bones[wrist].tail, origin);
        let across = [axis[1], -axis[0]];
        let sign = if left { -1.0 } else { 1.0 };
        for gesture in 0..=5 {
            for index in 0..5 {
                for paired in [false, true] {
                    let group: Vec<_> = layers
                        .iter()
                        .filter(|(_, f, g)| *g == gesture && f.index == index && f.paired == paired)
                        .map(|(p, f, _)| (*p, *f))
                        .collect();
                    let Some(last) = group.iter().map(|(_, f)| f.segment).max() else {
                        continue;
                    };
                    if rig.bones.len() + last >= MAX_TREE_BONES {
                        continue;
                    }
                    let name = ["拇指", "食指", "中指", "无名指", "小指"][index];
                    let variant = ["", "张手", "指向", "握拳", "比耶", "比心"][gesture as usize];
                    let pair = if paired { "双指" } else { "" };
                    let param = crate::live2d::params::CURL_IDS[usize::from(left)][index];
                    let lateral =
                        [0.24, 0.12, 0.02, -0.09, -0.19][index] - if paired { 0.05 } else { 0.0 };
                    let base = if index == 0 { 0.31 } else { 0.49 };
                    let stride = (1.0 - base) / (last + 1) as f32;
                    let joint = |n: usize| {
                        let authored = group
                            .iter()
                            .filter(|(_, f)| f.segment == n)
                            .map(|(p, _)| p.pivot)
                            .find(|p| {
                                valid_point(*p) && length(sub(*p, origin)) > 0.12 * length(axis)
                            });
                        authored.unwrap_or_else(|| {
                            add(
                                add(origin, mul(axis, base + stride * n as f32)),
                                mul(across, lateral * sign),
                            )
                        })
                    };
                    let mut parent = wrist;
                    for segment in 0..=last {
                        let head = if parent == wrist {
                            joint(segment)
                        } else {
                            rig.bones[parent].tail
                        };
                        let mut tail = joint(segment + 1);
                        if segment == last && length(sub(head, origin)) > 0.12 * length(axis) {
                            let bounds = group
                                .iter()
                                .find(|(_, f)| f.segment == segment)
                                .unwrap()
                                .0
                                .bounds;
                            let tip = [bounds.x + bounds.w * 0.5, bounds.y + bounds.h];
                            if length(sub(tip, head)) > 1.0
                                && length(sub(tip, head)) < length(axis) * 0.65
                            {
                                tail = tip;
                            }
                        }
                        if length(sub(tail, head)) < 1.0 {
                            tail = add(head, mul(axis, stride));
                        }
                        let mut bone = TreeBone::new(
                            format!(
                                "{label}{variant}{name}{pair}{}",
                                ["根", "中", "尖"][segment]
                            ),
                            Some(parent),
                            head,
                            tail,
                        );
                        // Opposite sides of the palm curl toward its centre.
                        let rotation = match index {
                            0 => 0.48,
                            1 | 2 => 0.30,
                            _ => -0.30,
                        };
                        bone.driver = Some(
                            BoneParamDriver::new(param, sign * rotation, 0.0)
                                .with_scale(-0.38, -0.07)
                                .with_spring(8.5 - segment as f32 * 0.7, 0.88, 0.85),
                        );
                        parent = rig.bones.len();
                        rig.bones.push(bone);
                        for (part, _) in group.iter().filter(|(_, f)| f.segment == segment) {
                            rig.layers.insert(part.id.clone(), LayerSkin::rigid(parent));
                        }
                    }
                }
            }
        }
    }
}
