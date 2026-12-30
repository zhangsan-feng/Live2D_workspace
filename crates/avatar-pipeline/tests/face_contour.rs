use avatar_core::live2d::{
    Live2DDeformState, Live2DFrameOutput, Live2DParams, RigManifest,
    deformer::{
        anchors::{BustMode, build_part_mesh, compute_unified_anchors},
        kinematics::FrameKinematics,
    },
    grip_glue::sample_grid,
    roles::PartRole,
};

#[test]
fn portrait_contours() {
    for id in [
        "048bd674-8241-4799-afcd-976da9be8f84",
        "067540fa-7c09-469c-add6-76036df8e7f6",
    ] {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../../models/Live2D/\u{6e05}\u{5bb5}/{id}/\u{5de5}\u{7a0b}/package/model/rig.json"
        ));
        let source = std::fs::read_to_string(&path).unwrap();
        let old = avatar_asset::live2d::parse_rig_manifest_str(&source, id).unwrap();
        let loaded = avatar_asset::live2d::load_live2d_rig_from_path(path).unwrap();
        let rig = loaded.manifest;
        assert_eq!(rig.face_turn.version, 2);
        assert!(rig.capabilities.head9axis && rig.face_turn.contour.enabled);
        assert_eq!(
            old.face_turn.version,
            if id.starts_with("048") { 2 } else { 1 }
        );
        check(&rig, old, &loaded.textures);
    }
}

#[test]
fn synthetic_face() {
    let mut rig=avatar_asset::live2d::parse_rig_manifest_str(r#"{
        "schema":2,"canvasWidth":400,"canvasHeight":600,"headPivot":[200,300],"neckPivot":[200,350],
        "eyeLCenter":[240,180],"eyeRCenter":[160,180],"mouthCenter":[200,250],
        "faceTurn":{"version":2,"head":{"center":[200,190],"radius":[100,110]}},
        "jawMesh":{"width":150,"pivotY":240,"bottomY":300,"dropPx":15},
        "parts":[{"id":"face_base","group":"head","bounds":{"x":100,"y":80,"w":200,"h":230},"meshCols":20,"meshRows":24}]
    }"#,"synthetic").unwrap();
    let rows = (0..=220)
        .map(|i| {
            let w = 95. * (1. - ((i as f32 - 100.) / 120.).powi(2)).max(0.).sqrt();
            [200. - w, 200. + w]
        })
        .collect();
    rig.face_turn.profile = Some(std::sync::Arc::new(
        avatar_core::live2d::head_turn::contour::Profile {
            rows,
            top: 80.,
            step: 1.,
            eye: 180.,
            jaw: 245.,
            chin: 300.,
            width: 190.,
        },
    ));
    check(&rig, rig.clone(), &[]);
    check_local_ffd(&rig);
}

