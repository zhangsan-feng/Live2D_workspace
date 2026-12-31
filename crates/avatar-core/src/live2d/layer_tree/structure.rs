//! Generic hierarchy, clipping and layer-order editing.
use super::core::*;

pub(super) fn set_flip_rules(
    tree: &mut LayerTree2D,
    node: NodeId,
    rules: Vec<LayerFlipRule>,
) -> Result<bool, String> {
    if rules.len() > 128
        || rules.iter().any(|r| {
            tree.parameter_spec(&r.param).is_none()
                || !r.direction.is_finite()
                || r.direction == 0.0
                || !r.threshold.is_finite()
                || !r.hysteresis.is_finite()
                || r.hysteresis < 0.0
                || !r.z_shift.is_finite()
        })
    {
        return Err("Invalid layer order rule".into());
    }
    let n = tree.node_mut(node).ok_or("Unknown node")?;
    if n.flip_rules == rules {
        return Ok(false);
    }
    n.flip_rules = rules;
    Ok(true)
}

pub(super) fn set_mask(
    tree: &mut LayerTree2D,
    node: NodeId,
    clip_by: Option<String>,
    invert: bool,
    mask_only: bool,
) -> Result<bool, String> {
    if clip_by
        .as_ref()
        .is_some_and(|id| tree.find_by_part(id).is_none())
    {
        return Err("Unknown mask layer".into());
    }
    let n = tree.node_mut(node).ok_or("Unknown node")?;
    let old = n.kind.clone();
    let LayerNodeKind::ArtLayer {
        clip_by: clip,
        clip_invert,
        mask_only: only,
        ..
    } = &mut n.kind
    else {
        return Err("Only artwork can use a mask".into());
    };
    *clip = clip_by;
    *clip_invert = invert;
    *only = mask_only;
    if n.kind == old {
        return Ok(false);
    }
    if !tree.valid() {
        tree.nodes[node].kind = old;
        return Err("Mask dependency cycle".into());
    }
    Ok(true)
}

pub(super) fn move_sibling(
    tree: &mut LayerTree2D,
    node: NodeId,
    delta: i32,
) -> Result<bool, String> {
    let parent = tree
        .node(node)
        .and_then(|n| n.parent)
        .ok_or("Root cannot move")?;
    let siblings = &mut tree.nodes[parent].children;
    let index = siblings
        .iter()
        .position(|&id| id == node)
        .ok_or("Invalid hierarchy")?;
    let next = (index as i64 + delta as i64).clamp(0, siblings.len() as i64 - 1) as usize;
    if index == next {
        return Ok(false);
    }
    let id = siblings.remove(index);
    siblings.insert(next, id);
    Ok(true)
}

pub(super) fn remove_empty_group(tree: &mut LayerTree2D, node: NodeId) -> Result<bool, String> {
    let n = tree.node(node).ok_or("Unknown node")?;
    if !n.is_group() || !n.children.is_empty() || n.parent.is_none() {
        return Err("Only an empty non-root group can be removed".into());
    }
    tree.nodes.remove(node);
    for (id, n) in tree.nodes.iter_mut().enumerate() {
        n.id = id;
        n.children.retain(|&c| c != node);
        for c in &mut n.children {
            if *c > node {
                *c -= 1;
            }
        }
        if let Some(p) = n.parent.as_mut() {
            if *p > node {
                *p -= 1;
            }
        }
    }
    for e in &mut tree.draw_order {
        if e.node_id > node {
            e.node_id -= 1;
        }
    }
    if tree.root > node {
        tree.root -= 1;
    }
    Ok(true)
}

pub(super) fn move_relative(
    tree: &mut LayerTree2D,
    node: NodeId,
    target: NodeId,
    after: bool,
) -> Result<bool, String> {
    if node == target {
        return Ok(false);
    }
    let from = tree
        .node(node)
        .and_then(|n| n.parent)
        .ok_or("Root cannot move")?;
    let to = tree
        .node(target)
        .and_then(|n| n.parent)
        .ok_or("Cannot reorder around root")?;
    if tree.is_ancestor(node, to) {
        return Err("Cannot move into own subtree".into());
    }
    tree.nodes[from].children.retain(|&id| id != node);
    let siblings = &mut tree.nodes[to].children;
    let pos = siblings
        .iter()
        .position(|&id| id == target)
        .ok_or("Unknown target")?;
    siblings.insert(pos + usize::from(after), node);
    tree.nodes[node].parent = Some(to);
    Ok(true)
}

/// Duplicate group settings as a reusable group; imported artwork is not cloned.
pub(super) fn duplicate_group(tree: &mut LayerTree2D, node: NodeId) -> Result<bool, String> {
    let n = tree
        .node(node)
        .filter(|n| n.is_group())
        .ok_or("Only a group can be copied")?
        .clone();
    let parent = n.parent.ok_or("Root cannot be duplicated")?;
    let mut serial = tree.nodes.len();
    while tree
        .nodes
        .iter()
        .any(|n| n.key == format!("group:copy_{serial}"))
    {
        serial += 1;
    }
    let id = tree
        .add_group(
            parent,
            format!("group:copy_{serial}"),
            format!("{} 副本", n.name),
        )
        .ok_or("Unknown parent")?;
    let copy = &mut tree.nodes[id];
    copy.kind = n.kind;
    copy.visible = n.visible;
    copy.opacity = n.opacity;
    copy.color = n.color;
    copy.flip_rules = n.flip_rules;
    copy.capabilities = n.capabilities;
    Ok(true)
}
