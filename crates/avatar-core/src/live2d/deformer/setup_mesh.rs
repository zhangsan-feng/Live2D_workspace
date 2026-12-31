//! Shared setup mesh generation for runtime and source-image authoring.
use super::anchors::{BuiltPartMesh, BustMode};
use super::*;
use crate::live2d::{manifest::PartMeta, roles::ResolvedRole};

pub fn is_grip_target(manifest: &RigManifest, id: &str) -> bool {
    manifest.parts.iter().any(|p| {
        p.grip
            .as_ref()
            .is_some_and(|g| g.part == id || g.part2.as_deref() == Some(id))
    })
}

pub fn build_setup_mesh(
    manifest: &RigManifest,
    meta: &PartMeta,
    is_grip_target: bool,
) -> (ResolvedRole, BustMode, BuiltPartMesh) {
    let mut resolved = resolve_role(
        &meta.id,
        &meta.group,
        meta.role.as_deref(),
        meta.side.as_deref(),
        meta.role_as.as_deref(),
    );
    // If `back_hair` is sliced into same-bounds numeric tiles (`back_hair_2..N`),
    // keep tile 1 on the same `HairBackStrand` deformation path as its siblings.
    if resolved.role == PartRole::BackHairWarp
        && manifest.parts.iter().any(|other| {
            other.bounds == meta.bounds
                && other
                    .id
                    .strip_prefix(&meta.id)
                    .and_then(|s| s.strip_prefix('_'))
                    .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        })
    {
        resolved.role = PartRole::HairBackStrand;
    }
    let bust_mode = classify_bust_mode(resolved.role, meta, manifest.bust);
    // Low-resolution grids need enough samples to resolve individual fingers.
    let mut refined;
    let single_arm = match meta.id.as_str() {
        "arm_R" => !manifest.parts.iter().any(|p| p.id.starts_with("hand_R")),
        "arm_L" => !manifest.parts.iter().any(|p| p.id.starts_with("hand_L")),
        _ => false,
    };
    let rows = meta.mesh_rows.max(if single_arm { 24 } else { 10 });
    let mesh_meta = if manifest.render.eye_lids.is_some()
        && matches!(
            resolved.role,
            PartRole::EyeLashesUpper | PartRole::EyeClosed
        )
        && meta.mesh.is_none()
        && meta.grip.is_none()
        && meta.mesh_rows <= 64
    {
        refined = meta.clone();
        refined.mesh_cols = meta.bounds.w.ceil().clamp(8., 256.) as usize;
        &refined
    } else if (single_arm || classify_hand_part(&meta.id).is_some())
        && meta.mesh.is_none()
        && meta.grip.is_none()
        && (meta.mesh_cols < 10 || meta.mesh_rows < rows)
        && meta.mesh_cols.max(10).saturating_mul(rows) < 60_000
    {
        refined = meta.clone();
        refined.mesh_cols = meta.mesh_cols.max(10);
        refined.mesh_rows = rows;
        &refined
    } else {
        meta
    };
    let built = if resolved.role == PartRole::HairBangs
        && manifest.face_turn.version == 2
        && !meta.turn.legacy
        && manifest.face_turn.hair_model != "legacy"
        && !is_grip_target
        && bust_mode == anchors::BustMode::None
    {
        anchors::build_fringe_mesh(mesh_meta)
    } else {
        build_part_mesh(
            mesh_meta,
            resolved.role,
            bust_mode,
            manifest.bust,
            is_grip_target,
        )
    };
    (resolved, bust_mode, built)
}