fn check(
    rig: &RigManifest,
    mut old: RigManifest,
    textures: &[avatar_asset::live2d::LoadedPartTexture],
) {
    let profile = rig.face_turn.profile.as_ref().unwrap();
    let face = rig.parts.iter().position(|p| p.id == "face_base").unwrap();
    let mesh = build_part_mesh(
        &rig.parts[face],
        PartRole::FaceBase,
        BustMode::None,
        None,
        false,
    );
    let anchors = compute_unified_anchors(rig);
    let mut state = Live2DDeformState::new(rig.clone());
    // Compare the same topology even when the loader refined the jaw.
    old.parts[face].mesh_cols = rig.parts[face].mesh_cols;
    old.parts[face].mesh_rows = rig.parts[face].mesh_rows;
    old.face_turn.contour.enabled = false;
    let mut baseline = Live2DDeformState::new(old);
    let mut before = Live2DFrameOutput::default();
    let mut out = Live2DFrameOutput::default();
    let mut params = Live2DParams::default();
    params.set("ParamBreath", 0.);
    let mut min_area = f32::MAX;
    let mut max_gap = 0_f32;
    let mut root_error = 0_f32;
    let mut root_count = 0;
    let fringe: Vec<_> = rig
        .parts
        .iter()
        .enumerate()
        .filter(|(_, part)| part.id.starts_with("hair_bangs") && !part.turn.legacy)
        .map(|(i, part)| {
            (
                i,
                avatar_core::live2d::deformer::anchors::build_fringe_mesh(part),
            )
        })
        .collect();

    for open in [0., 1.] {
        for yaw in [-30., 0., 30.] {
            for pitch in [-30., 0., 30.] {
                params.apply_patch(&[
                    ("ParamAngleX", yaw),
                    ("ParamAngleY", pitch),
                    ("ParamMouthOpenY", open),
                    ("ParamAngleZ", 0.),
                ]);
                state.evaluate(&params, 0., true, &[], &mut out);
                let draw = out
                    .draw_items
                    .iter()
                    .find(|d| d.part_index == face)
                    .unwrap();
                let start = draw.index_start as usize;
                let indices = &state.static_indices()[start..start + draw.index_count as usize];
                for tri in indices.chunks_exact(3) {
                    let [a, b, c] = [0, 1, 2].map(|i| out.vertices[tri[i] as usize].position);
                    let area = -(b[0] - a[0]) * (c[1] - a[1]) + (b[1] - a[1]) * (c[0] - a[0]);
                    assert!(area > 0., "{} {yaw}/{pitch}/{open}: {area}", rig.model_name);
                    min_area = min_area.min(area);
                }
                let base = *indices.iter().min().unwrap() as usize;
                let points: Vec<_> = out.vertices[base..base + mesh.base_positions.len() / 2]
                    .iter()
                    .flat_map(|v| v.position)
                    .collect();
                let sample = |x, y| sample_grid(&mesh.grid, &points, x, y);
                for (id, root) in &fringe {
                    let Some(draw) = out.draw_items.iter().find(|draw| draw.part_index == *id)
                    else {
                        continue;
                    };
                    let start = draw.index_start as usize;
                    let offset = *state.static_indices()[start..start + draw.index_count as usize]
                        .iter()
                        .min()
                        .unwrap() as usize;
                    for (i, rest) in root.base_positions.chunks_exact(2).enumerate() {
                        let (x, y) = (rest[0], rest[1]);
                        if x < mesh.grid.x
                            || x > mesh.grid.x + mesh.grid.w
                            || y < mesh.grid.y
                            || y > rig.parts[*id].pivot[1]
                        {
                            continue;
                        }
                        let target = sample(x, y);
                        let pos = out.vertices[offset + i].position;
                        root_error = root_error.max((pos[0] - target[0]).hypot(pos[1] - target[1]));
                        root_count += 1;
                    }
                }
                let row = |fraction: f32| {
                    let i = ((profile.eye + (profile.chin - profile.eye) * fraction - profile.top)
                        / profile.step)
                        .round() as usize;
                    let [l, r] = profile.rows[i];
                    let y = profile.top + i as f32 * profile.step;
                    let a = sample(l, y);
                    let b = sample(r, y);
                    let width = b[0] - a[0];
                    assert!(
                        width > (r - l) * 0.75 && width < (r - l) * 1.65,
                        "width {width} / {}",
                        r - l
                    );
                    width
                };
                let widths = [row(0.55), row(0.78), row(0.9)];
                if yaw == 30. && pitch == -30. && open == 0. {
                    baseline.evaluate(&params, 0., true, &[], &mut before);
                    let rest: Vec<_> = before.vertices[base..base + mesh.base_positions.len() / 2]
                        .iter()
                        .flat_map(|v| v.position)
                        .collect();
                    let old_widths = [0.55, 0.78, 0.9].map(|fraction| {
                        let i = ((profile.eye + (profile.chin - profile.eye) * fraction
                            - profile.top)
                            / profile.step)
                            .round() as usize;
                        let [l, r] = profile.rows[i];
                        let y = profile.top + i as f32 * profile.step;
                        sample_grid(&mesh.grid, &rest, r, y)[0]
                            - sample_grid(&mesh.grid, &rest, l, y)[0]
                    });
                    println!("baseline {old_widths:?}");
                    assert!(widths[2] / widths[1] >= old_widths[2] / old_widths[1]);
                }
                let kin = FrameKinematics::prepare(&params, rig, &anchors, 0., true, false, false);
                for (point, role) in [
                    (rig.eye_l_center, PartRole::EyeSclera),
                    (rig.eye_r_center, PartRole::EyeSclera),
                    (rig.mouth_center, PartRole::MouthClosed),
                ] {
                    let [x, y] = kin.apply_head_transform(point[0], point[1], role);
                    let mut previous = None;
                    let inside = profile.rows.iter().enumerate().any(|(i, &[l, r])| {
                        let v = profile.top + profile.step * i as f32;
                        let edges = [sample(l, v), sample(r, v)];
                        let old = previous.replace(edges);
                        let Some([a, b]) = old else { return false };
                        let [c, d] = edges;
                        let quad = [a, b, d, c];
                        (0..4).all(|j| {
                            let [ax, ay] = quad[j];
                            let [bx, by] = quad[(j + 1) % 4];
                            (bx - ax) * (y - ay) - (by - ay) * (x - ax) >= -0.001
                        })
                    });
                    assert!(inside, "{role:?} {yaw}/{pitch}/{open}");
                }
                let [x, y] = rig.head_pivot;
                // A fixed skin vertex at the joint would cancel chin travel.
                // Check the actual overlap above the joint and the neck length.
                let overlap = y - kin.neck_span;
                let neck = kin.apply_neck_deform(x, overlap);
                let joint = sample(x, overlap);
                let top = kin.apply_neck_deform(x, y);
                let collar = kin.apply_neck_deform(kin.neck_base_x, kin.neck_collar_y);
                let length = (top[0] - collar[0]).hypot(top[1] - collar[1]);
                assert!((length - kin.neck_span.hypot(x - kin.neck_base_x)).abs() < 0.002);
                max_gap = max_gap.max((neck[0] - joint[0]).hypot(neck[1] - joint[1]));
                let [l, r] = profile.rows.last().unwrap();
                let chin = sample((l + r) * 0.5, profile.chin);
                let mouth = kin.apply_head_transform(
                    rig.mouth_center[0],
                    rig.mouth_center[1],
                    PartRole::MouthClosed,
                );
                assert!(
                    chin[1] > mouth[1] && (chin[0] - mouth[0]).abs() < profile.width * 0.25,
                    "{yaw}/{pitch} {chin:?} {mouth:?} {:?}",
                    rig.mouth_center
                );
                if open == 0. {
                    check_eye_edges(rig, textures, &state, &out, sample, [yaw, pitch]);
                    let h = profile.chin - profile.eye;
                    let at_height = |above: f32| {
                        let mut last = None;
                        let screen_y = chin[1] - above * h;
                        for (i, &[l, r]) in profile.rows.iter().enumerate().rev() {
                            let v = profile.top + profile.step * i as f32;
                            let (a, b) = (sample(l, v), sample(r, v));
                            let width = b[0] - a[0];
                            let y = (a[1] + b[1]) * 0.5;
                            if let Some((prev_y, prev_width)) = last
                                && y <= screen_y
                            {
                                let t = (screen_y - y) / (prev_y - y);
                                return width + (prev_width - width) * t;
                            }
                            last = Some((y, width));
                        }
                        panic!("missing chin section")
                    };
                    assert!(chin[1] - mouth[1] > h * 0.18);
                    if yaw != 0. {
                        let direction = yaw.signum();
                        assert!((chin[0] - x) * direction > profile.width * 0.09);
                        assert!((mouth[0] - x) * direction > profile.width * 0.1);
                        assert!((chin[0] - mouth[0]).abs() < profile.width * 0.10);
                        let [tip, lower, upper] = [0.09, 0.18, 0.36].map(at_height);
                        assert!(tip > 0.20 * profile.width && tip > 0.55 * lower);
                        assert!(tip < lower && lower < upper);
                    } else if pitch == 0. {
                        for (rest, live) in mesh.base_positions.iter().zip(&points) {
                            assert!((rest - live).abs() < 0.001);
                        }
                    }
                }
                if yaw == 30. && pitch == -30. {
                    println!(
                        "{} open {open} widths {widths:?} chin-mouth {:?}",
                        rig.model_name,
                        [chin[0] - mouth[0], chin[1] - mouth[1]]
                    );
                }
                if yaw == 0. && pitch == 0. {
                    let neutral = points;
                    params.set("ParamAngleZ", 30.);
                    state.evaluate(&params, 0., true, &[], &mut out);
                    let origin = out.vertices[base].position;
                    for (i, p) in neutral.chunks_exact(2).enumerate() {
                        let q = out.vertices[base + i].position;
                        assert!(
                            ((p[0] - neutral[0]).hypot(p[1] - neutral[1])
                                - (q[0] - origin[0]).hypot(q[1] - origin[1]))
                            .abs()
                                < 0.002
                        );
                    }
                }
            }
        }
    }
    println!(
        "{} min area {min_area}, max joint gap {max_gap}",
        rig.model_name
    );
    assert!(max_gap < 2.);
    if !fringe.is_empty() {
        println!("roots {root_count} max gap {root_error}");
        assert!(root_count > 0 && root_error < 0.001);
    }
}

