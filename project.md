# 项目工程目录索引（按会话实查持续更新）

> **引擎动作设计原则**：动作功能由引擎提供**通用、参数可调**的底层能力（骨骼驱动、变形器、物理回弹与统一参数通道），不在引擎内核中硬编码单角色特判；具体动作由参数曲线、外部输入或 UI 滑条/预设实时调节驱动。

## 根目录与文档
- `Cargo.toml`  Workspace 成员、共享依赖与 dev 热点包优化配置
- `README.md`  项目架构总览、工作区布局、模块职责与开发约束
- `AGENTS.md`  单文件 800 行硬上限、内核/外壳拆分规则与 `project.md` 维护约定
- `docs/`
  - `live2d-character-spec.md`  高精度 300+ 图层 Live2D 拆件规范、手部拆件与参数/追踪契约
  - `live2d-shared-skeleton.md`  2D 共享骨骼树说明与手部参考项目链接

## crates
- `avatar-core`
  - `src/live2d/`
    - `motion.rs`  关键帧动作播放器、贝塞尔缓动与手部替换图层分类（`classify_hand_part`，支持 `open/point/fist/peace/heart`）｜**职责：通用参数曲线播放引擎（按参数 ID 驱动任意可调参数，不写死特定角色动作）**
    - `motion/`
      - `head_expression.rs`  摇头/点头及 10 秒肖像动作曲线预设｜**职责：通用头眼联动参数曲线预设**
      - `studio.rs`  内置 Studio 动作目录（表情、双手比耶、小臂+手腕联动单手打招呼）｜**职责：基于通用参数组合的示例/内置参数曲线预设（仅驱动参数，不承载底层算法）**
    - `params/`
      - `registry.rs`  Live2D 规范参数注册表、范围与默认值查询｜**职责：统一声明引擎所有可调节动作参数的元数据与上下限**
      - `presets.rs`  内置面部表情、特效与元音参数预设表｜**职责：声明可调节表情/口型参数组合**
      - `hand.rs`  手部参数定义（5 指弯曲、张合、翻掌、小臂摆动、`ParamHand3DEnabled`）与 VTube Studio 参数映射（`map_vtube_hand`）｜**职责：暴露通用可调手部/小臂动作参数与外部标准映射接口**
    - `skeleton2d/`
      - `template.rs`  基于 `RigManifest` 锚点自动生成 2D 共享骨骼树与独立手臂骨架｜**职责：按通用语义锚点自动装配可被参数驱动的骨架**
      - `template_parts.rs`  手臂、垂饰、飘带等部件级骨架与肩肘腕枢轴构建器
      - `hand_fingers.rs`  分指命名解析、腕骨下多节手指子链、羽化同框切片保护、呼吸微动与张合驱动｜**职责：提供通用分指骨骼绑定与参数化屈指/张合驱动能力**
    - `deformer/`
      - `mod.rs`  Live2D 顶层 CPU 变形器运行时（`Live2DDeformState`）、帧输出与手势/换臂/眼泪/腮红调度｜**职责：将实时参数统一求值为通用 2D 网格变形结果**
      - `anchors.rs`  统一解剖锚点估算、专属腮红图层检测与基础网格构建｜**职责：从模型清单自动提取通用头部/眼口/躯干/腮红锚点**
      - `build.rs`  部件网格预处理（手部/单臂细分下限）与运行时图层构建
      - `arm_pose.rs`  多姿态手臂换层（`Down`/`Raised`/`Chest`）权重、开放手腕锚点与已绘制手部淡出｜**职责：通用参数驱动的多姿态换臂交叉淡出能力**
      - `part_deform.rs`  各语义角色单部件网格变形、混合形状与实时透明度计算｜**职责：通用参数化部件网格形变与透明度混合求值**
      - `part_deform_head.rs`  头部五官（眼、闭眼笑弧、眉、口、鼻）单部件网格变形｜**职责：通用参数化五官表情网格变形引擎**
      - `hand2d/`
        - `mod.rs`  纯 2D 手部状态机、~150ms 平滑手势交叉淡出（含 5 号比心槽位）、翻掌透明度与临界阻尼手指弹簧｜**职责：通用手势切换平滑过渡与参数化手指弹簧平滑**
        - `warp.rs`  2D 屈指伪 3D 缩短/张合、翻掌侧手压窄、成品手势原画保护、旋前翻转与换臂手腕衔接｜**职责：由参数驱动的通用 2D 手部网格局部变形引擎**
      - `shared_skin.rs`  2D 共享骨骼树蒙皮缓存、锚点帧同步与蒙皮应用
      - `shared_skin/`
        - `elbow_bend.rs`  三次弧平滑屈肘与保帽保袖口非均匀轴向缩短
        - `arm_shadow.rs`  前抬小臂投射到上臂的动态深度阴影
        - `hand3d_attach.rs`  程序化 3D 赛璐璐手挂载（默认关闭，经 `ParamHand3DEnabled` 显式启用）
    - `hand3d/`
      - `mod.rs`  程序化 16 骨 3D 赛璐璐手数据结构与肤色调色板定义
      - `mesh.rs`  16 骨（手掌 + 5 指 × 3 节）3D 动漫手网格生成器
