# 后续演进计划：高精度 Live2D 九轴脸部（对标业界主流精修工作流）

> 前置基础：方案 B（单正脸 `face_base` 逐行 2.5D 轮廓映射 + 可选九姿态局部 FFD 精修）解决常规 ±30° 通用转头与防“锥子脸”问题。本计划用于在此基础上，补齐与商业级 Live2D Cubism 精修模型一致的进阶能力。

## 1. 当前引擎已原生支持（直接复用，无需重造）

- **多轴关键形与嵌套变形器**：`crates/avatar-core/src/live2d/keyforms.rs` 已支持 XY 九宫格关键形、缺失四角自动合成、父子嵌套弯曲/旋转变形器及 BlendShape。
- **裁剪蒙版、反向遮罩与隐藏遮罩源**：
  - `crates/avatar-core/src/live2d/manifest.rs` 已支持 `clip_by`、`clip_invert`、`mask_only`；
  - `crates/avatar-render-pipeline/src/pipeline_2d/live2d/planner.rs` 与 `live2d.wgsl` 已支持单 Pass 蒙版阵列、反向裁剪（`1.0 - m`）与本体不绘制的专用遮罩源（`mask_sources`）。
- **视角显隐与动态切层**：已支持按转头角度控制透明度的 `angle_opacity`（`AngleFade`）、带滞回的动态层序切换（`layers.rs`）及逐部件深度配置（`PartTurn`）。

---

## 2. 后续实现项

### P1. 单部件多蒙版组合裁剪（Multi-Clip Mask）
- **背景**：业界精修常用“脸底肤色 + 独立轮廓线稿 + 多个不可见蒙版（`mask_only: true`）”对左右下颌/腮帮线稿做动态反向裁切。当前 `PartMeta.clip_by` 仅支持单个蒙版 ID（`Option<String>`），限制了单条完整线稿同时受左右多块遮罩裁剪。
- **实现要点**：
  1. 兼容旧版 `rig.json` 字符串格式，扩展支持数组形式（如 `clipBy: "id" | ["id1", "id2"]` 及对应裁剪模式）。
  2. 在 `planner.rs` 中将同一部件的多个遮罩源合并绘制到复用的蒙版层（或支持多蒙版采样），保持主渲染单 Pass 不增加 Pass 切换开销。
  3. 同步覆盖解析、核心数据结构、渲染规划与着色器测试。
- **涉及模块**：
  - `crates/avatar-asset/src/live2d/parser.rs`
  - `crates/avatar-core/src/live2d/manifest.rs`
  - `crates/avatar-core/src/live2d/deformer/{build.rs, mod.rs, part_deform.rs}`
  - `crates/avatar-render-pipeline/src/pipeline_2d/live2d/{planner.rs, live2d.wgsl}`

### P2. 脸底肤色与轮廓线分离 + 视角局部补件管线
- **背景**：单张合并的 `face_base` 在大角度转头时线稿易受拉伸或难以精准隐去穿帮段；将肤色与线稿分离并配合反向遮罩/局部补件，是商业 Live2D 实现无重影立体侧脸的主流高性价比路线。
- **实现要点**：
  1. 补充角色拆件规范（更新 `docs/live2d-character-spec.md`）：支持可选的 `face_skin`（纯肤色）、`face_outline`（独立轮廓线）、`face_mask_*`（不可见切割蒙版）以及视角局部补件（侧鼻梁/鼻影、远侧颧骨描边、下巴底面阴影）。
  2. 引擎侧让 `face_skin`、`face_outline` 及关联的脸部遮罩切割器共享同一套 2.5D 逐行轮廓变形与头颈锚定，保证线稿与肤色在任意 9 轴姿态下零脱层。
  3. 保持对现有单张 `face_base` 旧模型的 100% 向后兼容。

### P3. 超大角度（60°~90° 真侧脸）多视角部件衔接（按需）
- **背景**：仅在需要 60°~90° 大角度真侧脸特写且角色具备多角度原画拆件时启用。
- **实现要点**：
  1. 支持按 `ParamAngleX` 角度区间声明多视角替换/叠加部件组（如侧视眼、立体侧鼻、耳后侧脸补片），结合 `mask_only` 遮罩裁切、动态切层与 `angle_opacity` 实现临界角平滑过渡。
  2. 配套自动化回归测试，校验临界角处的轮廓连续性、无明显重影与零三角形翻折。

---

## 3. 通用工程约束
- 遵循 `AGENTS.md`：单文件严格不超过 800 行，按内核 + 外壳分层拆分；变更后同步更新 `project.md` 并执行 `cargo build` 与自动化回归测试。
- 坚持通用、参数可调的引擎设计原则，不在内核中硬编码单角色特判。