fn check_eye_edges(
    rig: &RigManifest,
    textures: &[avatar_asset::live2d::LoadedPartTexture],
    state: &Live2DDeformState,
    out: &Live2DFrameOutput,
    sample: impl Fn(f32, f32) -> [f32; 2],
    [yaw, pitch]: [f32; 2],
) {
    let profile = rig.face_turn.profile.as_ref().unwrap();
    // Check the painted edges of both eye whites on the final
    // triangles. Their centers can be inside while corners leak.
    for draw in &out.draw_items {
        let part = &rig.parts[draw.part_index];
        if !part.id.ends_with("_sclera") {
            continue;
        }
        let tex = &textures[draw.part_index];
        let eye = build_part_mesh(part, PartRole::EyeSclera, BustMode::None, None, false);
        let start = draw.index_start as usize;
        let offset = *state.static_indices()[start..start + draw.index_count as usize]
            .iter()
            .min()
            .unwrap() as usize;
        let vertices: Vec<_> = out.vertices[offset..offset + eye.base_positions.len() / 2]
            .iter()
            .flat_map(|v| v.position)
            .collect();
        let b = part.bounds;
        for (j, line) in tex
            .rgba8_premul
            .chunks_exact(4 * tex.width as usize)
            .enumerate()
        {
            let opaque = |p: &[u8]| p[3] >= 128;
            let Some(l) = line.chunks_exact(4).position(opaque) else {
                continue;
            };
            let r = line.chunks_exact(4).rposition(opaque).unwrap();
            for col in [l, r] {
                let x = b.x + (col as f32 + 0.5) * b.w / tex.width as f32;
                let y = b.y + (j as f32 + 0.5) * b.h / tex.height as f32;
                let [x, y] = sample_grid(&eye.grid, &vertices, x, y);
                let edges = [0, 1].map(|side| {
                    let mut last: Option<[f32; 2]> = None;
                    for (k, row) in profile.rows.iter().enumerate() {
                        let [u, v] = sample(row[side], profile.top + k as f32 * profile.step);
                        if let Some([a, b]) = last
                            && b < y
                            && y <= v
                        {
                            return a + (u - a) * (y - b) / (v - b);
                        }
                        last = Some([u, v]);
                    }
                    panic!("eye outside vertical range")
                });
                assert!(
                    edges[0] + 1. < x && x < edges[1] - 1.,
                    "{} at {yaw}/{pitch} x={x} bounds={edges:?}",
                    part.id
                );
            }
        }
    }
}