- `avatar-asset`
  - `src/live2d/`
    - `parser.rs`  Schema 1/2 `rig.json` 解析、画布像素坐标换算与部件装配
    - `parse_physics_motions.rs`  物理链、动作、渲染配置与角色能力解析（含 `is_alt_hand_id` 替换手势识别）
- `avatar-animation`
  - `src/skeleton2d/`
    - `front_arm.rs`  2.5D 手臂前抬针孔透视投影、抬臂小臂绕肘左右摆动（`ParamForearmSwayL/R`）与极坐标圆弧插值｜**职责：通用参数化手臂抬起/屈肘/摆臂 2.5D 运动学引擎**
    - `spring_driver.rs`  骨骼参数驱动与二阶弹簧（含指节弹簧）求值｜**职责：通用参数到骨骼旋转/缩放的弹簧惯性驱动引擎**
- `avatar-tracking`
  - `src/`
    - `core.rs`  OpenPose BODY_25 与 Face70 关键点到 Live2D 参数的置信度门控映射
    - `core/`
      - `hand.rs`  OpenPose 双手 21 点关键点与肘/腕角度到 5 指弯曲、张合、肘腕参数的映射
- `avatar-pipeline`
  - `src/core/`
    - `bones2d.rs`  2D 骨骼加载与旧版骨架手指绑定补齐
    - `input.rs`  设备输入、追踪参数归一化与共享场景姿态写入
    - `live2d_controls.rs`  Live2D 表情、手势、参数读写与分组重置控制接口｜**职责：统一对外暴露动作与参数的通用调节命令入口**
    - `parameter_edits.rs`  参数拖动编辑校验、撤销记录与事件发布｜**职责：保证所有参数调节经由单一共享状态校验、可撤销并按主题通知**
    - `rig_assets.rs`  角色模型加载与无绑定标准模型的默认手臂骨架自动生成
  - `tests/`
    - `arm_return.rs`  `清宵` 手部动作回落帧间连续性测试
    - `hand2d.rs`  2D 手指链、翻掌淡出、手势平滑切换、人体工学挥手、5 号比心替换手势与 OpenPose 追踪集成测试
    - `portrait_motion.rs`  头像动作循环与 `清宵` 面部网格验证测试
    - `skeleton2d_hand_motion.rs`  `清宵` 2D 共享骨骼加载、羽化切片保护、小臂摆动与运动边界集成测试
    - `studio_actions.rs`  Studio 动作时钟、面部图层与手部动作回归测试
- `avatar-render-pipeline`
  - `src/`
    - `orchestrator.rs`  渲染帧调度与手部过渡期持续渲染唤醒
    - `pipeline_2d/live2d/`
      - `live2d.wgsl`  单 Pass Live2D 片元着色器（裁剪蒙版、发光、局部双颊腮红与背景网格）｜**职责：通用 2D 图层渲染与局部程序化腮红着色**
      - `planner.rs`  单 Pass 裁剪蒙版去重与主绘制序列规划（含手臂深度阴影与可选 3D 手插槽）
      - `hand3d_gpu.rs`  wgpu 双 Pass 赛璐璐 16 骨 3D 手 GPU 渲染器
      - `gpu_types.rs`  Live2D 绘制 Uniform 与无背面剔除渲染管线配置
