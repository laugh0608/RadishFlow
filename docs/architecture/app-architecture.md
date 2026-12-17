# App Architecture

更新时间：2026-12-17

> 现行桌面使用 `egui`。见[应用层状态归属](app-session-ownership.md)、[Tauri 2 规划](studio-ui-topic-plan.md)和[当前状态](../status/current.md)。

## 当前目标

用途：记录 MVP β Studio 建模与结果核对的状态、命令和平台边界。
读者：维护 Studio、`rf-ui`、求解桥接和项目生命周期的开发者。
不包含：新的产品排期、完整商业化界面或逐日验证记录。

单位设计与状态见 [单位总纲](../topics/units-and-quantity-system.md)；辅助、设备及 UI 重评按 [平台规划](simulation-platform.md#单位辅助与设备工程的协作) 推进。

长期边界见 [模拟平台规划](simulation-platform.md)：`SimulationMode::Active / Hold` 表示运行触发策略，工程模型、运行任务与数值状态分离。COM / 脚本及录制共用描述和应用命令；`CommandHistory` 只负责文档 Undo / Redo，运行、保存、导出与动态检查点另有契约。CLI 已支持参数化运行与有序建模，见 [Studio B3-5](../topics/studio-main-workflow.md#b3-5无界面创建连接与步骤身份引用)。

AF6 的[代码链路与场景审查](../topics/modeling/solver-strategies-and-assembly.md#af6-扩展边界复核2026-10-31)已完成审查：工程与索引在提交时捕获，数值上下文装载后固定，经 Ready 重验才执行；数学试算工作区归单次执行，UI / store 只消费正式输入与有资格的结果。现有单元步骤、快照序号和墙钟不承载积分时间。QS0 有限物料任务已接入独立后端、会话计划、守卫结果与 GUI / CLI，不占用完整流程快照。QS1—QS4 则通过工程 v4 保存正式流程计划，采用输入＋计划双资格及独立结果载荷；两类任务不能混为同一结果。

## 冻结决策

冻结决策：

1. MVP 保持单文档工作区，不做多文档容器优先设计
2. “单文档工作区”不等于“单文件实现”，代码仍按职责拆分，避免单文件持续膨胀
3. 属性编辑采用字段级草稿态，只有在语义提交时才写回文档
4. 求解控制采用 `SimulationMode` 与 `RunStatus` 分离建模
5. 求解结果采用独立 `SolveSnapshot`，不直接污染 `FlowsheetDocument`
6. 结果快照保留按步展开能力，为后续结果审阅、差异比较和操作脚本留接口
7. 撤销/重做当前采用 snapshot-backed `CommandHistory`：历史记录仍保留语义 `DocumentCommand`，执行时应用对应 `before / after` flowsheet 快照
8. 用户可触达运行入口在求解前统一使用通用 `Flowsheet` readiness 检查真实建模输入，不使用小案例作者清单作为运行 gate

## 顶层分层

`rf-app` 只直接依赖 `rf-model`。`DocumentSessionMut` 独占借用工作区的文档、历史与运行接收状态。[纯 CLI 构建](../reference/headless-cli.md#构建与启动)关闭 `desktop`，保留同一工作区入口。

`rf-app` 负责[流股校验与求解状态](app-session-ownership.md#流股校验与求解会话)、[单元校验](app-session-ownership.md#单元规格与继承值校验)、对象与流股变量查询、规格检查状态和[结果守卫](../reference/solve-snapshot-results.md#结果动作重验)。工作区保留离开保护与快照，界面管理面板、画布、选中、焦点和临时输入。CLI 与 `egui` 共用事务与查询，禁止复制可写状态。

## 各层职责

### `apps/radishflow-studio`

这是应用组合根。

职责：

- 应用启动
- 窗口初始化
- 顶层菜单与工具栏装配
- 工作区与文档生命周期管理
- 组装 `rf-app`、`rf-ui`、`rf-store`、`rf-solver` 等能力
- 负责 `AuthSessionState` / `EntitlementState` 与 `StoredAuthCacheIndex` 之间的桥接与同步
- 负责控制面 `entitlement` / `manifest` / `lease` / `offline refresh` 的协议映射、下载租约与本地缓存落盘编排
- 桌面流程、设备校核和独立物料衡算共享一个后台计算名额。任务所有者按运行身份处理取消、接收和退出收尾。同步兼容入口沿用原调用方式。[AF3 运行契约](../topics/runtime-messages/run-control-and-watch-conditions.md)
- AF4a / AF5a 的 `rf-ui::project_query` 只读发现工程对象；流程 / 设备分别检查结果资格，执行来源随结果保留，见[查询契约](../topics/variable-and-object-browser.md#af4a-工程发现与上下文契约2026-10-24)。
- 负责把 Studio shell 入口组织为可复现的 MVP α / β 工作流：默认显示 Home，普通空白项目先进入独立 `物性` 页，小案例作者入口可从空白项目直接进入左侧 `模块` 清单，进入 case 后暴露主路径命令
- 负责让 `流程图` / `流程运行` 上下文工具栏、Run Panel `Resume`、`F5 / Shift+F5`、AppHost、StudioGuiDriver、StudioGuiHost command registry 等正式运行入口复用同一层建模输入 readiness；shell 只负责 notice、focus 和用户反馈，不在各入口复制另一套输入判断
- 负责在 GUI shell 层提供用户操作与求解审计输出；默认 stderr 日志只作为开发态 smoke 和诊断入口，不替代未来正式审计 / telemetry 设计
- Windows 在主线程创建 `eframe` / `winit` 事件循环。等待确认导出覆盖时，窗口关闭与 `Cmd+Q` 均保留弹窗。其余关闭条件满足后，干净且空闲的最后一个窗口清理逻辑窗口并结束当帧布局，脏工作区须先确认。
- 负责桌面窗口渲染后端选择：macOS 开发态使用 `eframe/wgpu` + Metal backend；裸二进制系统日志后续由 `.app` bundle / `Info.plist` / 签名打包流程治理

不应承担：

- 热力学计算
- 单元求解逻辑
- 目标上不承担画布图元绘制细节；当前绘制实现仍在 Studio，尚未移至 `rf-canvas`
- 项目文件读写细节
- 把视觉主题、按钮样式、面板密度或日志展示直接写成求解 / 文档语义

### Studio Shell UI 规范化边界

Studio 首页、工作台分区、运行后结果视图和项目切换确认流程已落地。shell UI 边界按以下稳定入口治理：

- Home 是默认首页，不读取 `SolveSnapshot` 或编辑流程图。新建空白项目先进入 `物性`；独立设备入口创建空流程并进入 `设备`，不要求物性包；小案例入口另展示只读建模清单，不自动生成流程或写入历史。
- `StudioGuiWindowHomeCaseTileModel` 承载预览、路径 / 来源、物性包、组分及状态。独立当前卡片取 `workspace_document`。最近卡片按工作区原生路径判断是否返回当前工程，打开目标取自最近列表。`package_summary` 映射可读 label，稳定 package id 保留在内部契约。
- `StudioGuiWindowHomePreviewModel` 区分小图、计数与不可用。真实工程超过 6 单元不投影节点 / 边；独立当前卡片取快照计数。小图仅连通单向链画箭头，其余无箭头。预览最多两行，名称省略并保留完整提示 / 辅助功能文本，窄区改计数。示例沿用标题投影，未知物流数不补造；读取 / 缓存策略保持。
- 新建、打开、关闭读取 `ProjectSaveState`。保存、另存重试与升级确认复核工程及草稿。v4 流程计划还核对清单变更代次。建模输入按已提交值保存，取消、失败或仍有草稿时保留窗口。Home 返回只切页。[生命周期](../topics/project-lifecycle-storage.md#u2-离开保护与保存状态)
- 进入 case 后，第一层只保留 `文件 / 主页 / 物性 / 设备 / 流程图 / 流程运行 / 流程结果 / 工具 / 设置` 主入口、当前项目摘要和必要状态。普通空白项目选齐 package 和至少一个项目组分前，`流程图` 入口不可用；禁用原因必须来自 Property page DTO 的同一 readiness。
- `物性 / 流程图 / 流程运行 / 流程结果` screen 下方分别消费 `window.property_context_toolbar`、`window.flowsheet_context_toolbar`、`window.run_context_toolbar` 和 `window.result_context_toolbar`。工具栏只展示当前 screen 的主路径命令和状态，不展开调试命令全集；`流程运行` 工具栏不重复 Monitor 状态 chip，`流程结果` 工具栏不把所有 stream / unit focus command 展开成长按钮。
- 工作台左侧为 `模块 / 项目`，中央为 Canvas，右侧为 `检查器 / 模块设置 / 模块结果 / 变量浏览器`，底部为消息、计算过程、收敛、建议、当前问题和结果表。`模块` 消费 Canvas palette，按 `流股源 / 调节单元 / 汇合与分离` 分类。`项目` 提供项目输入摘要、示例和对象树。项目级输入在独立 `物性` 页编辑，两处使用同源物性包标签。
- 浏览器展开与侧区共用工作区选择、查询和定位。壳层持有视图状态和批次勾选，返回清单按当前 Feed 出口连接复核。工程保存有序关注引用，显示值按当前输入与结果资格读取。 [变量浏览器](../topics/variable-and-object-browser.md)
- `模块设置` 只消费 `StudioGuiWindowModuleSettingsModel`，从 active unit Inspector detail 派生参数摘要、字段、端口、连接动作和诊断动作；参数摘要不得混入 latest-result。`模块结果` 只消费 `StudioGuiWindowModuleResultsModel`，从 Current `FlowResultRecord` 派生选中单元结果、consumed / produced stream、related steps、diagnostics 和 diagnostic actions。
- 手动流程受理后「计算过程」跟随本次运行。自动重算、设备校核、独立物料和占用回执保留审阅位置。关闭日志前先轮询任务，在途回原按钮，回收后焦点交给可见页面。设备来源页与日志并存时，Esc 按焦点关闭并返回各自入口。[AF3 验收](../topics/runtime-messages/requirements-traceability.md#接下来的事项)
- 结果表、复制与导出只读消费 Current `FlowResultRecord`。过期时显示提示。「计算过程」保留所选运行的身份，历史移除后提示不可用。仅当前结果所属运行提供「查看结果」。
- 流程诊断与独立物料失败共用只读画布导航。端口标记和返回各自核对诊断动作或物料运行资格。失效时返回来源页并聚焦提示。
- 底部 `结果表` 的 stream / unit 行必须派发正式 `inspector.focus_stream:*` / `inspector.focus_unit:*`，分别定位到右侧 `检查器` / `模块结果`，底部仍停留在 `结果表`。底部状态汇总只消费 `StudioGuiWindowStatusSummaryModel`，snapshot 一致性等低高度信息可以放在标题行，不另建 shell 私有摘要。
- 开发态 stderr 与 GUI activity 可继续服务 smoke，但正式 UI 只展示用户能采取行动的摘要，不把平台 timer、`TimerElapsed`、`SystemTime` 或 host internals 混入主路径。

当前 Studio UI 主设计稿已收敛到 `docs/architecture/designs/studio-client-main.pen`。它是设计目标，不代表当前代码已达到最终视觉细化。实现时必须复用既有 `WorkspaceDocument`、inspector draft、command surface、run panel state 和 Current `FlowResultRecord`。布局变化不得新增私有选择、结果、诊断或参数缓存。

### 独立设备编辑边界

`WorkspaceState.engineering` 持有正式输入、设备历史及逐行结果资格，`equipment_editor` 持有各目标草稿与确认；命令经 bootstrap 进入应用层，与流程历史分离。保存不应用草稿，文本撤销不进入设备历史。shell 管理选择、焦点 / 滚动及不可变输出捕获：单行只检查自身依赖，矩阵检查全体成员、执行、草稿和项目单位，写前重验；非 Current 行保留状态而不输出旧数值。F5 只校核所选行，切行不提交草稿。C1 预览 / 确认复用编辑器原子事务，固定证据展示与输出已接通。设备计算不依赖流程 Run，重开结果 Missing。详见 [工程基础](../topics/engineering-basis-and-cases.md)与[分离器输出](../topics/equipment/separator-sizing-and-rating.md)。

### Studio Main Presentation 边界

`studio_main` 通过 `StudioGuiWindowModel` 投影 Home、Property、四类 context toolbar、底部状态、Module Settings / Results 和结果定位；详细映射见 `docs/architecture/designs/studio-client-main-brief.md`。

壳只读工程、物性、结果和诊断投影。最近项目由偏好和 `project_open` 映射。各入口从文档和候选项映射可读的物性包名称。

`studio_gui_shell/panels/runtime/` 按 mod、results、inspector 拆分。模块设置 / 结果变更先补正式 DTO 与定向回归，再接渲染；没有正式命令的帮助区保持空状态，不伪造功能。

### `rf-app`

`FlowsheetDocument::new` 从 r0 开始，`from_revision` 恢复流程、已存修订及完整元数据。[`commit_command`](app-session-ownership.md#文档提交边界) 更新文档并记录历史。[`replay_command`](app-session-ownership.md#文档历史回放) 更新文档和游标，不追加历史。[流程身份与回执](app-session-ownership.md#第二批实施边界)按会话、输入、计划、接收代次及运行 ID 一次性判定。

### `rf-ui`

- 工作区持有 `rf_app::FlowsheetDocument`，保留旧类型导出
- 选择集状态
- 文档命令定义、分发、回放前输入检查及回放后刷新
- 面板状态
- 属性编辑事务
- 运行请求与结果视图状态

建议未来逐步形成的子模块：

- `app_shell`
- `document_workspace`
- `selection`
- `commands`
- `inspector`
- `run_panel`
- `result_panel`
- `log_panel`

截至 2026-04-02，`rf-ui` 已先落地最小 `run_panel::RunPanelState`，用于承接运行栏摘要；当前又进一步补出 `RunPanelCommandModel`、`RunPanelViewModel`、`RunPanelPresentation` 与 `RunPanelWidgetModel`，把“主动作是谁、按钮是否显示、按钮是否可点，以及最小运行栏该如何渲染和激活这些动作”冻结到 UI 自有模型里。更细的事件流编排继续留在 Studio 层的 `workspace_control` / `run_panel_driver` 收口。

### `rf-canvas`

这是历史目标中的纯画布能力层，不应承载流程求解或业务决策。当前 `rf-canvas` 仍只有占位函数，实际绘制、命中与拖动代码位于 Studio；下列职责是目标拆分，不表示该 crate 已实现这些能力。

职责：

- 节点绘制
- 端口绘制
- 连线绘制
- 视口缩放、平移、框选
- 命中测试和拖拽反馈

不应承担：

- 物性计算
- 流股状态解释
- 单元求解调度
- 项目持久化

## 文档模型

桌面应用当前建议采用“单文档工作区优先”的模型，而不是一开始就做多文档复杂容器。

当前推荐结构：

- `AppState`
- `AuthSessionState`
- `EntitlementState`
- `WorkspaceState`
- `FlowsheetDocument`
- `UiPanelsState`
- `SelectionState`
- `CommandHistory`
- `SolveSessionState`
- `SolveSnapshot`

这样做的原因：

- MVP 阶段只有一个主流程图文档就足够
- 更容易把编辑态和求解态分开
- 后续要扩展多文档，也可以在外层再包一层文档容器

这里需要特别说明：

- 单文档工作区是产品形态决策
- 单个源码文件原则上不超过 1000 行，这是默认工程实现约束，不是可长期忽略的软建议
- 文件一旦接近或超过 1000 行，后续新增实现应优先拆分职责、提取子模块或测试 helper，而不是继续把新状态和新流程堆进原文件
- `src/` 下源码应按职责做浅层目录分组，优先使用 1 层子目录收纳同域模块，避免长期把所有模块平铺在 `src/` 根下，也避免为了“整齐”堆出过深目录树

两者不能混为一谈。  
即使当前保持单文档模式，源码层面也应拆分 `AppState`、文档状态、命令系统、求解状态和面板状态，而不是堆进一个大文件。

## 推荐状态结构

当前建议先冻结为“一个应用壳 + 一个工作区 + 一个文档真相源 + 一组运行态/交互态子对象”的结构。

对象所有权先明确如下：

- `AppState` 只拥有一个 `WorkspaceState`，同时持有应用级登录态与授权态，不提前做多工作区或多标签容器
- `WorkspaceState` 拥有当前文档、交互态、撤回历史、求解会话和快照历史
- `FlowsheetDocument` 是用户语义提交后的真相源，也是后续 `rf-store` 的主要持久化对象
- `CommandHistory` 只记录语义化文档命令，不吞入运行控制和纯 UI 临时行为
- `SolveSessionState` 只描述“当前文档修订号的运行意图与运行状态”，不拥有快照实体
- `SolveSnapshot` 是不可变结果记录，由 `WorkspaceState` 的快照历史持有

### `AppState`

建议最小字段：

- `workspace: WorkspaceState`
- `auth_session: AuthSessionState`
- `entitlement: EntitlementState`
- `preferences: UserPreferences`
- `log_feed: AppLogFeed`

冻结边界：

- `workspace` 是当前唯一活跃工作区；MVP 不做 `Vec<WorkspaceState>` 或标签页容器
- `auth_session` 只保存桌面端登录态、当前用户摘要和安全凭据引用，不保存明文 token
- `entitlement` 只保存授权快照和派生包清单，不反向充当文件缓存目录真相源
- `preferences` 只保存应用级偏好，不保存当前文档内容、求解结果或草稿值
- `log_feed` 只作为应用级事件与诊断入口，不反向充当文档或结果真相源

### `AuthSessionState`

建议最小字段：

- `status: AuthSessionStatus`
- `authority_url: Option<String>`
- `current_user: Option<AuthenticatedUser>`
- `token_lease: Option<TokenLease>`
- `last_authenticated_at: Option<DateTimeUtc>`
- `last_error: Option<String>`

冻结边界：

- `AuthSessionState` 放在 `AppState` 外层，而不是放进 `WorkspaceState` 或 `FlowsheetDocument`
- `token_lease` 只保存到操作系统安全存储的引用和到期时间，不保存明文 access token / refresh token
- `current_user` 只承载当前用户摘要，不承载完整授权快照或物性包清单

### `EntitlementState`

建议最小字段：

- `status: EntitlementStatus`
- `snapshot: Option<EntitlementSnapshot>`
- `package_manifests: BTreeMap<String, PropertyPackageManifest>`
- `last_synced_at: Option<DateTimeUtc>`
- `last_error: Option<String>`

冻结边界：

- `EntitlementState` 放在 `AppState` 外层，因为它与整个桌面应用授权相关，而不是与单文档绑定
- `snapshot` 只描述授权边界，不承载实际物性包内容
- `package_manifests` 只描述“哪些包可见、来自哪里、何时过期”，不直接替代 `rf-store` 的本地缓存索引

### `WorkspaceState`

建议最小字段：

- `document: FlowsheetDocument`
- `document_path: Option<PathBuf>`
- `last_saved_revision: Option<u64>`
- `project_presentation: ProjectPresentationState`
- `selection: SelectionState`
- `panels: UiPanelsState`
- `drafts: InspectorDraftState`
- `command_history: CommandHistory`
- `solve_session: SolveSessionState`
- `snapshot_history: VecDeque<SolveSnapshot>`
- `run_panel: RunPanelState`

冻结边界：

- `document` 是当前唯一打开文档
- `document_path` 和 `last_saved_revision` 属于工作区运行态，不写入 `FlowsheetDocument`
- `selection`、`panels`、`drafts` 都是瞬时 UI 状态，不能污染文档真相源
- `command_history`、`solve_session`、`snapshot_history` 并列存在，互不吞并
- `snapshot_history` 负责持有不可变快照实体，`SolveSessionState` 只保留引用
- `run_panel` 派生摘要与命令，不替代会话、快照或日志；视图消费 `RunPanelViewModel`
- `project_presentation` 持有单位集、保存基线、来源版本与独立历史；不推进求解修订，见 [存储接口](../topics/units/unit-sets-and-persistence.md#u2-存储接口)

### `FlowsheetDocument`

建议最小字段：

- `revision: u64`
- `flowsheet: Flowsheet`
- `metadata: DocumentMetadata`

冻结边界：

- `revision` 为单调递增 `u64`；实际文档变更及 Undo / Redo 后递增。相同有效输入不新增修订或历史、不旧化结果
- 保存、另存为、切换面板、框选、缩放、草稿字符变化都不递增 `revision`
- `flowsheet` 只承载流程图对象模型、参数、连接和用户显式设定值
- `metadata` 只承载文档元信息，不承载文件路径、选择集、求解态或用户偏好

### `CommandHistory`

`rf_app::CommandHistory<C>` 保存 `entries: Vec<CommandHistoryEntry<C>>` 和 `cursor: usize`。`rf-ui` 的同名别名将 `C` 绑定为 `DocumentCommand`。

- 条目保留 `revision: u64`、`command: C` 和两个 `Option<Flowsheet>` 快照 `before`、`after`。
- 游标指向下一条可重做命令。撤销后提交新命令会截断从游标开始的分支。
- 工作区只记录成功写回的文档命令。打开、保存、切换求解模式、框选和缩放不入栈。

### `SolveSessionState`

`rf-ui` 用 `FlowSnapshotHeader` 绑定 [rf-app 求解会话](../../crates/rf-app/src/solve_session.rs)。当前字段如下。

- `mode: SimulationMode`
- `status: RunStatus`
- `observed_revision: u64`
- `pending_reason: Option<SolvePendingReason>`
- `latest_snapshot: Option<SolveSnapshotId>`
- `latest_diagnostic: Option<DiagnosticSummary>`

冻结边界：

- `mode` 表示当前运行策略，只允许 `Active` / `Hold`
- `status` 表示针对 `observed_revision` 的最近检查或求解状态
- `observed_revision` 明确绑定当前会话状态所描述的文档修订号，避免状态和文档脱节
- `pending_reason` 只解释“为什么当前修订号还需要下一次检查/求解”，不承载失败详情
- `latest_snapshot` 只保存快照引用，不直接内嵌完整 `SolveSnapshot`
- `latest_diagnostic` 只保存摘要；完整诊断明细进入 `SolveSnapshot`

### `SolveSnapshot`

建议最小字段：

- `id: SolveSnapshotId`
- `document_revision: u64`
- `sequence: u64`
- `status: RunStatus`
- `summary: DiagnosticSummary`
- `diagnostics: Vec<DiagnosticSnapshot>`
- `steps: Vec<StepSnapshot>`

冻结边界：

- `SolveSnapshot` 一旦生成即不可变
- `document_revision` 明确绑定该快照对应的文档修订号
- `sequence` 用于区分同一 `document_revision` 上的多次运行
- `summary` 是结果入口摘要，完整诊断和按步执行数据分开放在 `diagnostics` / `steps`
- 快照实体由 `WorkspaceState.snapshot_history` 持有，并按有界窗口保留
- 当前实现允许先由内核 `rf-solver::SolveSnapshot` 生成最小求解结果，再在 `rf-ui` 中映射为 UI 层 `SolveSnapshot`，避免 UI 层直接依赖内核内部执行细节结构

## 最小状态草案

字段与职责见上文。类型定义以 `rf-app` 和 `rf-ui` 为准。

这里有几条已经冻结的实现口径：

- `WorkspaceState` 当前只持有一个 `FlowsheetDocument`
- `AuthSessionState` 和 `EntitlementState` 当前挂在 `AppState` 外层，而不是混入工作区文档态
- `document_path` / `last_saved_revision` 明确留在 `WorkspaceState`，不混进 `DocumentMetadata`
- `FlowsheetDocument` 只表示用户编辑态，不持有求解器内部态或 UI 瞬时态
- `SolveSessionState` 只引用快照，不直接内嵌完整结果对象
- `WorkspaceState.snapshot_history` 明确承担快照所有权
- `CommandHistory` 与 `SolveSessionState` 并列，而不是互相吞并
- `RunPanelState` 当前作为 `WorkspaceState` 的派生 UI 状态对象存在，不额外引入 `rf-ui -> studio` 反向依赖

## 字段级冻结口径

### `DocumentMetadata`

建议最小字段：

- `document_id`
- `title`
- `schema_version`
- `created_at`
- `updated_at`

冻结边界：

- `DocumentMetadata` 只描述文档身份、标题和序列化兼容信息
- `document_path`、最近打开时间、面板布局、运行模式都不属于 `DocumentMetadata`
- `updated_at` 只在语义化文档提交成功后更新，不因保存、求解或切换选择集而变化

### `UserPreferences`

建议最小字段：

- `theme`
- `locale`
- `recent_project_paths`
- `panel_defaults`
- `snapshot_history_limit`

冻结边界：

- 这里保存的是“用户怎么用 App”，不是“文档当前是什么状态”
- `snapshot_history_limit` 只影响工作区内存中的快照保留窗口，不改变文档语义
- 应用级 `recent_project_paths` 独立保存在 `preferences.rfstudio-preferences.json`，v1 只记录可无损表示的 Unicode 路径。语言和主题等偏好仍待整合

### `AuthSessionState`

建议最小字段：

- `status`
- `authority_url`
- `current_user`
- `token_lease`
- `last_authenticated_at`
- `last_error`

冻结边界：

- `AuthSessionState` 是应用运行态，不进入项目文件
- 明文 token 不属于该对象；这里只允许保存安全凭据引用和到期时间
- 登录错误和授权错误可以在这里显示摘要，但不替代审计日志

### `EntitlementState`

建议最小字段：

- `status`
- `snapshot`
- `package_manifests`
- `last_synced_at`
- `last_error`

冻结边界：

- `EntitlementState` 是授权控制态，不进入 `FlowsheetDocument`
- `package_manifests` 只描述远端清单，不直接代替本地缓存索引
- 授权过期、离线租约过期和清单同步失败都通过这里驱动 UI 提示

### `DiagnosticSummary`

建议最小字段：

- `document_revision`
- `highest_severity`
- `primary_message`
- `diagnostic_count`
- `related_unit_ids`

冻结边界：

- `DiagnosticSummary` 是轻量摘要对象，用来驱动状态栏、结果摘要栏和运行栏提示
- 失败详情、逐条错误列表、单步执行结果不挤进摘要对象
- `document_revision` 必须与其描述的检查/求解对象保持一致

### `SolvePendingReason`

当前先冻结为以下最小语义集合：

- `DocumentRevisionAdvanced`: 文档发生新的语义提交，现有检查/求解结论失效
- `ModeActivated`: 用户从 `Hold` 切回 `Active`，系统待进入下一轮检查/求解
- `ManualRunRequested`: 用户显式触发一次检查或求解
- `SnapshotMissing`: 当前修订号还没有任何可引用快照

冻结边界：

- `SolvePendingReason` 只解释“为什么还有待办运行”，不重复表达 `Error` / `Unconverged`
- 真正的失败归因放在 `RunStatus` 与 `DiagnosticSummary` / `DiagnosticSnapshot`
- `pending_reason` 在生成与 `observed_revision` 对齐的新结果后应清空

## 命令对象草案

命令系统建议从一开始就区分“文档命令”和“UI 临时行为”。

当前建议进入历史栈的命令最小集合：

- `CreateUnit`
- `DeleteUnit`
- `ConnectPorts`
- `DisconnectPorts`
- `RenameUnit`
- `SetUnitParameter`
- `SetStreamSpecification`

当前不建议进入历史栈的行为：

- 框选
- 缩放
- 画布平移
- 面板展开/收起
- 临时输入中的草稿字符变化

补充冻结口径：

- `MoveUnit` 类型仍保留，但当前 Studio 移动 / 拖动只写 layout sidecar，不改文档 revision、不进入历史；不得因类型存在认定该命令已被消费
- 当前 `ConnectPorts` 必须显式携带 `stream_id`，并允许 `to_unit_id / to_port` 为空，以覆盖“复用已有 stream 接到 sink”与“创建 terminal outlet stream”两类正式 material connection 写回
- `SetSimulationMode`、`RunSolve`、`ClearResults` 属于运行控制动作，直接作用于 `SolveSessionState`
- `OpenDocument`、`SaveDocument`、`SaveDocumentAs` 属于文档生命周期动作，不进入 undo/redo 历史

## 草稿态结构建议

字段草稿集中归工作区；温压流量由 `NumericEditSession` 持有，原生控件消费 `NumericFieldPresentation`、通过带身份 / 代次的 `NumericEditCommand` 写入；组合输入和局部历史不进工程事务，其他字段沿用原类型。Inspector 按窗口持有临时单位覆盖，退役清其历史；保存只消费项目单位。

草稿保留原值、当前输入、变更事实和校验状态，供显式提交前验证及面板批量应用复用。数值解析、精度、组合输入和事务边界以 [单位编辑专题](../topics/units/input-drafts-and-interactions.md) 为准。

## 求解快照结构

各方法通过 [`FlowResultRecord`](../reference/solve-snapshot-results.md#方法载荷与共同入口) 保留对应载荷。共享头部记录来源、快照 ID、修订、序号、状态与诊断。以下为无回路载荷。

```rust
pub struct SolveSnapshot {
    pub common: FlowSnapshotHeader,
    pub steps: Vec<StepSnapshot>,
}

pub struct StepSnapshot {
    pub index: usize,
    pub unit_id: UnitId,
    pub summary: String,
    pub execution: UnitExecutionSnapshot,
    pub consumed_streams: Vec<StreamStateSnapshot>,
    pub streams: Vec<StreamStateSnapshot>,
}
```

结构关系：

- 快照关联冻结输入与正式计划，Current 由会话 / generation / 运行接收资格共同判定
- 快照通过 `sequence` 区分同一修订号上的多次运行
- `summary` 与 `SolveSessionState.latest_diagnostic` 共享同一摘要语义
- 仅 Acyclic 的步骤序列表示顺序执行；其他载荷通过真实最终单元 I/O 和方法证据消费，不伪造步骤
- 步骤内部记录单元执行结果，以及结构化输入流股 `consumed_streams` 和输出流股 `streams`
- `StepSnapshot` 的输入/输出流股应由 solver step 直接物化，UI / workspace consumer 只读消费这份 DTO，不再按 stream id 回填或临时拼装第二套 step 结果
- 诊断信息与数值结果并列保存
- 快照实体由 `WorkspaceState.snapshot_history` 持有，并受 `UserPreferences.snapshot_history_limit` 约束

## 关键事件流

`WorkspaceState.engineering` 管理设备状态；v3 边界见 [工程基础](../topics/engineering-basis-and-cases.md)。

### 参数提交流

1. `rf-ui` 复核字段版本与冲突，生成候选命令。`rf-app` 校验流股输入，按领域规则复核单元规格并同步出口。
2. `rf-app` 的 `commit_input` 跳过相同值。提交时推进修订、记录前后快照、截断重做分支并使旧运行资格失效。
3. `SolveSessionState.observed_revision` 跟进新修订，标记 `DocumentRevisionAdvanced / Dirty`。
4. 写入本身不求解。Active 模式由运行入口消费待处理请求，显式调用方另行运行。

### 撤销/重做流

1. `edit.undo` 或 `edit.redo` 经正式命令入口派发。若需放弃输入，Studio 先确认，事务前复核会话、正式输入与字段版本。
2. `rf-ui` 先拒绝待提交数值会话。`rf-app` 撤销取游标前一条的 `before`，重做取游标处的 `after`。无条目返回空，缺目标快照返回缺失侧和条目修订，均不改变状态。
3. `rf-app` 只复制目标快照，替换流程、推进一次修订后移动游标并使旧运行资格失效，返回借用的命令和新修订。
4. 工作区复制返回所需的命令，标记 `DocumentRevisionAdvanced / Dirty` 并刷新焦点、草稿和运行面板。确认放弃的事务同时发布草稿和历史变更，取消、失败或空操作均保留原输入。

### 自动求解流

当模式为 `Active` 时：

1. 将 `SolveSessionState.observed_revision` 绑定到当前 `FlowsheetDocument.revision`
2. 进入结构校验和自由度检查，`RunStatus = Checking`
3. 若可解，状态进入 `Runnable`，随后进入 `Solving`
4. 生成新的 `SolveSnapshot` 并追加到 `snapshot_history`
5. 依据 `snapshot_history_limit` 裁剪最旧快照
6. 更新 `latest_snapshot`、`latest_diagnostic`，清空 `pending_reason`
7. 更新 `RunStatus`

### 失败转 Hold 流

当求解报错或不收敛时：

1. 记录 `DiagnosticSummary`，并尽可能生成失败快照
2. `latest_diagnostic` 更新到当前 `observed_revision`
3. `RunStatus` 置为 `Error` 或 `Unconverged`
4. `pending_reason` 清空
5. `SimulationMode` 自动切换到 `Hold`

### Hold 恢复流

当用户修正参数后：

1. 文档继续递增修订号
2. `SolveSessionState.observed_revision` 跟进到最新修订号
3. `RunStatus` 进入 `Dirty`
4. `pending_reason = DocumentRevisionAdvanced`
5. 系统不自动继续求解
6. 用户手动切换 `SimulationMode = Active`
7. `pending_reason = ModeActivated`
8. 再次进入检查与求解

## 属性编辑模型

`WorkspaceState.drafts` 集中管理字段草稿，显式提交后才写入 `FlowsheetDocument`。

- 检查器、草稿清单与修复确认共用字段译名。草稿按所属单元区分源温压、闪蒸温压和出口温压。
- 首批数值字段由有效 `Enter` 或“应用”显式提交；失焦、切页和跨对象保留草稿，具体字段策略以 [U2 事件表](../topics/units/input-drafts-and-interactions.md#u2-事件表) 为准
- 写回文档后再决定是否触发结构检查与自动求解
- 物性包和工程组分属于文档输入，空白项目不自动补齐。流股只能从 `Flowsheet.components` 添加组分。空组成定位到添加区或选组分提示，已有组成定位到首个分数字段。定位请求当次处理，避免添加后抢焦点。
- 流股 T/P/F 和组成分数通过草稿提交。Feed 组成为空会阻止运行。已归一但缺少包要求的组分时，可在 Feed 步骤失败。结构化组成目标用于[定位原流股](../topics/runtime-messages/diagnostic-workbench-and-navigation.md#组成错误的定位)。下游 `solver.step.stream_input` 仍携带流股与入口目标。
- Feed 提交源温压，Flash Drum 提交闪蒸温压，Heater / Cooler 提交出口温压，Mixer、Valve 提交出口压力。`SetUnitParameter` 同步出口模板。Mixer / Heater / Cooler / Valve 出口压力不高于入口。缺显式参数时，同值也须正式提交。
- 数值会话持有原文、单位与全精度候选。SI 提交结束目标会话并重验其余字段。基线变化时，按[输入重验规则](../topics/units/input-drafts-and-interactions.md#提交与重验事务)结束仅获焦的空会话，保留实际编辑及本地历史。`NumericFieldIssue::Rejected` 保留 `NumericEditError`，shell 本地化说明并保留领域诊断，不反解析字符串。
- 流程运行、自动重算和独立物料衡算按 `InspectorDraftState::pending_count()` 判断未提交输入。字段校验失败本身不代表存在草稿。
- `PendingInspectorDrafts` 保留当前页并提示草稿位置。若 `FlowResultView::Failed` 仍有效，面板保留原诊断与恢复动作。同步运行仅在 `Completed` 且 `applied` 时按结果切换标签。
- 继承值可应用，提供 `commit_command_id`，未编辑不计作草稿；参数摘要消费数值投影的 `pending` 与类型化问题，不以可应用状态或旧 `is_dirty` 代替
- Unit Inspector 携带量、输入 / 显示单位及约束，提交保持 SI；无效草稿不写文档/历史/模板。已入文档的无效参数由 `solver.step.parameter` 等诊断暴露，并携带 unit / port / stream context
- 运行前 readiness 只读已提交输入，不补默认值。未就绪时 shell 显示“模型输入未完成”并聚焦对应 stream / unit。缺物性包、缓存缺失或多包歧义由 run package resolution 和 Run Panel 诊断

采用这个方案的原因：

- 避免用户输入 `100` 时触发 `1 -> 10 -> 100` 三次无意义求解
- 比整页“大草稿后统一应用”更接近工程软件的即时反馈体验
- 能天然接入命令历史，而不是让半成品输入污染撤回栈

当前约定：

- 草稿态不进入命令历史
- 只有成功提交到文档的变更才形成命令
- 只有影响方程系统的提交才触发求解相关检查

### 物性到流程图建模 readiness

普通空白项目的第一条主路径是 `新建项目 -> 物性 -> 选择物性包 / 项目组分 -> 流程图建模`。这层 readiness 只判断用户是否已经完成项目级建模前置输入：

- 当前 `workspace_document` 已选择 property package。
- 当前 `workspace_document` 已选择至少一个 project component。

`StudioGuiWindowPropertyPageModel` 负责从当前 `workspace_document.property_package_choices`、`project_component_choices`、已选 package 和已选 components 派生 `flowsheet_modeling_enabled`、status label 和 detail。独立 `物性` 页摘要、`window.property_context_toolbar` 的 `Modeling` 分组、顶部 `流程图` 导航和 Home 当前工作区 tile 返回入口都必须消费这同一份 DTO 状态。

这层 readiness 只决定是否允许用户从 Property 主路径进入 Flowsheet authoring，不替代正式运行命令的 package resolution、求解前建模输入检查、结构连接诊断或求解阶段失败诊断。进入 Workbench 后，左侧 `项目` 面板可以扫读 package / components，但不应复制另一套项目级物性状态。

### 运行前 readiness

工具栏、运行面板、快捷键、命令面板与宿主按已应用计划检查输入。F5 与 Shift+F5 在同次分派内按命令、会话、输入和计划资格复用通过的检查。正式分派仍核对草稿。

当前检查范围：

- 至少存在一个 unit。
- 项目必须至少选择一组 project components；stream composition 中引用的 component 必须已经进入项目组分列表。
- Feed 有效温压须为有限正值，单元显式值优先。流股组成须有效且归一。流量约束按[已应用计划](../reference/units-and-conventions.md#studio-运行前必填输入)区分，固定温压分块允许单股零流量。
- Heater、Cooler、Flash Drum 提交出口温压，Mixer、Valve 提交出口压力，Splitter 提交 A 出口分流比例。单相显热计划中 Heater、Cooler 和 Mixer 可继承压力，指定热负荷时由求解确定出口温度。物料 EO 可释放一个分流比例。

固定温压分块的[就绪提示](../topics/modeling/recycle-project-and-consumers.md#qs1-c05gui-局部交互方案)按工程输入和已应用计划复用装配检查。操作提示会核对草稿，运行仍使用已应用计划。回流初值从本次运行记录读取。

- 物性包选择、缓存或授权问题由运行入口处理。
- 端口、引用、回路及绑定错误沿用装配诊断。
- 作者清单仅作导航。
- 不自动归一组成或填入单元参数。旧工程的求解兼容逻辑不改变 Studio 对已提交输入的要求。

## 求解模式与运行状态

求解控制当前明确采用“模式”和“状态”分离建模。

建议的最小模型：

- `SimulationMode`
  - `Active`
  - `Hold`
- `RunStatus`
  - `Idle`
  - `Dirty`
  - `Checking`
  - `Runnable`
  - `Solving`
  - `Converged`
  - `UnderSpecified`
  - `OverSpecified`
  - `Unconverged`
  - `Error`

这两个对象的职责必须分开：

- `SimulationMode` 表示系统当前采用何种运行策略
- `RunStatus` 表示最近一次检查/求解后的真实状态

`SolvePendingReason` 的职责再补一条：

- `SolvePendingReason` 只解释当前修订号为什么还有待办求解，不取代 `RunStatus`

当前行为约定：

1. 当系统处于 `Active` 时，提交影响模型的参数后先做结构检查和自由度检查
2. 若检查通过，则自动进入求解
3. 若求解报错或不收敛，则 `RunStatus` 更新为 `Error` 或 `Unconverged`
4. 同时系统自动切换到 `Hold`
5. 用户修改参数后，`observed_revision` 跟进到最新文档修订号，状态进入 `Dirty`
6. 用户手动切回 `Active` 后，再继续检查和求解

这样做的目的，是保留 HYSYS 式交互体验，同时避免把失败状态和运行模式混在一起。

## 当前已落地的求解桥接

`apps/radishflow-studio` 自 2026-04-02 的最小桥接逐步接通后台拥有者和多策略正式计划；当前范围及验证见所属专题。

当前入口按职责分为 `StudioAppFacade` 运行 / 模式控制、`workspace_control` 与 `RunPanelIntent` 命令适配、`WorkspaceSolveService` 请求 / 物性装配及 `solve_workspace_*` 执行。GUI 后台拥有者和兼容同步调用的边界见下文；启动装配由 `run_studio_bootstrap` 承担。

当前桥接行为：

- 以 `AppState.workspace.document` 作为当前求解输入
- `StudioAppFacade` 承接运行；流程入口装配 auth cache，独立设备通过 `execute_equipment_run_action` 只消费工程工作区，不构造虚拟流程缓存。`run_actions` 区分受理、拒绝、启动失败、执行终态和接收，运行身份不序列化
- `StudioAppCommand` 区分 `RunWorkspace`、`ResumeWorkspace` 和 `SetWorkspaceSimulationMode`，`workspace_control` 将其适配为 `WorkspaceControlAction`
- `WorkspaceRunCommand` 承接触发类型与 package 选择；Automatic 命中 `HoldMode` / `NoPendingRequest` 时先 skip，再决定是否解析 package，避免无运行意图时多包解析失败
- 默认包选择当前采取保守策略：无 entitlement 时仅在本地缓存中唯一包可选时自动选中；有 entitlement 时仅在“本地缓存 ∩ entitlement manifests”唯一时自动选中，多包场景必须显式指定 package
- `WorkspaceSolveService` 生成默认 `snapshot_id` / `sequence`；应用层以 `Manual / Automatic`、`SimulationMode` 和 `pending_reason` 门控运行
- `ResumeWorkspace` 先检查草稿、已应用计划、物性包和建模输入。桌面后台确认运行名额可用，并在恢复将启动计算时检查当前授权，通过后才切到 `Active`。拒绝时保留 `Hold` 与原待处理原因，运行面板显示具体原因。要求手动运行的方法可以恢复模式，按 F5 提交时再检查启动授权
- `rf-property-package` 装载已选包，`prepare_local_context` 冻结服务。`rf-solver::execution::execute_flow` 分派捕获的计划并返回类型化结果。后台与同步准备失败的处理见 [AF3 契约](../topics/runtime-messages/run-control-and-watch-conditions.md#af3b-已实现契约2026-10-24)。
- 完成先经输入 / 计划资格及载荷检查，再把成功结果映射为对应 `FlowResultRecord` 并 `store_snapshot`；失败沿既有诊断 / 日志路径处理，迟到结果不得发布。`SolveSnapshot` 仅指无回路载荷，详见[结果参考](../reference/solve-snapshot-results.md)
- Automatic 的上述 skip 也写入 `AppLogFeed`；运行回执 `StudioWorkspaceRunDispatch` 提供模式、pending、最新快照和日志摘要，`StudioWorkspaceModeDispatch` 独立承接模式切换
- `main.rs` 经 `run_studio_bootstrap` / `StudioBootstrapTrigger` 进入应用；`run_panel_driver` 消费 `RunPanelWidgetModel + WorkspaceControlState`，后者提供 mode、status、pending、快照摘要与可用动作
- `rf-ui` 拥有运行栏的 state、intent、command / view / presentation / widget 模型；Studio 只派发 widget 事件，不重复判断按钮和 intent。

当前已落地与仍待细化的边界：

- GUI 的 `运行当前流程` / F5 经 command registry 与 Facade 提交给 AF3 后台拥有者；控制模型描述可用性，拥有者负责取消、接收和自动最新输入，兼容调用保留同步返回。
- Studio app-host GUI 动作入口统一为 `StudioAppHostController::dispatch_ui_command(command_id)`。run panel command registry 首批稳定命令为 `run_panel.run_manual`、`run_panel.resume_workspace`、`run_panel.set_hold`、`run_panel.set_active` 与 `run_panel.recover_failure`；菜单、快捷键、命令面板、palette 和 runtime 小型 action button 都应复用这条派发链。
- Canvas 编辑复用命令入口。移动只写 sidecar，连接与删除进入工程历史。放弃草稿经 `StudioConfirmedInputAction` 与 `InputEditCheckpoint` 重验，事务成功才发布。删除保留范围外草稿。诊断修复还用 `FlowResultGuard` 核对原失败运行，旧确认保留草稿。公开变量写入沿用原门禁。 [离开保护](../topics/units/input-drafts-and-interactions.md#i4-统一离开确认与失败保护)
- 结果审阅、错误定位和诊断目标都必须复用 `StudioGuiWindowDiagnosticTargetActionModel`、`inspector.focus_stream:*`、`inspector.focus_unit:*` 或既有 focus action。`selected_stream / comparison_stream / selected_unit` 只是 shell-local selector state，不缓存第二份结果；comparison 复位不代表结果语义变化。
- `StudioGuiCommandRegistry` 从 Current `FlowResultRecord` 派生 `Results` command section；result stream / unit navigation 只暴露为正式 focus command。顶部 `流程结果` 工具栏只扫读结果入口和状态，不承担所有对象定位按钮。
- shell 输出重验当前快照，落盘复用 staged write；运行 / 恢复反馈按正式 dispatch 和 applied target 同步面板与画布，见 [结果与恢复专题](../topics/results-review-diagnostics.md)。
- Module Settings、Module Results、case-level `review_summary` 和 `stale_solve_snapshot` 的边界见本文上方 `Studio Shell UI 规范化边界` 与 `docs/reference/solve-snapshot-results.md`。它们都服务当前 revision 的结果审阅和轻量导出，不成为第二套结果缓存或报表模型。
- 失败详情从 `latest_diagnostic` 读取诊断码、修订、严重度、数量与目标。显热回流另从本次失败记录读取阶段与最后一次完整评价的残差，初始化失败可无完整评价。运行栏按诊断目标定位或修复，用户主动选择流股后走 `canvas.*selected_stream*` 命令。 [结果与诊断](../reference/solve-snapshot-results.md)
- `StudioAppHostController` 对 `DispatchCanvasInteraction` 不应无条件 `refresh_local_canvas_suggestions()`；local-rules refresh 只应发生在真正改写文档或显式要求重算 suggestion 的路径上，避免破坏 GUI 命令面的连续交互语义。
- `studio_gui_shell` 已通过 shell 级等价回归锁定 run panel、canvas suggestion、layout nudge、选中流股恢复和 disabled gate 在菜单、工具栏、命令面板、Canvas / Inspector 入口之间的共享派发语义；后续提示应停留在 presentation 层，不越过 disabled gate 改状态。
- 数值焦点消费会话历史，其他文本沿用控件历史，非文本走工程历史；菜单 / IME 优先，确认状态阻断工程快捷键，见 [U2](../topics/units/input-drafts-and-interactions.md)。按键使用事件自身修饰键；`Primary` 与物理 `Ctrl` 分开，绑定及标签同源，平台键位和历史证据见 [B1-4](../topics/flowsheet-modeling-and-solve.md#b1-4平台快捷键展示与文档重做)。
- Studio 源码按领域职责组织浅层模块；新增实现并入同域目录，避免继续扩大入口文件。

headless 在 GUI 初始化前处理共享动作与查询，改动限本次请求内存。v15 经共享运行接收显式运行 v4 保存的 M3。 [各协议版本](../reference/headless-cli.md)

Studio 打开工程时启用 `FlowPlanSupport::MixedRecycle`，并向宿主交付同一次解码的工程。M2 只由 Run／F5 提交。 [Studio 接入](../topics/modeling/mixed-partition-execution.md#m2-studio-界面接入评审)

## 结果快照模型

求解结果当前正式规定为独立快照，而不是直接写回文档对象。

建议最小结构：

- `SolveSnapshot`
- `StepSnapshot`
- `UnitExecutionSnapshot`
- `StreamStateSnapshot`
- `DiagnosticSnapshot`

其中：

- `FlowsheetDocument` 表示“用户当前编辑的真相源”
- `FlowResultRecord` 表示某次冻结输入与计划的求解结果；`SolveSnapshot` 是其中的无回路载荷
- `WorkspaceState.snapshot_history` 表示“当前工作区保留的不可变结果窗口”
- `SolveSessionState.latest_snapshot` 只是指向当前结果入口的引用

AF5b 从领域查询投影当前结果与冻结来源，动作 / 输出使用时重验会话及执行身份；设备独立校验工况，历史依据不冒充当前值。见[结果参考](../reference/solve-snapshot-results.md#当前资格来源与动作守卫)。

这种分离有几个直接好处：

- 支持撤回/重做时保留结果快照边界
- 支持未来比较两次求解差异
- 支持按步回放求解过程
- 支持未来的脚本录制与自动化回放
- 避免求解结果污染用户尚在编辑的文档状态

## 按步操作与后续扩展

后续扩展沿正式命令与真实执行证据推进：

- 每次提交形成显式命令
- 每次求解形成独立快照
- 无回路快照保留步骤序列；其他策略保留各自真实块 / 方程证据
- 单元结果保留实际消费与产出流股，不用伪步骤承载迭代或时间

这样后续可以自然扩展：

- undo / redo
- 单步回放
- 操作脚本
- 结果差异比较
- 自动化验证脚本

## 命令与状态变更

建议 UI 侧逐步建立显式命令模型，而不是任由控件直接修改底层对象。

当前建议的动作类别：

- 文档生命周期动作：新建、打开、保存、另存为
- 可撤回文档命令：新增 / 删除 / 重命名单元、连接 / 断开流股、编辑参数
- 运行控制动作：切换 `SimulationMode`、校验、运行、停止、清空结果
- 纯 UI 动作：框选、缩放、平移、面板展开/收起

语义命令提供可测试事务与文档撤销边界，未来自动化复用该边界。

补充约定：

- 只有语义提交后的有效变更才进入命令历史
- 文档生命周期动作和运行控制动作都不进入 `CommandHistory`
- 纯画布浏览行为不进入命令历史
- 纯 UI 布局变化默认不触发求解
- 单元几何移动属于 layout sidecar，不属于工程文档或其撤销历史

## Core 与 UI 的数据边界

App 经稳定结构与服务入口消费底层：`rf-model` 提供对象模型，`rf-store` 负责项目与授权缓存持久化（不存明文 token、不把授权缓存混入单文件 `*.rfproj.json`），`rf-property-package` 装载受检包（`rf-thermo` 不做授权或 IO），`rf-solver` 输出独立 `SolveSnapshot`（默认不持久化 `snapshot_history`），`rf-ui` 持有展示态与 `AuthSessionState / EntitlementState`；由应用编排层桥接，避免 `rf-ui` 与 `rf-store` 直接互相依赖。

## 当前阶段不急着做的 UI 能力

复杂多文档标签、复杂主题、高级自定义快捷键与运行时插件化 UI 仍后置；可折叠工作区与工程表格交互随 [UI 计划](studio-ui-topic-plan.md) 新壳切片评估。

## 维护性与执行边界

流程、设备和 QS0 共用单 worker。切工程保留 `StudioRunOwner`，末窗回收后关闭。无后台会话时同步执行。

固定侧栏按布局宽度渲染。 [VB-D04 补验](../topics/variable-browser/single-value-editing.md#400-px-原生补验2026-11-14)

画布用反向邻接和 ID 有序就绪集合，回路及受阻下游按 ID 追加。拓扑校验归求解层。命令注册表借用 `StudioGuiHost::snapshot` 的 widget，独立查询实时构造。

Shell 借用 `modeling_inputs()`，按窗口状态选窗。单位命令后重读、确认重验。无到期事件跳过 batch，保留重绘和公开空批次。定位命令先解析目标，再核对画布对象和锚点。同步分派复用工作区快照，处理定时器请求后投影窗口。

[命令面板](../devlogs/2026-11/2026-W49.md#2026-12-01-studio-命令面板可见行接入)按视口布局变高行。Shell 在打开期间保存行高和锚点，搜索与分派使用完整候选。

[结果显示](../devlogs/2026-11/2026-W49.md#2026-12-01-studio-结果显示值复用接入)单次投影以 256 槽按量、单位和 SI 位模式复用成功文本。

### 接下来事项

- [x] [离开检查点](app-session-ownership.md#第三批实施边界)由 `rf-ui` 捕获。确认与普通保存沿用工作区原生路径。
- [x] [命令历史容器](app-session-ownership.md#文档命令历史迁移评审)已迁入 `rf-app`，保留原名与缺快照保护。
- [x] [文档历史回放](app-session-ownership.md#文档历史回放)已迁入 `rf-app`。工作区保留草稿保护与界面刷新。
- [x] [普通命令和检查器提交](app-session-ownership.md#文档提交边界)共用修订与历史记录逻辑。
- [x] [输入确认、纯 CLI 和共享文档事务](app-session-ownership.md#下一批应用层迁移评审)已验。
- [x] `rf-app` 负责结果守卫、对象与流股变量查询及规格检查状态。

[AF3](../topics/runtime-messages/requirements-traceability.md#接下来的事项)继续跟踪原生回执与退出证据。[AF1](../topics/project-lifecycle-storage.md#af1-接下来事项2026-10-23)、方法和平台补验各自跟踪。

## 其他待细化事项

- 保存失败恢复、跨平台文件选择与偏好范围见 [项目生命周期专题](../topics/project-lifecycle-storage.md)。
- Inspector 与关注清单进料批量共用 U2 草稿和正式输入事务。设备 `EquipmentAction` 与 GUI 草稿 Apply 共用提交和影响确认，程序写入拒绝相关草稿。
- `AppLogFeed` 脚本导出和真实授权刷新 UI 仍待细化。
- 画布视图与 suggestion 的目标契约见 [Canvas 交互边界](canvas-interaction-contract.md)，当前不扩展复杂 Dock、多文档或运行时插件化 UI。