fn check_local_ffd(rig: &RigManifest) {
    use avatar_core::live2d::manifest::{
        Head9AxisConfig, Head9AxisDeformer, KeyformPose, RigKeyforms,
    };
    let mut rig = rig.clone();
    let mut local = Head9AxisDeformer {
        id: "jaw".into(),
        parent: None,
        parts: vec!["face_base".into()],
        bounds: rig.parts[0].bounds,
        lattice: Some([3, 3]),
        is_rotation: false,
        origin: None,
        turn: Default::default(),
        keyforms: RigKeyforms {
            axes: vec!["ParamAngleX".into(), "ParamAngleY".into()],
            keys: vec![vec![-30., 0., 30.]; 2],
            defaults: vec![0.; 2],
            interpolation: Default::default(),
            forms: (0..9)
                .map(|i| {
                    Some(KeyformPose {
                        dx: vec![0.; 16],
                        dy: vec![if i == 4 { 0. } else { 1. }; 16],
                        angle: None,
                        scale: None,
                    })
                })
                .collect(),
        },
    };
    let mut parent = local.clone();
    parent.id = "legacy".into();
    parent.parts.clear();
    for form in parent.keyforms.forms.iter_mut().flatten() {
        form.dy.fill(10.);
    }
    local.parent = Some(parent.id.clone());
    rig.head9axis = Some(Head9AxisConfig {
        parallax_scale: 1.,
        deformers: vec![parent, local],
    });
    let evaluate = |weight| {
        let mut candidate = rig.clone();
        candidate.head9axis.as_mut().unwrap().deformers[1]
            .turn
            .local_shape = weight;
        let mut state = Live2DDeformState::new(candidate);
        let mut frame = Live2DFrameOutput::default();
        let mut p = Live2DParams::default();
        p.apply_patch(&[("ParamAngleX", 30.), ("ParamAngleY", -30.)]);
        state.evaluate(&p, 0., true, &[], &mut frame);
        frame.vertices[0].position
    };
    let base = evaluate(None);
    let edited = evaluate(Some(0.5));
    assert!((edited[1] - base[1] - 0.5).abs() < 0.001);
}