- `avatar-desktop`
  - `src/main_window/live2d_sidebar/`
    - `expression.rs`  2D 右侧属性栏表情面板与左右手手势切换按钮 UI

## Live2D Milestone 1

- crates/avatar-core/src/live2d/
  - manifest.rs、manifest/eye_lids.rs 定义回弹预设、双眼曲线、切换窗口及参数校验。
  - motion.rs、motion/compiled.rs 查询左右眼轨道控制权，处理交叉淡入淡出和暂停采样。
  - deformer/
    - mod.rs、uild.rs 更新眼部惯性，细分睫毛网格并计算高光活动边界。
    - eye_lids.rs 计算共享闭合线、弧长映射、眼尾权重与睫毛切换。
    - eye_gaze.rs 计算虹膜压缩、回弹与三层高光的独立滞后。
    - part_deform.rs、part_deform_head.rs 接入眼睑、眼球和眉毛变形。
    - part_deform/opacity.rs 控制睫毛透明度与闭眼光学层覆盖。
- crates/avatar-asset/src/live2d/parser.rs 解析根节点及 render 中的可选配置。
- crates/avatar-physics/src/live2d/
  - mod.rs、engine.rs 接入按眼眨眼，动作循环时保留眨眼计时。
  - link.rs 实现确定性节律、双眨、左右延迟和转头反射。
  - 
ebound.rs 实现解析弹簧和姿态响应预设。
- crates/avatar-animation/src/
  - core.rs 处理动作仲裁、模型切换和时间跳转。
  - 
ebound.rs 混合头部、躯干与四肢回弹。
- crates/avatar-render-pipeline/src/
  - orchestrator.rs、orchestrator/live2d_slot.rs 传递运行时预设并持续刷新眼部惯性。
- crates/avatar-pipeline/
  - src/live2d_data.rs 提供运行时模型数据。
  - 	ests/portrait_motion.rs 验证头部动作与眼睑联动。
  - 	ests/blink_geometry.rs 验证旧顶点基线、动作仲裁、短循环、网格和睫毛覆盖率。
- models/Live2D/清宵/048bd674-8241-4799-afcd-976da9be8f84/工程/package/model/rig.json 保存双眼标定和 responsive 预设。

## Milestone 2 · 9 轴与发束

- crates/avatar-core/src/live2d/
  - head_turn/mod.rs 配置与组级覆盖，rotation.rs 颈部和头部旋转组合，surface.rs 弱透视、眼眶曲面和残差换基。
  - manifest.rs 模型配置，strand.rs 发束静止曲线与局部节段插值，params/core.rs 帧内节段数据与层序重置。
  - deformer/build.rs 继承组配置和绑定眼眶，kinematics.rs 统一头部与发根投影，layers.rs 实例级滞回排序。
  - deformer/mod.rs 组装绘制列表及遮罩源，part_deform.rs 按部件选择投影，part_deform_head.rs 发束和上翘发簇，attachments.rs 耳坠挂点。
  - deformer/kinematics_tests.rs 验证眼距与残差换基。arm_pose.rs、shared_skin/hand3d_attach.rs、skeleton2d/template.rs 补默认配置。
- crates/avatar-asset/src/live2d/
  - parser.rs、parse_deformers.rs、parse_physics_motions.rs 接入配置，head_turn.rs 解析投影和切层，strand.rs 解析节长、压缩和输出通道。
- crates/avatar-physics/src/live2d/
  - engine.rs 和 chains.rs 分派两种求解器，strand2d/solver.rs 以 120 Hz 插值、预测、约束与回算速度，runtime.rs 从可见姿态获取锚点，tests.rs 验证重放和重置。
