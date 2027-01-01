---
maintenance: normative
---

# Canvas Interaction Contract

更新时间：2027-01-01

## 文档目的

本文档用于冻结 `RadishFlow Studio` 画布交互层的长期契约，重点覆盖以下三类能力：

- 画布平面视图与立体投影视图的关系
- 物流线、能量流线、信号流线的视觉表达模型
- 基于本地规则与 `RadishMind` 的 ghost suggestion 交互边界

本文档的目标不是立即推动复杂 GUI 实现，而是先把 `rf-ui`、`rf-canvas`、`apps/radishflow-studio` 与未来 `RadishMind` 对接的正式边界冻结下来，避免后续各层各自发明一套交互语义。

## 当前定位

当前阶段，这份文档冻结交互契约，并记录 Studio 已经落地的 MVP α 画布边界。它不承诺以下内容立即进入实现主线：

- 真正的 3D 渲染器
- 高保真动画系统
- 完整能量流 / 信号流核心语义
- 通用 AI 自动建模

当前阶段仍应坚持：

- `M2/M3` 以内核闭环和求解基线为先
- 画布创新不反向侵入 `rf-model` / `rf-flowsheet` 核心语义
- 模型建议不绕过本地连接校验、命令系统与求解诊断
- 已落地的 placement palette、local suggestions、对象选择、layout sidecar 和 viewport 呈现优化都仍属于 UI / shell 边界，不改变 `FlowsheetDocument` 的求解语义

截至 2026-05-27，首版 demo 后的受控画布能力已经进入 MVP β 使用路径：selected stream 断开 / 删除 / 单端重连、单元直接拖动但只写 layout sidecar、sidecar 级 viewport 记忆，以及 suggestion / 诊断可见性都应按本文的正式 command、validation、presentation 或 shell-local sidecar 边界维护。它们仍不得进入自由连线编辑器、自动布线系统、完整拖拽布局编辑器或复杂视图持久化。

## 核心原则

### 单一真相源

- `FlowsheetDocument` 继续是流程图语义和端口连接的唯一真相源
- egui 的 layout sidecar 只保存单元坐标和 viewport offset，不参与求解输入、不进入文档历史
- 平面视图与立体投影视图只是同一份文档语义的不同渲染投影，不引入第二套 flowsheet 模型
- ghost suggestion 在被接受前不是正式文档内容

### 语义与表现分层

- `rf-model` / `rf-flowsheet` 只承载正式流程语义
- `rf-ui` 承载建议状态、选中状态、聚焦状态与派生视觉状态
- `rf-canvas` 承载投影、绘制、命中测试和交互反馈
- `apps/radishflow-studio` 负责把 UI 命令、求解结果、授权状态和建议来源编排起来

### 本地规则优先

- canonical ports、连接合法性和文档命令边界由本地规则定义
- `RadishMind` 只提供候选建议与排序，不直接修改文档
- 即使是高置信建议，接受前后都必须遵守本地校验

### 少而稳的前置接口

- 当前先冻结少量稳定 DTO / state 边界
- 不为了未来的 3D、动画或 AI 能力，提前把底层对象模型做成抽象大泥球

## 分层职责

### `rf-model` / `rf-flowsheet`

职责：

- 保存正式单元、端口、连接和几何信息
- 维护 canonical material ports 与正式连接关系
- 承担正式文档命令写回后的校验

当前补充约束：

- 现阶段材料流仍是核心真相源
- 能量流 / 信号流暂只在交互契约中预留，不要求立刻进入核心求解语义

### `rf-ui`

职责：

- 保存 `CanvasViewMode`
- 保存 stream 的派生视觉状态与 suggestion state
- 保存 ghost element 列表、聚焦 suggestion、接受/拒绝结果
- 生成供 `rf-canvas` 消费的稳定画布 DTO

### `rf-canvas`

职责：

- 根据 `rf-ui` 提供的 DTO 执行平面或立体投影渲染
- 渲染节点、端口、正式流线与 ghost element
- 提供命中测试、拖拽反馈、hover 高亮与 suggestion focus 高亮

不承担：

- 猜测流程语义
- 直接决定 suggestion 是否落盘
- 直接调用 `RadishMind`

### `apps/radishflow-studio`

