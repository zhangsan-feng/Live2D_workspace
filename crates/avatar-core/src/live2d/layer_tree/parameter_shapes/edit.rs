//! Atomic parameter catalog and keyform commands, shared by editor and external callers.
use super::*;
use crate::live2d::{
    layer_tree::{AnimationTarget, LayerTree2D, NodeId},
    params::param_def,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ParameterShapeEdit {
    UpsertParameter(ParameterSpec),
    CreateBoundParameter {
        node: NodeId,
        parameter: ParameterSpec,
        #[serde(default)]
        initial_targets: Vec<AnimationTarget>,
    },
    RemoveParameter(String),
    SetAxes {
        node: NodeId,
        axes: Vec<String>,
    },
    ClearBinding {
        node: NodeId,
    },
    SetValue {
        node: NodeId,
        location: Vec<f32>,
        target: AnimationTarget,
        value: f32,
    },
    SetForm {
        node: NodeId,
        form: ParameterForm,
    },
    RemoveForm {
        node: NodeId,
        location: Vec<f32>,
    },
    CaptureAnimation {
        node: NodeId,
        location: Vec<f32>,
        time: f32,
    },
}
pub fn edit(tree: &mut LayerTree2D, command: ParameterShapeEdit) -> Result<bool, String> {
    use ParameterShapeEdit::*;
    match command {
        CreateBoundParameter {
            node,
            parameter,
            initial_targets,
        } => {
            let n = tree.node(node).ok_or("Unknown layer node")?;
            let mut axes = n
                .capabilities
                .parameter_binding
                .as_ref()
                .map(|b| b.axes.clone())
                .unwrap_or_default();
            if axes.len() >= MAX_AXES {
                return Err("A node supports at most eight parameter axes".into());
            }
            if tree.parameters.iter().any(|p| p.id == parameter.id)
                || param_def(&parameter.id).is_some()
            {
                return Err("Parameter ID already exists".into());
            }
            axes.push(parameter.id.clone());
            let before = n.capabilities.parameter_binding.clone();
            let id = parameter.id.clone();
            let knots = [parameter.min, parameter.default, parameter.max];
            edit(tree, UpsertParameter(parameter))?;
            let result = (|| {
                edit(tree, SetAxes { node, axes })?;
                if initial_targets.is_empty() {
                    return Ok(());
                }
                let n = tree.node(node).ok_or("Unknown layer node")?;
                let mut binding = n.capabilities.parameter_binding.clone().unwrap_or_default();
                if binding
                    .forms
                    .iter()
                    .any(|f| f.values.iter().any(|v| initial_targets.contains(&v.target)))
                {
                    return Err("A selected template channel is already authored; create a custom parameter instead".to_owned());
                }
                let mut base = std::mem::take(&mut binding.forms);
                if base.is_empty() {
                    base.push(ParameterForm {
                        location: binding
                            .axes
                            .iter()
                            .map(|id| tree.parameter_spec(id).unwrap().default)
                            .collect(),
                        values: vec![],
                    });
                }
                for form in base {
                    for knot in knots {
                        let mut next = form.clone();
                        *next.location.last_mut().unwrap() = knot;
                        for target in &initial_targets {
                            next.values.push(ParameterValue {
                                target: target.clone(),
                                value: target.sanitize(knot),
                            });
                        }
                        put(&mut binding, next);
                    }
                }
                if !tree.valid_parameter_binding(n, &binding) {
                    return Err("Invalid template or too many keyforms".into());
                }
                tree.node_mut(node).unwrap().capabilities.parameter_binding = Some(binding);
                Ok(())
            })();
            if let Err(e) = result {
                tree.node_mut(node).unwrap().capabilities.parameter_binding = before;
                tree.parameters.retain(|p| p.id != id);
                return Err(e);
            }
            return Ok(true);
        }
        UpsertParameter(mut p) => {
            p.imported = false;
            if !p.valid() || param_def(&p.id).is_some() {
                return Err("Invalid or reserved parameter ID/range".into());
            }
            if let Some(i) = tree.parameters.iter().position(|v| v.id == p.id) {
                if tree.parameters[i].imported {
                    return Err("Imported parameter definition is read-only".into());
                }
                if tree.parameters[i] == p {
                    return Ok(false);
                }
                for n in &tree.nodes {
                    if n.capabilities.local_warps.keyforms().any(|k| {
                        k.axes.iter().any(|a| {
                            a.parameter == p.id
                                && a.knots.iter().any(|v| !(p.min..=p.max).contains(v))
                        })
                    }) {
                        return Err("Existing Warp keyforms are outside the new range".into());
                    }
                    if let Some(b) = &n.capabilities.parameter_binding {
                        if let Some(axis) = b.axes.iter().position(|id| *id == p.id) {
                            if b.forms
                                .iter()
                                .any(|f| !(p.min..=p.max).contains(&f.location[axis]))
                            {
                                return Err("Existing keyforms are outside the new range".into());
                            }
                        }
                    }
                }
                tree.parameters[i] = p;
            } else {
                if tree.parameters.len() >= 512 {
                    return Err("Parameter limit reached".into());
                }
                tree.parameters.push(p);
            }
            return Ok(true);
        }
        RemoveParameter(id) => {
            let Some(i) = tree.parameters.iter().position(|p| p.id == id) else {
                return Ok(false);
            };
            if tree.parameters[i].imported
                || tree.nodes.iter().any(|n| {
                    n.capabilities
                        .local_warps
                        .keyforms()
                        .any(|k| k.axes.iter().any(|a| a.parameter == id))
                        || n.capabilities
                            .parameter_binding
                            .as_ref()
                            .is_some_and(|b| b.axes.contains(&id))
                        || n.capabilities.animation.as_ref().is_some_and(|a| {
                            a.tracks
                                .iter()
                                .any(|t| t.target == AnimationTarget::Parameter(id.clone()))
                        })
                })
            {
                return Err("Parameter is imported or still bound to a node/animation".into());
            }
            tree.parameters.remove(i);
            return Ok(true);
        }
        _ => {}
    }
    let node = match &command {
        SetAxes { node, .. }
        | ClearBinding { node }
        | SetValue { node, .. }
        | SetForm { node, .. }
        | RemoveForm { node, .. }
        | CaptureAnimation { node, .. } => *node,
        _ => unreachable!(),
    };
    let n = tree.node(node).ok_or("Unknown layer node")?;
    let before = n.capabilities.parameter_binding.clone();
    let mut next = before.clone().unwrap_or_default();
    let default_location: Vec<_> = next
        .axes
        .iter()
        .filter_map(|id| tree.parameter_spec(id).map(|p| p.default))
        .collect();
    let replacement = match command {
        SetAxes { axes, .. } => {
            if axes.is_empty() || axes.len() > MAX_AXES {
                return Err("Bind one to eight parameter axes".into());
            }
            if next.axes != axes && !next.forms.is_empty() {
                if axes.starts_with(&next.axes) {
                    let defaults: Vec<_> = axes[next.axes.len()..]
                        .iter()
                        .map(|a| {
                            tree.parameter_spec(a)
                                .map(|p| p.default)
                                .ok_or("Unknown parameter")
                        })
                        .collect::<Result<_, _>>()?;
                    for f in &mut next.forms {
                        f.location.extend(defaults.iter().copied());
                    }
                } else {
                    return Err("Clear keyforms before removing or reordering authored axes".into());
                }
            }
            next.axes = axes;
            Some(next)
        }
        ClearBinding { .. } => None,
        SetValue {
            location,
            target,
            value,
            ..
        } => {
            if !value.is_finite() || !allows_target(n, &target) {
                return Err("Invalid keyform channel/value".into());
            }
            let mut values = next
                .forms
                .iter()
                .find(|f| same_location(&f.location, &location))
                .map(|f| f.values.clone())
                .unwrap_or_else(|| next.sample(&location));
            values.retain(|v| v.target != target);
            values.push(ParameterValue {
                value: target.sanitize(value),
                target,
            });
            put_anchor(&mut next, &default_location, &location);
            put(&mut next, ParameterForm { location, values });
            Some(next)
        }
        SetForm { form, .. } => {
            put_anchor(&mut next, &default_location, &form.location);
            put(&mut next, form);
            Some(next)
        }
        RemoveForm { location, .. } => {
            next.forms
                .retain(|f| !same_location(&f.location, &location));
            Some(next)
        }
        CaptureAnimation { location, time, .. } => {
            if !time.is_finite() {
                return Err("Invalid capture time".into());
            }
            let a = n
                .capabilities
                .animation
                .as_ref()
                .ok_or("No node animation to capture")?;
            let values = a
                .samples(time)
                .filter(|(t, _)| allows_target(n, t))
                .map(|(t, v)| ParameterValue {
                    target: t.clone(),
                    value: t.sanitize(t.neutral() + (v - t.neutral()) * a.weight),
                })
                .collect();
            put_anchor(&mut next, &default_location, &location);
            put(&mut next, ParameterForm { location, values });
            Some(next)
        }
        _ => unreachable!(),
    };
    if let Some(b) = &replacement {
        if !tree.valid_parameter_binding(n, b) {
            return Err("Invalid parameter axes, keyform coordinate or mesh vertex".into());
        }
    }
    if before == replacement {
        return Ok(false);
    }
    tree.node_mut(node).unwrap().capabilities.parameter_binding = replacement;
    Ok(true)
}
fn put(b: &mut ParameterBinding, form: ParameterForm) {
    if let Some(i) = b
        .forms
        .iter()
        .position(|f| same_location(&f.location, &form.location))
    {
        b.forms[i] = form;
    } else {
        b.forms.push(form);
    }
}

fn put_anchor(b: &mut ParameterBinding, defaults: &[f32], at: &[f32]) {
    if b.forms.is_empty() && defaults.len() == b.axes.len() && !same_location(defaults, at) {
        b.forms.push(ParameterForm {
            location: defaults.to_vec(),
            values: vec![],
        });
    }
}