- crates/avatar-animation/src/core.rs 在回弹后将 camera 头姿转换到 neck，切换动作和跳转时重置历史。
- crates/avatar-render-pipeline/src/orchestrator/live2d_slot.rs 传递头部配置和发束几何。pipeline_2d/live2d/planner.rs 按部件索引解析遮罩。
- crates/avatar-pipeline/
  - src/core/bones2d.rs 和 tests/portrait_motion.rs 补默认配置与运行时几何。tests/blink_geometry.rs 恢复旧版哈希夹具。tests/milestone2.rs 测量试点迁移、姿态、重放、层序、遮罩和挂点。

### 清宵 048bd674 试点

- 原有眼睑标定、残差关键形和 8 条 legacy1d 链保留。以正面脸框和眼距设置头部半径 115.5 × 159.5 px、眼眶半径 46 × 25 px，结合左右转头图设置弱透视 0.14。左右耳和耳坠共用各自侧的 ±17° 门槛、2° 滞回和 14 层偏移。
- hair_front、hair_side、hair_back、head_pendant 分别为 3、4、4、3 节。右耳坠关闭压缩。restCurve 使用画布像素绝对点，首点为 anchor。outputs.channel 支持 X1、X2、Y 和 compression，scale 可将像素映射到旧参数范围。
- 以各组首部件枢轴采样基础差，在原有关键轴上插值。25 个 XY 姿态中，pin_R、pin_L、horn_R、horn_L、qingxiao_ceremonial_jaw 的候选最大误差分别为 1.651、1.688、3.743、3.759、48.670 px。五组均超过 1 px，rig.json 显式设为 legacy，列入 M3 精修。旧组可见网格与旧基础的最大差为 0 px。
- 同一 0.2 秒转至 26° 的输入在 30、60、120 FPS 重放。以 120 FPS 为基准，四链局部梢端横向峰值最大差 0.5103%，峰值时间最大差 16.667 ms，耳坠最大节长误差 0.000096%。后发根部与四节横向峰值时刻为 0.200、0.683、0.900、1.108、1.317 秒。纯点头后发压缩范围为 −0.182% 至 +0.831%，耳坠压缩为 0。
- 固定绝对头姿时旋转误差 0.0000052°，仅改变镜头缩放时物理扰动为 0。240 次滞回采样无反复切层，20 次跳转排序全部一致。耳坠挂点误差 0 px，网格跨度最大误差 0.081 px。

### M2 文件行数

- `crates/avatar-core/src/live2d/` manifest.rs (513), mod.rs (37), strand.rs (58)
- `crates/avatar-core/src/live2d/params/` core.rs (157)
- `crates/avatar-core/src/live2d/head_turn/` mod.rs (64), rotation.rs (68), surface.rs (76)
- `crates/avatar-core/src/live2d/deformer/` mod.rs (544), build.rs (397), kinematics.rs (719), kinematics_tests.rs (270), layers.rs (85), part_deform.rs (644), part_deform_head.rs (522), attachments.rs (218), arm_pose.rs (631)
- `crates/avatar-core/src/live2d/deformer/shared_skin/` hand3d_attach.rs (432)
- `crates/avatar-core/src/live2d/skeleton2d/` template.rs (518)
- `crates/avatar-asset/src/live2d/` mod.rs (132), parser.rs (651), parse_deformers.rs (362), parse_physics_motions.rs (429), head_turn.rs (70), strand.rs (136)
- `crates/avatar-physics/src/live2d/` mod.rs (93), engine.rs (396), chains.rs (451)
- `crates/avatar-physics/src/live2d/strand2d/` mod.rs (6), solver.rs (205), runtime.rs (119), tests.rs (102)
- `crates/avatar-animation/src/` core.rs (530)
- `crates/avatar-render-pipeline/src/orchestrator/` live2d_slot.rs (56)
- `crates/avatar-render-pipeline/src/pipeline_2d/live2d/` planner.rs (447)
- `crates/avatar-pipeline/src/core/` bones2d.rs (379)
- `crates/avatar-pipeline/tests/` portrait_motion.rs (125), blink_geometry.rs (405), milestone2.rs (437)
- `models/Live2D/清宵/048bd674-8241-4799-afcd-976da9be8f84/工程/package/model/` rig.json (1)
- project.md (155)