职责：

- 在“用户动作 -> UI suggestion 请求 -> 本地规则 / `RadishMind` 返回候选 -> 用户接受 -> 本地命令写回”之间做编排
- 在接受 suggestion 后触发本地命令和连接校验
- 在建议失效、文档变化或求解状态变化时使 suggestion 失效
- 将 placement palette、suggestion 命令、对象选择、右侧检查器切换和底部消息摘要组织成可复现的 Studio 工作台流程
- 维护 Canvas layout sidecar 的读写与 fallback pinning，但不得把 shell 私有布局状态混入流程语义或求解输入

### 当前 MVP α 已落地边界

截至 2026-06-09，Studio 画布已经具备以下受控画布能力：

- 左侧 `模块` 入口可创建 `进料 / 混合器 / 加热器 / 冷却器 / 阀门 / 闪蒸罐` MVP 单元；项目对象名和示例文件仍可保留 `Feed / Mixer / Heater / Cooler / Valve / Flash Drum` 等领域英文名。
- Home 小案例作者入口可创建空白项目并切到左侧 `模块` 面板；当前支持 `Feed + Feed -> Mixer -> Flash Drum` 与 `Feed -> Heater -> Flash Drum` 两条任务清单。作者入口只影响 shell-local 当前清单选择，不创建单元、不连接流股、不写 `FlowsheetDocument`、不进入 `CommandHistory`。
- 普通 `新建项目` 不直接进入 Canvas 建模，而是先进入独立 `物性` 页；package 和项目组分选齐后，`StudioGuiWindowPropertyPageModel` 的 `flowsheet_modeling_enabled` 允许顶部 `流程图` 导航或 `物性` 上下文工具栏进入建模。Canvas 不复制这层 readiness，也不承担项目级物性状态编辑。
- 当前最短可求解路径覆盖 `Feed -> Flash Drum`、`Feed -> Heater/Cooler/Valve -> Flash Drum`、`Feed + Feed -> Mixer -> Flash Drum`。[闪蒸后混合](../topics/unitops/mixer.md#闪蒸后混合)可把同一 Flash 的液、汽出口接到同一 Mixer 的不同入口。两条连接各自保留流股和端口身份。
- 建模任务清单从画布呈现、项目输入和[当前快照](../reference/solve-snapshot-results.md#无界面资格判定)推导。核对单元类型、物流端点、物性包、组分、进料组成及必要参数。仅 `Current` 可标记已有运行结果。清单不回写文档、不替代建议确认，也不决定能否手动运行。
- 进入 Canvas 后的运行前建模输入 gate 属于 App 层通用 `Flowsheet` readiness：它只按项目组分、Feed 显式覆盖后的有效 T/P/F、流股组成、composition 引用 / 归一和必要单元参数判断，并聚焦到 stream / unit。缺 property package、缓存缺失或多包歧义继续进入正式 run package resolution；缺 material port 绑定、坏 stream reference、重复 source / sink、orphan stream、cycle 等结构性连接 / 拓扑问题继续进入正式 Run Panel 诊断 / recovery。画布 suggestion 只帮助创建拓扑和 outlet stream，不代表输入已经完整。
- 本地 suggestion 可补齐标准材料端口连接和必要 outlet stream；显示动词按接受载荷区分为 `连接流股` / `Connect stream` 与 `创建流股` / `Create stream`，不再使用泛化 `Apply` 或单一 `连接`。
- suggestion 接受仍转换为正式 `DocumentCommand::ConnectPorts` 或等价文档命令后写回；接受 / 拒绝本身不进入 `CommandHistory`。
- Canvas 对象选择会驱动右侧 `检查器` / 结果定位，但不缓存第二份求解结果。
- Studio shell 中央 Canvas 只承担建模主舞台职责，显示 `画布状态` 概览、工具条、选择、视口、图例、画布实体和受控建议；项目对象树和对象过滤导航由左侧 `项目` 面板承担，中央 Canvas 不渲染第二份对象树。
- Canvas placement sidecar 使用 `<project>.rfstudio-layout.json` 保存 shell / layout 状态；项目文件 `*.rfproj.json` 仍是流程语义真相源。
- 打开示例或项目后，若 sidecar 尚未保存 viewport offset，Canvas viewport 会按当前单元 / 流股 bounds 做 shell-local 初始 fit-to-content / center；该行为不写项目、不进历史、不代表自动布线。
- 若缺少 sidecar placement，presentation 可按物料流依赖顺序给未定位单元生成可解释的 transient grid slot；加载 sidecar 时应过滤当前项目已不存在的 unit id。
- 选中单元后，Canvas 可允许在空白处点击，把该单元定位到点击对应的 world 坐标；也可直接拖动单元块，释放后把最终 world 坐标写入 layout sidecar。该行为只更新 layout sidecar，不写 `FlowsheetDocument`，不进入 `CommandHistory`，也不代表完整拖拽布局编辑器。
- Canvas 空白区域可允许拖拽平移 viewport，并把 offset 保存到同一个 `<project>.rfstudio-layout.json` sidecar；Canvas 也可提供 `Fit to content` 把当前内容重新居中并覆盖该 offset。该状态只影响 shell 初始呈现，不写 `FlowsheetDocument`，不进入 `CommandHistory`，也不代表完整视图持久化系统。
- 点击已绑定端口或选择对象可聚焦对应流股或单元的检查器。运行后的审阅入口由 Shell 根据提交回执决定。恢复定位读取实际应用目标，修复动作删除目标时清理旧导航反馈。[Studio Shell 的运行与结果入口](app-architecture.md#studio-shell-ui-规范化边界)
- 从工作台运行诊断、「计算过程」或独立物料失败定位到确切端口时，画布在该端口加圆环，并在设备标注中显示端口名，与端口表的箭头对应。标记随原诊断资格核对。返回原诊断、目标移除或来源资格失效时撤下旧标记。重连预览优先显示其候选端口。 [运行失败诊断与恢复](../topics/results-review-diagnostics.md#b2-2运行失败诊断与恢复)
- 选中物料流股后，Canvas / Inspector 可暴露受控恢复动作：`Disconnect stream` 仅在流股仍有材料端口绑定时解除全部绑定并保留流股规格，`Disconnect source` / `Disconnect sink` 仅解除唯一 source 或 sink 端点绑定，`Delete stream` 先解除材料端口绑定再删除该流股；这些动作都通过正式 `DocumentCommand` 写回并进入 undo history。
- 物料流股恰有一个绑定端时，画布与检查器共用工程拓扑筛选空闲、方向匹配的端口，排除同一设备与会形成依赖回路的连接。零候选可悬停查看原因。唯一候选点击「重连流股」即提交。多个候选从「选择源端口…」或「选择目标端口…」进入该流股的检查器，按单元 ID、端口名排序，初始无选中项。用户核对源端到目标端的预览后确认。命令面板的一键动作仅在候选唯一时可执行。[建模专题](../topics/flowsheet-modeling-and-solve.md#缺一端的流股选择重连端口2026-11-24)
- 「流程运行」中的[显式连接](../topics/modeling/recycle-project-and-consumers.md#qs1-c04splitter-编辑显式连接与计划就绪性)可按源、汇端口与流股 ID 建立回路。端口已占用时拒绝替换。普通重连和显式连接收到使结果失效的 `Connected` 回执后，Studio 都会刷新本地画布建议。此时可在首次运行前预览并创建末端 Heater 的产品流股。只有普通重连沿用原有的自动运行条件，显式连接后须手动运行。
- 画布用菱形标出固定端，用空心圆标出候选。悬停或键盘聚焦检查器候选行只高亮对应端口。选中后显示从源端到目标端的虚线，切换候选即更新预览。[重连候选与画布端口联动](../topics/flowsheet-modeling-and-solve.md#重连候选与画布端口联动)
- 确认时复核工程会话、输入修订、编辑权限、待处理编辑及两端绑定。成功后以一次 `DocumentCommand::ConnectPorts` 写入。取消回到原入口，切换流股或工程会清除选择。若所选端口已被占用，显示占用流股，用户刷新并重新选择。
- 非空画布不应常驻空状态提示、开发态计数摘要或对象树副本；画布 header 只保留用户理解当前状态所需的短标签、legend 和可行动工具。

## 视图模式契约

### 目标

后续允许画布在平面视图与立体投影视图之间切换，但不得分裂文档语义。

### 建议模型

```rust
pub enum CanvasViewMode {
    Planar,
    Perspective,
}
```

冻结约束：

- `Planar` 是默认编辑视图
- `Perspective` 是增强展示视图，优先承担空间层次感与状态可读性增强
- 视图模式切换不应改变端口连接、文档命令、求解输入或持久化结果
- 视图模式切换默认不进入 `CommandHistory`

### 几何口径

- 文档层继续保存稳定的 2D 几何真相源
- 立体模式所需的深度、抬升、层级偏移和视觉装饰优先由 UI / Canvas 派生
- 如后续确实需要少量 3D 呈现参数，也应先作为视图偏好或样式参数存在，不直接污染流程语义模型

### Viewport 初始呈现与记忆

画布视口属于 UI 状态。以下 offset 规则适用于 egui 的 `<project>.rfstudio-layout.json`。

[Tauri 建模案例](studio-workbench-03-modeling.md#m03-流程图放置与布局)使用[独立布局 v1](../topics/case-library.md#建模案例的独立布局-v1)。设备中心与手动视口中心使用世界坐标，手动视口另存倍率。适配全图时清除手动视口。移动、平移与缩放纳入布局保存和关闭保护，查找与回图只临时定位。布局不进入工程输入、求解或文档历史。

[Tauri 拓扑工具](studio-workbench-03-modeling.md#m04-拓扑事务)限建模案例。放置不自动接线。按 L 进入连接，点选端口或用列表选定流股及端点。先看方向与影响，再确认写入。已占端口可打开原流股，不能被新连接抢占。来源未接、两端未接与外送分别显示。断开保留流股，删除另行确认。撤销删除恢复设备离图时的位置，保留其他设备和视口的最新调整。

冻结约束：

- 打开示例或项目后，若 sidecar 中没有 viewport offset，shell 可根据当前单元与流股 bounds 做初始 fit-to-content / center，让小流程自然处于可视区域中央。
- 若 sidecar 中已有 viewport offset，shell 可优先恢复该 offset，避免用户每次重开项目后重复平移画布。
- 点选流股时，标签可直接激活。在线身附近按指针到可见线段的距离选取，容差为 8 个逻辑像素，多股同时命中时优先最近的一股。每条流股保留一个键盘与辅助技术可激活的按钮。
- 空白处点按可清除对象选择。从空白处开始拖动可平移画布，即使释放时指针已落到流股上。从单元、端口、流股线身或标签开始的手势留给对应对象。即使按下、移动和释放集中在一帧，视口仍按起始偏移与指针总位移更新并保存。[指针回归与实窗](../devlogs/2026-11/2026-W49.md#2026-12-06-未命名工程覆盖保存并关闭)
- 手动平移和「适应内容」将视口记在当前工作区。输入另一个工程的路径、等待打开确认或打开失败时，视口仍属于原工作区。已命名工程立即写入布局文件，未命名工程在首次保存时写入。
- 另存为时，副本继承上次手动平移或「适应内容」的偏移，包括显式的零偏移。源工程仅用过自动居中或对象定位时，重开副本按自己的画布大小自动居中。[保存与重开验收](../devlogs/2026-11/2026-W49.md#2026-12-05-首次保存与另存时的画布视口)
- 「适应内容」的画布提示和活动记录同时给出视口偏移及布局写入结果。未命名时说明首次保存会写入布局，写入成功时提示已保存，失败时给出文件路径、原因和重试操作。[实窗验收](../devlogs/2026-11/2026-W49.md#2026-12-05-画布适应内容的保存反馈)
- 用户触发 `Fit to content` 时，只允许基于当前 Canvas 内容 bounds 重算并保存 offset；不保存缩放、滚动历史、选区、完整 camera state，也不改变单元 placement。
- 项目树选择设备或流股后，画布按当前几何检查设备高亮框或流股中点标记。目标越界时，在绘制该帧前平移到可视区中央。目标已完整可见时保留偏移。外层面板按需纵向滚动。
- 从「当前问题」、失败步骤或运行诊断定位流股组成时，画布选择、检查器和「二维流向与路径」使用同一流股 ID。切到 Feed B 时，路径同步到 `Mixer · inlet_b`。失败或结果过期时保留方向，当前结果有效时才显示流量和来源。[双进料定位复核](../topics/unitops/mixer.md#第二股进料失败定位与恢复)
- 每次定位只处理一次，随后用户可以自由平移。自动定位仅改变会话视口，重开工程仍读取上次手动平移或「适应内容」保存的偏移。
- 初始 fit-to-content 不写入 `FlowsheetDocument`，也不进入 `CommandHistory`。
- 单元位置始终由布局决定，视口平移只改变其屏幕坐标。
- 若存在 `<project>.rfstudio-layout.json` sidecar，单元 placement 仍以 sidecar 为准；viewport 可恢复 sidecar offset，缺 offset 时才基于这些位置计算初始可见范围。

## 流线视觉模型

### 当前物料流股图层

[PR76 无回路编辑区](studio-workbench-03-audit.md#05-结果失效与恢复)保留静态连接方向。空间允许时，流股标签显示摩尔流量。悬停连线、标签或已连接端口查看温度、绝压和摩尔流量。草稿阶段标明已应用工况，结果失效后以「—」占位。加热器题注是已应用规格。以下着色与图例适用于通用结果快照。

- 默认显示连接方向。摩尔流量、流股温度和流股绝对压力各自从工作区 `FlowResultView::Current` 读取同一份求解结果。图层选择属于工作区会话，换工程或重开时重置。图层切换保留流股选择，独立于工程事务和运行资格。 [结果呈现规则](../topics/results-review-diagnostics.md#流程可视化与回放规划)
- 图例按当前结果的执行身份查找运行号，并与工程修订一同显示。运行记录不可用时，图例明确标注快照序号和修订。`Stale`、`Missing`、`Failed` 撤下快照身份、色带和读数。
- 画布工具栏保留共享下拉选择。图例与图形内容可纵向滚动，画布拖拽继续用于平移或编辑。如果图例和定位目标能同屏，滚动纳入两者。短线标签受空间限制时，绝压图例仍显示所选流股的当前读数。
- 流股标签只在线段经过可视绘图区时显示。线身着色、流向示意和诊断标记各自按对应结果与状态绘制。虚线仅在可见裁剪区内细分，远距离流股不会按整条线长生成虚线。

### 目标

把“这是什么流线”和“它当前是什么状态”拆成两层表达，避免单一颜色承担全部语义。

### 流线类型

建议先冻结画布层类型枚举：

```rust
pub enum StreamVisualKind {
    Material,
    Energy,
    Signal,
}
```

补充约束：

- `Material` 直接对应当前 MVP 主线
- `Energy` / `Signal` 先作为 UI / Canvas 预留视觉类型，不要求当前立刻落到求解主线
- 若后续核心语义尚未接通，`Energy` / `Signal` 可先只用于编辑占位、辅助连线或未来端口规划

### 流线状态

建议先冻结画布层派生状态：

```rust
pub enum StreamVisualState {
    Suggested,
    Incomplete,
    PendingSolve,
    Converged,
    Unconverged,
    Warning,
    Error,
    Disabled,
}
```

解释：

- `Suggested`：ghost suggestion，尚未写回文档
- `Incomplete`：正式对象已存在，但端口或连接仍不完整
- `PendingSolve`：连接已形成，但当前结果仍待求解或已过期
- `Converged`：当前结果可视为收敛
- `Unconverged`：已有结果但未达到收敛要求
- `Warning`：存在非致命诊断
- `Error`：存在阻断性问题
- `Disabled`：当前被过滤、冻结或非活动显示

补充约束：

- `StreamVisualState` 是 UI 派生状态，不应直接替代求解器内部状态枚举
- 求解器如补出更细诊断，可在 UI 层映射到这些稳定视觉状态

### 动效模式

建议先冻结：

```rust
pub enum StreamAnimationMode {
    Static,
    Directional,
    Pulsing,
}
```

解释：

- `Static`：静态显示
- `Directional`：沿流向显示轻量方向动效
- `Pulsing`：用于强调待关注、待补全或异常

冻结约束：

- 动效是增强信息，不是唯一信息来源
- 禁止只靠动画表达关键状态，静止截图下仍应可读

### 风格编码原则

- 主色优先表达 `StreamVisualKind`
- 饱和度、透明度、线型、箭头动效、发光强弱与徽标优先表达 `StreamVisualState`
- 不把“未收敛一定淡蓝、收敛一定绿色”写死为产品语义
- 具体主题色在后续 UI 主题阶段再做可访问性和对比度校验

当前建议的非冻结方向：

- `Material`: 青绿系
- `Energy`: 琥珀 / 橙系
- `Signal`: 紫灰 / 石板系
- `Suggested` / `Incomplete`: 灰态或低饱和表达优先

## Suggestion 交互契约

### 目标

让标准单元放置后的常见下一步动作，可以以 ghost 形式出现，并在用户确认后快速转成正式文档命令。

### Suggestion 来源

建议先冻结来源枚举：

```rust
pub enum SuggestionSource {
    LocalRules,
    RadishMind,
}
```

原则：

- `LocalRules` 适合标准端口补全、邻近节点连线补全和明显命名补全
- `RadishMind` 适合在局部上下文更复杂时做候选排序和补充推荐
- 两者可并存，但最终都统一进入同一套 UI suggestion 状态

### Suggestion 类型

建议先冻结：

```rust
pub enum GhostElementKind {
    Port,
    Connection,
    StreamName,
}
```

补充约束：

- ghost element 是候选 UI 元素，不是正式 flowsheet 对象
- 只有在用户接受后，才转成正式命令

### Suggestion 生命周期

建议先冻结：

```rust
pub enum SuggestionStatus {
    Proposed,
    Focused,
    Accepted,
    Rejected,
    Invalidated,
}
```

解释：

- `Proposed`: 已生成，等待用户关注
- `Focused`: 当前默认接受目标或 hover 目标
- `Accepted`: 已触发接受，等待本地命令写回
- `Rejected`: 用户明确拒绝
- `Invalidated`: 因文档变化、校验失败或上下文失效被丢弃

### 接受与拒绝语义

冻结以下交互口径：

- 当前 GUI 的 `Tab`、鼠标及旧接受命令对有写入载荷的 `Focused` suggestion 先打开 A2 预览；连接展示准确端点，创建展示完整流股模板，打开动作不写文档
- 预览内显式接受才经同一推荐会话校验；草稿、旧修订、过期预览或无唯一候选时不能写回，按键不能从打开动作透传为接受
- 画布上下文的 `Esc` / dismiss 对写入建议按本修订忽略，可从建议区恢复；预览内 Escape 只关闭预览。不影响当前问题计数、模型或结果资格
- 无写入载荷的导航建议保留原定位语义；完整状态与验收见 [A2 首批](../topics/modeling-assistance-and-specifications.md#a2-i2--i3-实现与验收状态2026-10-11)
- 接受 / 拒绝 suggestion 默认不进入 `CommandHistory`
- suggestion 转成正式文档命令后的实际文档变更，才进入 `CommandHistory`

### 接受后的写回流程

必须遵守以下顺序：

1. 用户打开 ghost suggestion 的预览，检查端点或完整创建模板
2. 用户在预览中显式接受
3. Studio 重验会话、修订、草稿与当前候选，并转换为本地文档命令
4. 本地 canonical port 规则和连接校验执行
5. 校验通过后写回 `FlowsheetDocument`，形成一次正式历史事务
6. ghost 元素刷新，正式对象进入文档；重检结论与提交回执分开，不自动运行

禁止以下路径：

- `RadishMind` 直接改文档
- 画布层直接改文档
- 未校验就把 suggestion 写成正式连接

## 建议的最小 UI DTO

下面这组结构只作为冻结边界的方向，不代表当前马上完整实现：

```rust
pub struct CanvasInteractionState {
    pub view_mode: CanvasViewMode,
    pub suggestions: Vec<CanvasSuggestion>,
    pub focused_suggestion_id: Option<CanvasSuggestionId>,
}

pub struct CanvasSuggestion {
    pub id: CanvasSuggestionId,
    pub source: SuggestionSource,
    pub status: SuggestionStatus,
    pub confidence: f32,
    pub ghost: GhostElement,
    pub acceptance: Option<CanvasSuggestionAcceptance>,
    pub reason: String,
}

pub enum CanvasSuggestionAcceptance {
    MaterialConnection(CanvasSuggestedMaterialConnection),
}

pub struct CanvasSuggestedMaterialConnection {
    pub stream: CanvasSuggestedStreamBinding,
    pub source_unit_id: UnitId,
    pub source_port: String,
    pub sink_unit_id: Option<UnitId>,
    pub sink_port: Option<String>,
}

pub enum CanvasSuggestedStreamBinding {
    Existing { stream_id: StreamId },
    Create { stream: MaterialStreamState },
}

pub struct GhostElement {
    pub kind: GhostElementKind,
    pub target_unit_id: UnitId,
    pub visual_kind: StreamVisualKind,
    pub visual_state: StreamVisualState,
}
```

补充说明：

- `confidence` 只用于 suggestion 排序与默认接受策略，不应直接暴露为业务真相源
- `acceptance` 是 suggestion 对应的正式接受载荷；它必须足够描述本地文档写回所需的 stream / port 语义，不能再只靠 `target_unit_id` 临时猜命令
- `reason` 用于解释为什么推荐，便于 UI 提示和后续调试
- `visual_kind` / `visual_state` 允许 suggestion 与正式流线共用同一套渲染语义

## MVP α 画布闭环口径

当前已不再停留在“下一轮才接本地 LocalRules suggestion”的阶段。MVP α 画布闭环按下面口径维护：

1. `Planar` 继续是默认编辑视图，`Perspective` 仍只是后续增强展示预留。
2. MVP 单元放置、对象选择、suggestion focus / accept / reject、离散 layout nudge 都应通过正式 command surface 或 shell-local UI state 进入，不保留长期并行的 widget 私有状态改写分支。
3. suggestion 转成正式文档命令后的实际文档变更才进入 `CommandHistory`；suggestion focus、reject、viewport、面板切换和 hover 不进入文档历史。
4. 整股断开保留流股规格，单端断开解除对应绑定，删除流股会先解除物料端口绑定。重连保留已有端点与原流股 ID。选择和预览只修改本地界面状态，成功补端才进入工程历史，撤销 / 重做以一次连接为单位。
5. Layout sidecar 只保存 shell / layout 相关状态；缺少 sidecar 时可以用 transient grid slot pin 出初始位置，但必须在 presentation 中保持可解释，不反向污染 flowsheet 语义。当前已允许单元块直接拖动位置，拖动 active 时应避免同时触发 viewport pan，释放后仍只写 sidecar，不写 `FlowsheetDocument`、不递增 revision、不进入 `CommandHistory`。
6. viewport 初始居中、`Fit to content` 和 sidecar 级 offset 记忆已落地；后续若继续扩展 viewport，只允许在明确 shell-local / sidecar 边界内做单能力增量，不得把 viewport 混入项目语义、求解输入或文档历史。短线段标签后续若继续优化，应作为 Canvas presentation 专题处理，不引入自动布线。

导航按对象种类和 ID 核对当前工程对象。有画布位置时，绘制和定位从同一份当前视图解析锚点。整股断开后，流股仍可从项目树或命令面板选回检查器，此时画布没有连线或可滚动到的锚点。撤销断开后可再次定位到连线。只有对象确已删除时才报告对象失效。 [流股断开与恢复](../topics/flowsheet-modeling-and-solve.md#流股源端与整股断开2026-11-23) · [单元删除与重命名](../topics/flowsheet-modeling-and-solve.md)

## 当前仍待后续细化的问题

1. `Energy` / `Signal` 在核心语义未接通前，是否允许先以纯 UI 占位对象存在
2. `Perspective` 视图是否需要单独的深度排序策略和遮挡规则
3. 任意端口选择或跨类型重连是否有独立建模需求，进入开发前需明确对应端口与拓扑契约
4. suggestion 是否需要批量接受，还是严格先从单条接受开始
5. 后续快捷键扩展继续保持属性 / 文本焦点隔离；当前 Tab 先预览及不透传接受已随 A2 验证
6. `RadishMind` suggestion schema 是否与本地 `LocalRules` 输出完全同构，还是允许额外解释字段
7. 短线段流股标签当前按空间不足时隐藏处理；后续是否需要更复杂的避让、缩放阈值或多标签排布，应作为 presentation 专题设计，不引入自动布线
