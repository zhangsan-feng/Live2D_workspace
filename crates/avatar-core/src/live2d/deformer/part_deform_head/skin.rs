use crate::live2d::{deformer::part_deform::RuntimePart, grip_glue::sample_grid, roles::PartRole};

// Align separate skin meshes to the actual triangles after the base has
// received its local keyforms, jaw motion and camera transform.
pub(in crate::live2d::deformer) fn attach(parts: &mut [RuntimePart]) {
    let Some(index) = parts
        .iter()
        .position(|p| p.role == PartRole::FaceBase && p.meta.visible && !p.meta.turn.legacy)
    else {
        return;
    };
    let (before, tail) = parts.split_at_mut(index);
    let (face, after) = tail.split_first_mut().unwrap();
    let grid = &face.grid;
    if face.base_positions.len() != 2 * (grid.cols + 1) * (grid.rows + 1) {
        return;
    }
    for layer in before.iter_mut().chain(after.iter_mut()) {
        if !matches!(layer.role, PartRole::FaceExtra | PartRole::Blush)
            || layer.meta.turn.legacy
            || !layer.meta.visible
            || layer.meta.turn.local_shape.is_some()
        {
            continue;
        }
        for (rest, out) in layer
            .base_positions
            .chunks_exact(2)
            .zip(layer.deformed_positions.chunks_exact_mut(2))
        {
            let (x, y) = (rest[0], rest[1]);
            if x >= grid.x && x <= grid.x + grid.w && y >= grid.y && y <= grid.y + grid.h {
                out.copy_from_slice(&sample_grid(grid, &face.deformed_positions, x, y));
            }
        }
    }
}
