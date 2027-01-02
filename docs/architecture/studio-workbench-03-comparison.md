---
maintenance: living
status: partial
statusNote: Tauri 2 为后续桌面优先候选。两端完成合成工程七步与各自校准，保留 egui 和采样工具，未作同条件性能排名。
---

# 工作台 03 第三批 · egui 与 Tauri 2 同工程对照

更新时间：2027-01-02

工程师在 E-101 改完负荷，能否确认 S-04 的变化属于本次计算，并在失败、取消或重开后继续工作？Studio 开发与评审先用这条路径比较两个客户端。

2026-12-28 按[桌面路线](studio-ui-topic-plan.md#桌面设计与原型顺序)结束本阶段性能对比。保留 egui 和两端采样工具。迁移、回流编辑、DS0、D3 与商业授权另审。

## 最小原型实施范围

首版限 macOS 单窗口、免登录离线、四组分无回路 PR76 合成工程。采用 Rust、Tauri 2 与 React + TypeScript。[接入评审](#tauri-2-接入评审)已明确接口和权限。2A 不引入新依赖。

| 顺序 | 实施范围 | 进入下一步的依据 |
| --- | --- | --- |
| 1　共享编辑会话 | 从 Studio 桌面壳移出无回路预检、调度决策、取消与结果接收。复用规格事务与联合撤销 | 关闭默认特性验证改参、撤销、失败修复、两阶段取消和过期回执。egui 用同一逻辑通过离屏回放。核对草稿保护、单位和绑定复核 |
| 2　最小工作台 | 打开样例副本，选包和确认，显示可平移缩放的流程图。只编辑 E-101 负荷和进料温度。提供 W/kW、撤销、暂停、恢复、取消、错误定位和受保护的副本保存 | 完成[七步操作](#同工程操作表)。能查五股物流、组成、闪蒸气液出口和收支。S-04、S-05 均可回图，直接或经详情返回原表 |
| 3　同工程对照 | 两端分别用当前保存件对照 CLI v17，复核诊断、数值、焦点、滚动和任务身份，分别校准采样 | 单列正确性、体验目标和资源调查结果。解释差异，保留未测项。局部通过仅用于决定扩展范围 |

首版保留组字、键盘提交与回焦反例。自由建图、半图续建、批量编辑、完整物性工作区、回流编辑、反算、商业授权与跨平台另验。工程格式、求解方法和 CLI v17 不变。

## 固定输入与结果依据

1. 复用[四组分样例](../reference/headless-cli-v17.md#复跑四组分合成样例)。egui 使用独立临时目录和空白偏好。Tauri 从[首页](../../experiments/radishflow-tauri/README.md#普通窗口)新建示例。共用[无回路工程](../../examples/automation/pr76-v17-synthetic/acyclic.rfproj.json)、[清单](../../examples/automation/pr76-v17-synthetic/full-manifest.json)与[载荷](../../examples/automation/pr76-v17-synthetic/full-payload.json)。记录布局及摘要。失败与取消各用原始副本。离线免登录，保护原件。
2. 初始文档 `doc-pr76-acyclic`，v4，修订 1。按[执行请求](../../examples/automation/pr76-v17-synthetic/execute-acyclic.json)核对工程原始字节 SHA-256，按清单核对规范化载荷指纹。包为 `synthetic-quaternary-v17`，版本 `2026.12.1`。单独记录清单和载荷的原始文件摘要，保留包指纹用于内容对照。
3. 进料 330 K、5 000 000 Pa、10 mol/s。按 `comp-a` 至 `comp-d` 分别为 0.22、0.18、0.25、0.35，按 ID 取值。阀出口和绝热闪蒸压力均为 2 000 000 Pa。E-101 为 `u-heater`，S-02、S-04、S-05 分别为 `s-heated`、`s-vap`、`s-liq`。空白建图测试会生成另一套 ID，须在各自工程内沿端口核对。

| 观察点 | 计划负荷 W | S-02 温度 K | S-04 气相 mol/s | S-05 液相 mol/s |
| --- | ---: | ---: | ---: | ---: |
| 初始、未提交的 40 kW 草稿、撤销后复算、修复后复算 | 35000 | 354.382482 | 4.878461 | 5.121539 |
| 应用 40 kW 后收敛 | 40000 | 357.577817 | 5.071318 | 4.928682 |

上表只供看屏。每个保存点都用该客户端**刚写出的文件**按 [CLI v17](../reference/headless-cli-v17.md#工程身份的复核)先查询、再执行。独立查询应为 `not_run`。记录文档 ID、修订、文件摘要、方法版本、计划、对象与端口、包版本和指纹。前一版同 ID 不同摘要须退出 2，正式执行用本次身份。两端分别与自己的保存件核对，再按相同输入比较，避免把时间戳或布局差异当作数值差异。

成功时按[回放断言](../../apps/radishflow-studio/src/studio_gui_shell/tests/pr76_specs_ui/replay.rs)核对五股物流、各相与组成、焓及四步计算。逐组分偏差 ≤ 1e-10 mol/s，能量残差 ≤ 1e-6 W，缩放残差 ≤ 1e-10。气液出口须逐个相符。CLI 与桌面共用求解内核，此处只核对输入与结果一致性。

## 同工程操作表

两端各自执行整行操作。egui 栏标明已有依据。Tauri 2 栏按下文分项验收。记录每步的任务启动数、已接收结果、所选对象、焦点和可见读数。未实现项单列，不能计为通过。

| 步骤与操作 | egui 基线 | Tauri 2 对照要求 |
| --- | --- | --- |
| 01 打开工程，选择物性包，核对组分并确认 | [实窗选包与改参](studio-pr76-editing.md#改参与读数)。未绑定时不运行，确认后取得 35 kW 结果并保存 | 取消选取不换包。确认显示包身份，首次有效计算只启动一次。五股物流均可查 |
| 02 点 E-101 负荷标记，输入 40 kW，详情切 W。非编辑区按 Esc | 草稿显示 40000，焦点回「详细设置」，读数仍标明 35 kW | 切页不提交。用 `1e-` 另验切换失败保留原文和单位。中文输入法确认不应提交 |
| 03 只改负荷，回车应用，收敛后保存 | 原结果当次撤下，文档修订可不变，计划已变化。自动启动一次，五股恢复 | 不沿用 35 kW。设备卡按 S-01、S-02 显示，关注区按 S-04、S-05 显示。「查看结果」不启动求解 |
| 04 在摩尔组成表滚动后选择和复制 S-04，点位号或双击数据行回图 | [实窗往返](studio-pr76-editing.md#回图与原表位置)。选择复制不跳页，回图聚焦 `s-vap` | 一次直接「返回原表」，一次按 Enter 打开详情再返回。底表与展开页均恢复原行、页签、展开程度、焦点和横纵滚动。S-05 再验，改选 `u-flash` 后旧入口消失 |
| 05 暂停，在文本框外撤销，试用旧位号，再恢复并保存 | [实窗失效与恢复](studio-pr76-editing.md#失效与恢复)。暂停保留现值，撤销后五行仍在、读数清空，恢复后回到首组值 | 失效行不可回图，旧返回目标失效。撤销到相同输入也不得复用旧结果。另验自动模式下改参和撤销各只启动一次 |
| 06 进料改为 299 K，应用并复算，失败后保存。查看问题，改回 330 K，仅应用，再恢复自动并保存 | [离屏失败保存件与子进程](studio-pr76-editing.md#失败保存件与-cli-v17-复算)。CLI 退出 4，Cp 越界，无流股结果 | 核对错误码和原消息，定位进料温度、出口流股和 `comp-d`。保存不清诊断，修复后停在待计算，恢复只算一次，复算与初始结果一致 |
| 07 从 35 改为 39 kW，在求解中取消。回收前依次应用 30、40 kW，再显式恢复 | [受控离屏取消](studio-pr76-editing.md#工作台-03-运行中取消与只读隔离)。撤权后旧读数清空，回收前不能恢复 | 分开验证求解中和接收前复核中取消。放行迟到成功、失败或包错误，均不发布、不解绑。只启动最新 40 kW 一次，旧取消动作不影响新任务 |

07 用检查点固定顺序，另验同路径重开拒收旧回执、只读页不能恢复编辑区。原生计时不加等待。四台设备过快则记未命中，改用下文大工程。最终收敛不能证明中途已撤权。

完整原型另从空白建图，按[半图续建](studio-pr76-editing.md#工作台-03-半图续建与首次计算)中途保存，重开并补齐规格。对 01、03、05 的保存件用新会话重开，核对布局、端口、绑定、正式输入和空撤销历史。重开先查阅，显式恢复才复算。外部改写、布局补写、缺包与重绑沿用[保存与重开回归](studio-pr76-editing.md#工作台-03-第二批-02-暂存与重开)及[缺参修复](studio-pr76-editing.md#工作台-03-失败修复与显式恢复)。商业状态如需演示，须标明模拟。

## 职责审计

沿[同一工程的运行职责](app-session-ownership.md#同一工程的运行职责)核对现有代码。两个入口共用 Rust 规则，避免各自维护一份可写工程。

| 操作 | 现有实现 | 对照时保留的职责 |
| --- | --- | --- |
| 打开和保存 | [工程读取](../../apps/radishflow-studio/src/document_lifecycle_driver/pr76_edit.rs)检查 v4 可编辑性，宿主管理目标、覆盖确认、布局和偏好 | 宿主授权并选文件，Rust 检查原文、当前会话与目标。取消、文件外改、窗口关闭各有返回路径。视图不能自行读写工程 |
| 选包和绑定 | [本地校验](../../apps/radishflow-studio/src/pr76_review.rs)读取普通文件，[编辑区绑定](../../apps/radishflow-studio/src/pr76_edit_session/binding.rs)区分每次确认 | 宿主管理候选与确认。运行前和接收前复核内容。撤销绑定再选同路径同指纹，旧任务仍失效 |
| 编辑和撤销 | [rf-ui 规格事务](../../crates/rf-ui/src/state/pr76_edit.rs)检查离开检查点、待处理编辑和联合历史。单改负荷推进计划代次 | 视图保留输入法组字和焦点。[Rust 草稿](#规格草稿与提交保护)保留输入原文和精确 SI 值，复查目标与冲突、转换单位并提交。只接受已应用输入，不能从上次保存文件重建当前计划 |
| 运行和接收 | [Studio 编辑会话](../../apps/radishflow-studio/src/pr76_edit_session/mod.rs)冻结文档、计划与绑定，调用[共享执行](../../apps/radishflow-studio/src/solver_bridge/pr76.rs)。[rf-app](../../crates/rf-app/src/flow_run.rs)按票据接收一次 | 宿主启动并回收线程，编辑会话负责撤权、通知停止和包复核。Rust 按会话、输入、计划、撤权状态及本次运行决定能否发布。只读会话独立，前端不能按到达顺序覆盖结果 |
| 呈现和导航 | [表格与返回规则](studio-workbench-03-audit.md#07-表格选择回图与返回原处)按已接收结果和流股 ID 定位 | 前端持有视口、临时选区、滚动和键盘焦点。会话、结果或对象失效即清返回目标。平移、悬停、复制和返回不启动计算 |

### 共享编辑会话的边界

- `rf-model` 保留对象模型，`rf-app` 保留文档事务和一次性接收，`rf-ui` 复用单位、规格和计划历史。Studio 共享 Rust 层协调工作区、绑定、预检和任务。从已应用输入冻结快照，CLI v17 只复算磁盘保存件。
- Tauri 宿主管理选取文件、授权、窗口生命周期及通信。按会话里的编辑权限和草稿产生时的检查点验证提交。收到迟到命令时不能用当前检查点代替原件。单位切换必须保留未完成的输入和原始精度，视图不能只传解析后的浮点值。
- 结果身份由 Rust 在接收成功后确定。仅改计划可以不改文档修订，解绑再确认也可以不改包指纹。撤销到同值、换工程或重算后，旧回图目标和旧取消请求均不得命中新任务。绘制帧号、线程编号、文件名都不能代替结果身份。
- 取消先撤权，再通知停止。求解与接收前复核使用同一次运行身份，退出前保留任务占用。暂停期间可继续应用输入，显式恢复只计算最后一次。取消期间迟到的成功、失败与包错误均不能改变当前工程。

### 第一阶段进度

2026-12-27，已将[共享编辑会话](studio-pr76-editing.md#共享编辑会话)接入 egui。关闭默认特性可独立检查预检、改参、撤销、失败修复、取消、重绑和结果身份。现有界面继续使用同一工作区和原有规格事务。见[无窗口回归](../../apps/radishflow-studio/src/pr76_edit_session/tests.rs)、[离屏回放](../../apps/radishflow-studio/src/studio_gui_shell/tests/pr76_specs_ui/replay.rs)和[验证记录](../devlogs/2026-12/2026-W52.md#2026-12-27-pr76-共享编辑会话)。

**第一阶段已完成无窗口和 egui 离屏验证。** 02、03、06 已沿同一套规格草稿重放。窗口绘制、输入法组字、焦点、文件对话框和本机记录仍在宿主。接入范围见[评审结论](#tauri-2-接入评审)。两端校准见[采样记录](#接下来的事项)。

### 规格草稿与提交保护

[Drafts](../../apps/radishflow-studio/src/pr76_edit_session/specs/mod.rs) 按设备 ID 持有未应用文本。进料设备和出口共用一份。组分按 ID 补空行，已编辑的组分被移除时保留原文并阻止提交。加热器暂存两种模式的输入，仅当前模式进入正式规格。

1. **编辑与预览。** [字段](../../apps/radishflow-studio/src/pr76_edit_session/specs/field.rs)区分原值、输入单位、显示单位和精确 SI 候选。切换 W／kW 不回读舍入后的字符串。非法后缀或未完成的 `1e-` 不能换单位。预览在临时副本上试用同一事务，不改工程、历史或已接收结果。
2. **提交。** [Submission](../../apps/radishflow-studio/src/pr76_edit_session/specs/submit.rs) 固定设备、草稿版本、原文、整组候选、工作区检查点与本次包确认。执行时复查编辑权限、设备来源和原检查点。回车只允许单改负荷。通用检查器、计划和画布编辑未处理时拒绝整组，其他设备的规格草稿只推迟复算。成功后只清当前组。
3. **过期动作。** 保存或编辑其他设备后，来源兼容的文本可重新展示。先前准备的提交不可沿用。放弃重建、改回同值、计划撤销、同路径重开和同包重新确认都要拒绝旧提交。egui 的应用与还原按钮用 `DraftId` 隔离旧点击，已接收结果仍按 `ResultId` 定位。离开工程时另核对全部待应用组。

见[无窗口提交测试](../../apps/radishflow-studio/src/pr76_edit_session/tests/drafts.rs)、[键盘和旧点击](../../apps/radishflow-studio/src/studio_gui_shell/tests/pr76_specs_ui/interaction.rs)及[本轮验证](../devlogs/2026-12/2026-W52.md#2026-12-27-pr76-规格草稿与提交保护)。

## Tauri 2 接入评审

2026-12-27，确认采用 Rust + Tauri 2 + React + TypeScript 做候选客户端。保留 egui，迁移和平台扩展另审。

- **2A 共享命令与视图。** 在 Studio 库中、不启用默认特性，复用 `AppState` 和 `EditSession`。无窗口验证选包、编辑、保存、任务回收、异常与视图重连。主窗口独占一个可写工作区。
- **2B 单窗口宿主。** 独立原型接入命令、通道、原生文件选择与退出。复核依赖及权限，实测未授权命令拒绝、离线运行、窗口重载和退出。
- **2C 工作台。** React 呈现 SVG 流程图、属性卡、流股表和诊断。[七步](#同工程操作表)保存件用 CLI v17 对照。建图和多平台另验。

### 命令与视图

协议 v1 共 52 项。[invoke](https://v2.tauri.app/develop/calling-rust/) 请求，[Channel](https://v2.tauri.app/develop/calling-frontend/#channels) 回传视图。禁传路径、权限或任意调用。

| 命令 | 参数与返回约束 |
| --- | --- |
| `attach_workbench`、`get_snapshot` | 接入或重载返回新视图与快照。查询只读 |
| `list_cases`、`create_case`、`create_blank_case` | 刷新、按名称建示例或空白 V0。`library.recovery` 为恢复提示或 `null` |
| `place_unit`、`move_unit`、`set_viewport` | 建模凭 `controls.layout` 授权放置、移动或取景 |
| `preview_topology`、`confirm_topology`、`cancel_topology` | 建模凭 `controls.topology` 预演，凭 `previewId` 确认或取消 |
| `open_case`、`close_case` | 凭案例与预检 ID 打开，回库前确认改动 |
| `preview_fork`、`fork_case` | 凭案例与预检 ID 取 `library.fork`，凭 `forkId`、`snapshotId` 和名称复刻 |
| `preview_export`、`choose_export`、`confirm_export` | 凭案例与预检 ID 选版和披露，原生选址后凭一次性 ID [发布](../topics/case-library.md#导出范围与预览) |
| `inspect_delivery`、`dismiss_delivery` | 只读预检不签发导入提议。关闭撤销 `library.delivery` 授权 |
| `inspect_import`、`prepare_import`、`confirm_import` | `inspectionId`、名称及 `another` 确认另建意图。一次性 `confirmationId` 导入独立 V0，换会话暂停 |
| `compare_model_versions` | 按快照 ID、`saved` 或 `current` 比较 |
| `freeze_model_version`、`continue_model_version` | 凭 `versionId` 建版或切换，升级须 `confirmUpgrade` |
| `save_version` | 凭 `saveId` 冻结输入，可填名称与说明。编号与父版本由宿主定 |
| `continue_version` | 凭 `saveId`、`snapshotId` 和 `choice` 切换会话并查阅。无改动 `continue`，否则 `keep` 或 `discard` |
| `open_sample_copy` | 自检用独立样例，未确认包时不运行 |
| `open_saved_copy` | 原生选件，核验后复制到新目录并暂停，确认包后手动恢复 |
| `select_package`、`confirm_package` | 预览内置包。仅样例可直接确认全组分 |
| `confirm_components`、`discard_package` | 按候选与组分 ID 确认。建模可选子集，引用不可移除。仅取消当前候选 |
| `confirm_feed_review`、`resolve_upgrade` | 凭 `controls.basis` 同值复核或确认、取消清单升级 |
| `update_draft`、`switch_unit` | 示例负荷（W／kW）或旧件进料温度 |
| `edit_equipment` | 建模按草稿和设备 ID 改规格，整组应用 |
| `heater_design`、`vapor_design` | 按温度或气量反算，凭动作 ID 采纳 |
| `edit_feed` | 凭草稿、设备、字段编辑、换单位或还原。组成按 ID 定位，整列换单位 |
| `paste_feed` | 按草稿、设备、出口和有序组分 ID 预览 TSV，凭预览 ID 取消或填一行，可撤回 |
| `apply_draft`、`discard_draft` | 凭提交 ID 和意图应用，凭草稿 ID 放弃。凭检查点拒绝迟到动作 |
| `undo`、`redo` | 核对历史和输入。仅建模可重做。文本编辑优先 |
| `pause_auto`、`resume_auto`、`cancel_run` | 暂停、显式恢复或按运行 ID 撤权，建模还查 `controls.preflight` |
| `save_copy`、`resolve_close` | 凭保存身份写副本。退出时选择保存、放弃或返回 |

模板用 `library.history`，建模用 `library.modelHistory`。建版独占保存。采样省略名称、说明与来源。

请求含 `protocolVersion`、`requestId`、`sessionId`、`viewId` 和动作。按身份和序号返回 `accepted`、`rejected` 或 `cancelled`、变更与诊断。异步分报受理和完成。Rust 防重放，保管凭据、检查点、工程、绑定与提交件。

快照含案例、拓扑、输入、[草稿与预检](studio-workbench-03-modeling.md)、包、动作与运行保存状态。按 `resultId` 替换或撤值。诊断保留码、消息与对象 ID，隐去路径。丢弃乱序，缺帧重取。React 管理组字、选区、页签、视口、焦点、滚动及复制。串行确认，组字回车不提交。回图核对会话、结果与流股。

### 文件与退出

1. 仅主窗口本地页，列出 capability、`AppManifest::commands` 和允许命令，禁止跨窗调用、远程页、任意网络、通用文件读写与 Shell。参见 [Capabilities](https://v2.tauri.app/security/capabilities/)、[权限](https://v2.tauri.app/security/permissions/)和 [CSP](https://v2.tauri.app/security/csp/)。
2. [受管案例](../topics/case-library.md#首版落盘与授权)写工作副本。旧样例只写独立副本。包文件只读。限授权普通文件，拒绝链接和覆盖原件。原生选择器选保存件或交付件。取消保留现用包。确认复核组分、候选、工程和文件。通过 [Pr76BasisEdit](../../apps/radishflow-studio/src/flow_actions/pr76_basis.rs) 写入初始样例缺少的声明，再绑定。保存复用[目标保护](../../apps/radishflow-studio/src/document_lifecycle_driver/pr76_edit.rs)，只写正式输入，保留草稿和诊断。不开放路径另存、布局补写、最近文件与偏好持久化。
3. 协调器串行发布。求解与复核共用一次运行，取消先撤权再通知，回收后才释放名额。失败按原身份报告。断开仍回收，另跟踪选件、验包、写盘和迟到回调。
4. 将[关窗](https://docs.rs/tauri/latest/tauri/struct.CloseRequestApi.html)和[退出](https://docs.rs/tauri/latest/tauri/struct.ExitRequestApi.html)汇入同一确认流程。合并重复请求，区分未保存输入与未应用草稿。确认离开后停止接单，撤权并等待回收。写入中等待明确结果。再次核对工程检查点和全部草稿，一致才放行。确认退出后若在等待期间返回，保持暂停。保存失败留在原工程。

### 保存副本重开

普通窗口通过「打开已保存副本…」[原生选择](../../experiments/radishflow-tauri/src-tauri/src/host.rs)应用目录下的 `sample-数字/acyclic.rfproj.json`。[独立导入](../../apps/radishflow-studio/src/pr76_workbench/files/saved.rs)核对三文件、固定工程及物性包。允许负荷、进料温度、可选包声明和保存元数据变化。旧件按当前快照读取，无法追溯关闭期间的改写。初始样例仍校验原文摘要。

页面按 `canOpenSaved` 发起选择，`copyName` 标明工作目录短名。取消、缺包、失败或回调过期均保留原会话。成功才替换工程及选包目录，清空历史、绑定和旧结果。`reviewingSaved` 期间确认包、改参或重连均不启动求解。显式恢复后只算当前输入。[离屏证据](../devlogs/2026-12/2026-W53.md#2026-12-29-tauri-2-保存副本重开)

[macOS 实窗](../devlogs/2026-12/2026-W53.md#2026-12-29-tauri-2-保存副本实窗验收)已验退出重启、取消选择和两次独立导入。40、35 kW 保存件各与导入副本复算一致，旧件未改。

### 原型依赖范围

[独立原型](../../experiments/radishflow-tauri/README.md)分别锁定 npm 与 Cargo 依赖。Tauri 2.13.1、tauri-build 2.8.1、dialog 2.9.0 与关闭默认特性的 Studio 库同进程运行。前端使用 React 19.3.1、TypeScript 6.0.3 与 Vite 8.4.6。精确版本、许可元数据、MPL-2.0 传递依赖和 block 补丁适用性见[依赖记录](../../experiments/radishflow-tauri/README.md#固定版本和许可记录)。根工作区不构建此原型。保留 egui、CLI、根锁文件和打包流程。

### 2A 无窗口实现

[Workbench](../../apps/radishflow-studio/src/pr76_workbench/mod.rs) 在 Studio 库内串行处理请求，与 egui 共用规格事务、物性声明、运行和存储规则。egui 保留原入口。

1. `Workbench::with_library` 授予案例库和旧副本读取范围。自检用 `Workbench::new`，限启动目录。首次连接留空会话与视图。打开、回库、复刻、导入、切版均换会话。重载前 `disconnect` 作废页面、预览和控件身份，保留工程、草稿和任务。
2. [请求](../../apps/radishflow-studio/src/pr76_workbench/protocol.rs)的 `requestId` 是单个视图内递增的正整数十进制字符串。拒绝未知动作、额外字段、重复请求及过期身份。数值草稿原文限 1024 字节。业务拒绝会附诊断。协议或作用域不符时序号为 0，无视图数据。每次重新连接重新计数。
3. [视图](../../apps/radishflow-studio/src/pr76_workbench/view.rs)在连接、打开成功和查询时发 `snapshot`，其余回执发 `changes`。按类型替换变化的区段，空值清除旧内容。负荷改动可能不改变文档修订。只用当前 `resultId` 加流股 ID 回图。[投影](../../apps/radishflow-studio/src/pr76_workbench/projection.rs)保留正式进料、端口、五股物流、相组成、焓、四步执行及收支，不将模板值当成计算结果。
4. 宿主用 `take_picker` 取一次性凭据。内置包走 `finish_picker`，旧保存件走 `finish_saved_picker`，交付件走 `finish_delivery_picker`。文件操作与计算互斥。断连仍须 `poll` 回收[任务](../../apps/radishflow-studio/src/pr76_workbench/worker.rs)。求解和复核共用运行 ID。异步更新可无请求号。
5. [退出](../../apps/radishflow-studio/src/pr76_workbench/lifecycle.rs)用 `request_close` 进入确认，直到 `is_closed` 才可放行。普通保存只写正式输入。存在未应用草稿时，保存并退出要求先返回处理草稿。已确认退出后返回保留暂停，过期打开和选择回调不能重新生效。
6. [副本保护](../../apps/radishflow-studio/src/pr76_workbench/files.rs)限定独占目录中三份普通文件。核对初始工程原文摘要、规范化载荷指纹、包版本及组分。Unix 复核设备号、文件号及硬链接数。其他平台拒绝开启此原型。宿主仍需确保目录独占，边界检查无法隔离并发恶意文件替换。

下例为切换单位的请求。前端分配请求号，从连接和编辑回执取得其余身份。

```json
{
  "protocolVersion": 1,
  "requestId": "6",
  "sessionId": "3",
  "viewId": "2",
  "action": {
    "command": "switch_unit",
    "payload": { "draftId": "7", "unit": "kW" }
  }
}
```

[无窗口回放](../../apps/radishflow-studio/src/pr76_workbench/tests/workflow.rs)从快照和变更重建视图。另见[过期操作](../../apps/radishflow-studio/src/pr76_workbench/tests/workflow/guards.rs)、[退出反例](../../apps/radishflow-studio/src/pr76_workbench/tests/workflow/lifetime.rs)和[验证记录](../devlogs/2026-12/2026-W52.md#2026-12-27-工作台-2a)。

### 2B 单窗口接入

[宿主](../../experiments/radishflow-tauri/src-tauri/src/host.rs)只创建本地 macOS 主窗口。[权限](../../experiments/radishflow-tauri/src-tauri/capabilities/main.json)仅允许 `attach_workbench` 和 `workbench_command`。前者接收页面代号和通道，由 Rust 构造连接动作。后者接收其余动作。前端不接收路径，不能调用文件插件或直接运行求解器。

[协调线程](../../experiments/radishflow-tauri/src-tauri/src/session.rs)独占会话，串行转交请求、选择回调、任务回收和退出。每次加载先断开旧视图，再向新页面提供代号和就绪通知。[前端](../../experiments/radishflow-tauri/src/connection.ts)兼容两种加载顺序。消息缺失时隐藏旧读数，只接受本视图重取的快照。连接或命令等待回执超过 8 秒时隐藏原视图并提示重连。原生关窗和菜单退出均先阻止默认动作，等待共享会话确认、任务回收和写盘结束。通信超时不会放行退出。

[前端](../../experiments/radishflow-tauri/src/main.tsx)在[内置选包](../topics/property/component-catalog-and-selection.md#工作台-03-内置合成包)后核对四组分合成样例。真实物性另验。

[本机自检](../devlogs/2026-12/2026-W52.md#2026-12-27-工作台-2b)已验证真实 IPC、权限拒绝、选包后确认、求解、保存、重载和关窗。两类窗口共用内置包，自检退出释放副本。[普通窗口验收](../devlogs/2026-12/2026-W52.md#2026-12-27-工作台-2b-普通窗口)曾验原生选包、取消和错选。macOS 的默认 Quit 曾直接退出，现将应用菜单和 ⌘Q 转交 Tauri 的退出请求。复验重复请求、返回与保存并退出。此结论仅覆盖应用菜单、⌘Q 与关窗，未覆盖 Dock 与系统注销。

### 2C 规格编辑

切换设备保留草稿，图表仍显示已应用结果。框内保留文本快捷键，框外 Esc 逐层关闭并回图，⌘Z 请求工程撤销。

[页面](../../experiments/radishflow-tauri/src/connection.ts)按回执逐格发送，合并同格连续待发原文。组字不提交。仅单改负荷可按回车，核对原文后用新凭据提交，拒绝、改写、关闭或断线不补交。

本机案例的 [F-101 与 S-01](../devlogs/2026-12/workbench-03-feed.md)共用温度、绝压、总摩尔流量和摩尔组成草稿。回车移焦，Esc 还原本格，点「应用规格」整组提交。[组成粘贴](../devlogs/2026-12/workbench-03-paste.md)在 Rust 端整批核验，填入草稿不启动计算。旧件仅改进料温度。

[普通窗口与 CLI v17 对照](../devlogs/2026-12/2026-W52.md#2026-12-27-工作台-2c-规格编辑)覆盖 01、02、03、05、06 的部分操作。已验草稿、应用、暂停撤销、诊断定位、修复后显式恢复和五份实际保存件。未计每步启动数。E-101 卡按直连端口显示 S-01、S-02，关注区显示 S-04、S-05。五股见流股表。

### 2C 流股表与回图

[流股表](../../experiments/radishflow-tauri/src/StreamTable.tsx)按工程位号排列五行，按流股 ID 取已接收的温度、压力、流量与摩尔焓。摩尔组成按组分 ID 读总体分率，求和后再格式化为 mol%，缺项时合计留空标记。展开页附单元能量收支，归一化残差无量纲。[流股详情](../../experiments/radishflow-tauri/src/StreamPanel.tsx)分别列总体、液相与气相，缺相或缺焓显示「—」。

按[操作表 04](#同工程操作表)，单击选行，拖选片段或复制整格。点位号、定位、双击行或按 Enter 回到[流程图](../../experiments/radishflow-tauri/src/ProcessDiagram.tsx)。反选连线露出表行，点产品直接开详情。回图可直接返回或经详情返回，改选即放弃原位置。

[导航状态](../../experiments/radishflow-tauri/src/streamNavigation.ts)核对会话、视图、文档、结果及流股 ID。恢复页签、展开度和三处滚动。位号入口回位号，数据格按字段或组分 ID [返回原格](../devlogs/2026-12/workbench-03-grid.md)。删列不借用相邻列。草稿和暂停保留读数，撤值后留行、禁用入口并清选择、详情和返回位置。浏览复制不发宿主命令。

[验收记录](../devlogs/2026-12/2026-W52.md#2026-12-27-工作台-2c-流股表与回图)区分普通实窗、离屏回放和[状态测试](../../experiments/radishflow-tauri/scripts/streams.test.mjs)。

### 2C 任务取消与迟到回执

第 07 步使用既有的 `cancel_run`。求解与接收前复核共用一个运行 ID。[取消按钮](../../experiments/radishflow-tauri/src/WorkbenchBars.tsx)绑定视图、会话与运行，切换到新任务时替换按钮。取消先撤销本次接收资格，自动计算转为暂停。回收期间可继续应用规格，不能保存或恢复。回收后由用户显式恢复，只计算最新输入。

[线程回收](../../apps/radishflow-studio/src/pr76_workbench/worker.rs)先核对接收资格，再释放占用。[取消回归](../../apps/radishflow-studio/src/pr76_workbench/tests/workflow/cancelled.rs)在后台已完成、宿主尚未取回时撤权。迟到的成功、Cp 越界、载荷损坏与文件缺失都不能发布结果、改写诊断或解除绑定。已撤权的线程异常记录到宿主日志，按取消回收，不打断后续调度或已确认的关闭。当前任务的异常仍报告失败。

[页面连接](../../experiments/radishflow-tauri/src/connection.ts)按请求匹配通信错误。序号为零且无数据的过期拒绝不推进视图序号。旧请求不能解除新请求的等待或断开已恢复的连接。缺帧后隐藏旧读数，完整快照恢复失败时提示重连。

[macOS 受控实窗](../devlogs/2026-12/2026-W52.md#2026-12-27-工作台-2c-任务取消与迟到回执)分别在求解、复核阶段取消 39 kW。回收前应用 30 和 40 kW，恢复后仅启动一次 40 kW。调试宿主控制回收顺序，未测自然取消时延。

### 2C 流程图视口与中文组字

[流程图视口](../../experiments/radishflow-tauri/src/DiagramViewport.tsx)用会话、视图和工程身份限定生命周期。展开表格时保留中心与倍率，新会话复位，重算只影响结果及其选择。回图或键盘聚焦时按设备或流股标记的实际边界平移，优先露出读数。返回位置仍由流股表保存。

[坐标换算](../../experiments/radishflow-tauri/src/diagramView.ts)按实际倍率换算位移。100% 时一个绘图单位等于一个 CSS 像素。适配全图按避开浮层后的可见区居中。手动缩放下限取 50% 与适配倍率中的较小值，上限 300%。滚轮围绕指针，按钮和键盘围绕可见区中心。空白拖动、空格拖动、中键、方向键和横滚只改本地视口。释放、取消或失焦时结束指针捕获。

[输入法预编辑](../../experiments/radishflow-tauri/src/draftComposition.ts)随当前规格字段存在。开始组字时撤销[队列](../../experiments/radishflow-tauri/src/connection.ts)里尚未提交的回车，保留之前的草稿输入。组字期间不校验中间串，禁止切单位、放弃或应用。组字结束后合并本次输入事件，以按键释放或当前事件轮次结束为界，只把确认文本交给 Rust 更新草稿。Esc 取消或未确认就失焦，丢弃预编辑。关闭、切换字段或卸载时清理延迟处理。

[普通实窗和离屏证据](../devlogs/2026-12/2026-W52.md#2026-12-27-工作台-2c-流程图视口与中文组字)覆盖 02 的有效数值选词反例、04 的放大后定位与返回。系统简体拼音下第一次回车确认 `4e4 W`，第二次独立回车才应用 40 kW。初次定向鼠标事件未观察到位移。改用 macOS 前台指针，在普通窗口和窄窗都验到按拖动量平移、滚轮缩放及适配复位，另验反向缩放和横滚。

### 2C 双端七步对照

在 macOS 上以相同的[固定输入](#固定输入与结果依据)对照 egui 与 Tauri 2。01–06 分别在两端普通窗口操作独立副本。复制内容、运行次数、迟到回执及第 07 步由受控测试核对。[实窗记录](../devlogs/2026-12/2026-W52.md#2026-12-27-工作台-2c-双端七步对照)保留工程身份、实测读数、偏差和复验条件。

| 步骤 | 共同结果 | 操作差异和验证范围 |
| --- | --- | --- |
| 01 选包 | 确认前无结果，确认后第一次计算得到 35 kW 基线 | egui 打开工程，在物性页校验文件和组分。Tauri 在样例副本内选包，取消后可重选 |
| 02 草稿 | 40 kW 切换到 W 得到 40000，退出详情回焦，仍显示已应用的 35 kW | Tauri 另验 `1e-` 切换被拒，原文、单位均保留。系统组字沿用[前次实窗](#2c-流程图视口与中文组字) |
| 03 应用 | 回车一次，计划改为 40000 W，S-02 与两股产品均更新。查看结果不重算 | egui 设备卡显示进出口，Tauri 规格区列五股，按 ID 核对 S-01 和 S-02，图上分列两股产品 |
| 04 回图 | 选中组成值留在表内，S-04、S-05 可回图并返回原行，换设备后旧入口失效 | egui 用离屏事件检查复制。Tauri 在 WebView 截取复制内容，底表与展开页均验直接返回和经详情返回。未读写系统剪贴板 |
| 05 撤销 | 暂停保留 40 kW 读数，撤销后五行清空且不能回图，显式恢复才重算 35 kW | [egui 离屏](../../apps/radishflow-studio/src/studio_gui_shell/tests/pr76_specs_ui/card_workflow.rs)与 [Tauri 自检](../../experiments/radishflow-tauri/scripts/native-smoke-workflow.js)另验自动改参和撤销各启动一次 |
| 06 修复 | 299 K 触发 `thermo.pr76.temperature_outside_cp_domain`，无可用流股，保存不清诊断。定位到进料温度，改回 330 K 后等待显式恢复 | 核对 `u-feed`、`s-feed` 与 `comp-d`。两份失败保存件复算均退出 4，两份修复件均恢复初值 |
| 07 取消 | 39 kW 取消后继续应用 30、40 kW。回收前不能恢复，旧结果不发布，显式恢复仅算最新 40 kW 一次 | [egui 受控离屏](../../apps/radishflow-studio/src/studio_gui_shell/pr76_auto/tests/ui/cancellation.rs)与 [Tauri 两阶段实窗](#2c-任务取消与迟到回执)控制不同检查点。未测自然命中率和时延 |

窄窗里，S-05 位号只露出一部分时，辅助功能触发返回会让 WebKit 在聚焦后再次滚动。[流股表](../../experiments/radishflow-tauri/src/StreamTable.tsx)恢复原位置后只在下一帧复查一次。仅原格仍获焦且表内无新输入时校正。普通窗口复验鼠标与辅助功能返回，另用自检覆盖紧接着滚轮输入的情况。

用[复算脚本](../../experiments/radishflow-tauri/README.md#双端保存件复算)核对的五对保存件，其计划、包信息、完整计算结果或失败诊断逐对一致。覆盖范围限合成无回路工程和共享内核。完整建图重开、跨平台与迁移评审另列。

## 采样与候选预算

保留现有校准证据和两端默认关闭的采样工具。**未做同条件双端配对，性能预算仅供调查，不设为 CI 或功能开发门禁。**

### egui 最小采样

2026-12-28 在 [egui 宿主](../../apps/radishflow-studio/src/studio_gui_shell/pr76_auto/sampling.rs)接入可选采样。默认关闭。实窗获准后，仅对该进程设置 `RADISHFLOW_PR76_TRACE` 为独立临时目录下尚不存在的绝对文件路径，工程副本、偏好和物性包记录另行隔离。路径无效或文件已存在时报告错误并关闭采样。不开启时不建文件。CLI、Tauri 和求解器不接入此开关。

记录使用同一单调时钟，`ns` 从采样初始化起算。内存最多保留 32 768 条，正常退出时写入 JSON Lines，不保存输入原文、工程路径和物性数值。缺少末行 `end`、记录数与 `records` 不符、`dropped` 非零或 `in_flight` 为真时，标记该轮不完整并保留原因。

| 事件 | 如何核对 |
| --- | --- |
| `input`、`applied` | `batch` 标记输入批次，`pass` 为该批内的绘制遍次。输入标志只表示收到对应事件。原生起点取宿主收到批次的时刻，离屏回退到首遍开始，见 `native_hook`。`applied` 只记改变正式输入的规格提交 |
| `dispatch`、`joined` | `run` 是按本次窗口内的 `FlowRunId` 分配的序号。`solve` 和 `verify` 共用一次运行。分别取 `joined` 的 `start_ns`、`end_ns` 计算任务耗时，包含各自的包读取。回收等待取 `ns − end_ns`。启动失败和线程异常单列 |
| `accepted`、`invalidated`、`output` | 以接收后的 `ResultId` 核对[底部摘要](../../apps/radishflow-studio/src/studio_gui_shell/pr76_auto/panel.rs)绘制所用结果。每批仅保留最终遍的输出。两股完整占位为 `placeholders`，两股读数为 `readings` 并附所属 `run`。缺项或裁剪为 `unobserved`，不能据此认定旧值已撤下 |
| 取消与失败 | 对照 `cancel_requested`、`revoked`、`joined`、`rejected`、`resumed`。当前任务失败记 `failed`。输出的 `primary` 只记录主按钮的取消中和恢复启用状态，未观测为 `null`。任务结束不代表捕获了求解器停止检查点 |

[离屏复跑](../../apps/radishflow-studio/src/studio_gui_shell/tests/pr76_specs_ui/sampling.rs)在 1280 × 800 下对照无障碍树和最终绘制文字。35 → 40 kW 回车所在批次只保留一份输出，旧值撤下。接收新结果后，后续输出才同时出现两股新读数。[两阶段取消和重开](../../apps/radishflow-studio/src/studio_gui_shell/pr76_auto/tests/ui/sampling.rs)及[求解中撤权](../../apps/radishflow-studio/src/studio_gui_shell/pr76_auto/tests/ui/cancellation.rs)验证迟到回执不能发布，恢复只算最新输入。离屏回归不提供屏幕呈现时间。

### Tauri 2 最小采样

[独立原型](../../experiments/radishflow-tauri/README.md#可选性能采样)默认关闭采样。仅显式设置 `RADISHFLOW_TAURI_TRACE` 且成功新建文件时，在现有握手中通知页面。仍只有两个宿主命令，业务回执仍走原 Channel。采样不保存输入原文、路径、诊断文字、读数或消息正文。

| 观察位置 | 同一时钟内的核对方法 |
| --- | --- |
| [页面](../../experiments/radishflow-tauri/src/sampling.ts) | `us` 来自 `performance.now()`，换算成微秒。按 `input` 串起回车、等待草稿、被后续编辑或组字取代、实际调用，也记录撤销、取消与恢复。`invoke.bytes` 另编码调用参数 JSON 的 UTF-8 字节。`invoke_ok` 只表示命令确认，允许晚于业务回执 |
| [宿主会话](../../experiments/radishflow-tauri/src-tauri/src/sampling/mod.rs) | `ns` 从宿主采样初始化算起。请求取 `queued_ns` 至出队，回执取发送前至 `returned_ns`，区分即时答复和 `poll` 交回。按页面、视图、会话和请求归集，后续空请求号沿视图序号、运行和结果标识核对。撤权后至回收保留原运行关联，终态用 `previous_run` 回查。恢复资格取 `can_resume` |
| [Channel](../../experiments/radishflow-tauri/src-tauri/src/sampling/wire.rs) | 只读目标通道已序列化的 JSON 正文。按通道、索引和回执序号核对发送与 `arrival`，另记采纳、忽略、拒绝和补快照。`direct` 按锁定版 Tauri 2.13.1 的单条小于 8,192 B 规则推断。命令确认仅计次数，未测桥接封装、内部取数与重试字节 |
| React 提交 | 在流程图核对 `s-vap` 和 `s-liq` 两股文本。两股均占位记 `commit_placeholders`，均匹配当前结果的四位小数记 `commit_readings`。节点缺失、读数不符、断连或关闭确认记 `commit_unobserved`。DOM 提交不能证明无遮挡或已呈现 |

[退出汇总](../../experiments/radishflow-tauri/src-tauri/src/sampling/output.rs)在工作台回收后读取页面，等候迟到确认或回执的总预算为 1 秒。宿主与页面分别限 8,192 和 4,096 条，页面回传限 2 MiB。JSON Lines 先写宿主再写页面，禁止跨时钟相减。核对末行 `end`、两端条数和 `complete`。重载、断连、缺行、错配、丢弃、仍在途或缺少末行均作不完整处理。完整性只覆盖采集链路，仍须逐步核对结果和缺测项。采样器不记录工作线程内部起止、求解检查点或实际呈现。另用目标窗口的完整帧核对读数，不能用轮询时间代替任务结束。

### 接下来的事项

- [x] **egui。** [首轮实窗](../devlogs/2026-12/2026-W53.md#2026-12-28-egui-实窗校准)核对撤值、首绘、呈现、取消和内存。[固定 60 Hz 复测](../devlogs/2026-12/2026-W53.md#2026-12-28-egui-固定刷新率复测)共 30 对，差值随开关次序变号，未确定固定开销。
- [x] **Tauri 2。** [离屏回放](../devlogs/2026-12/2026-W53.md#2026-12-28-tauri-2-采样离屏回归)覆盖消息、读数和两阶段取消。[首轮实窗](../devlogs/2026-12/2026-W53.md#2026-12-28-tauri-2-实窗校准)核对 45 次调用、91 条回执、退出与进程归属。10 次热回车均捕获新值，关组 2 次未捕获独立占位。6 份保存件复算一致。

**本阶段到此结束。** Tauri 2 交替开关复测和双端配对均未执行，不再排作下一项。两端样本不能用于判断性能优劣或固定开销。

复现卡顿、内存增长或准备迁移时，再按可比工程选用下列方法。Tauri 普通窗口可从受管案例或旧副本「关闭案例」回库，进程仍在，尚未测回库 30 秒后的驻留内存。关窗确认并回收后退出。压力工程与半图仍不支持。

### 场景和采集条件

以下方案供将来需要正式配对时参考。保留启动次序、慢轮和失败，窗口帧分记首次脱离旧值、独立占位和新值。未捕获占位时保留缺测，不能填零。

- 同一物理机、供电模式、系统、显示器、刷新率和缩放。记录 CPU、GPU、内存、系统与 WebView 版本、构建提交及特性。均用 release、同一 Rust 内核、关闭开发工具、中文界面和相同字体设置。建议 1280 × 800 逻辑点内容区、100% 应用缩放。记录现有显示模式，不自动切换刷新率。窄窗和放大一级另验焦点与可达性。
- **主工程**用 4 个单元、5 股流股、4 个组分。固定初始布局、相机、页签和表格滚动起点。组成区核对 5 行 × 4 个组分值，另记实际渲染总列数。连续 5 秒匀速平移往返 600 点，5 秒完成 100% → 150% → 100% 缩放。连线另用同一半图副本从空闲出口拖至兼容入口，分开记录拖动预览与确认连接。
- **压力工程**按[原生取消场景](studio-pr76-editing.md#运行中取消与恢复)构造 64 组、256 单元、320 股流股。只生成一次，固定文件与布局摘要后复制。单列平移、取消命中率和内存。先前实窗没有捕获短暂的「取消中」。[精细稿](designs/reviews/2026-12-26-studio-workbench-03-detail/workbench.html)的 54 个对象只验证布局。
- **批量粘贴**在进料组成草稿区用 64 行 × 4 列 TSV，每行不同且合计为 1，另测末格非法。用相同文本和起点核对预览、定位及无误写。只读表不代测。
- **采集**按平台、场景、操作分别计。每端预热 3 次，再做 30 对，奇数轮 egui 先、偶数轮 Tauri 2 先。每轮复原输入、视图与运行状态。冷启动另取 5 对新进程，列全部值，不与热操作混合。用单调时钟分段，在同一时钟域算时间差。跨进程时先校时或在发起侧测往返。保留逐次记录和追踪文件。
- **统计**每项给出成功数、失败、超时和未命中数。对有效样本升序取第 ⌈p × n⌉ 个，报 p50、p95、最大值。帧间隔逐轮算 p95，再列各轮中位和最差值。预先定超时，保留最初 30 对的逐轮结局，双方均有效才作配对比较。30 对有效时 p95 取第 29 个。未命中取消单报，补测另列，不能替换失败轮。

### 测量点和建议值

| 指标 | 起止与计数 | 候选预算 |
| --- | --- | --- |
| 交互反馈 | 键入到草稿可见、回车到旧值撤下、返回到原行获焦、取消到界面确认分别计时。另记恢复到新结果首帧 | 体验目标为各项可见反馈 p95 ≤ 100 ms。界面反馈不能证明后台已撤权。求解、包复核与绘制分列，首轮采集端到端基线 |
| 取消 | 记录发起、撤权、求解检查点停止、线程回收及允许恢复。复核阶段没有求解停点时标不适用 | 硬性要求为迟到发布、重复启动、回收前误启动和误写均为 0 次。停止和回收耗时单报，不套用界面预算 |
| 画布 | 按实际呈现的相邻内容帧统计，另记首输入到首个变化帧、末输入到最终呈现。三种手势分列，连线后验 | 60 Hz 主工程每轮 p95 目标 ≤ 33.4 ms。逐次分析超过 100 ms 的停顿，观测点不等价时只报分段耗时。压力工程另测 |
| 粘贴 | 粘贴事件至完整草稿或首个错误定位可见，分开记解析、校验和绘制 | 完整原型目标为两组各 p95 ≤ 250 ms，预览阶段提交和求解均为 0 次 |
| IPC | 按方向计实际序列化字节和条数，按动作归集请求、响应、进度通知和延迟发送的结果 | 主工程单次应用至收敛以 12 条和 128 KiB 为调查基准。纯平移、缩放、悬停不传工程或结果。egui 无该通道记不适用 |
| 内存 | 按 100 ms 同步采样，冷启动与热操作分开，每轮重置采样峰值。含宿主及可归属的 WebView 内容和 GPU 进程。记录空闲、峰值和关闭工程后 30 秒 | 以同机 egui 采样峰值 + 150 MiB 为调查基准，报告成对差值中位数、最坏轮与压力工程 |

建议把高频视图操作留在本地，先用 IPC 计数查逐帧传输和整表重复发送。内存按平台固定工具与口径，取每次采样各进程合计的最大值，避免相加各自峰值。标明共享页和无法归属的进程，统计范围不同则不下优劣结论。CLI 输出字节、离屏重绘请求和调试构建耗时均不能替代上述测量。

## 记录与评审

每组附环境清单、工程与包摘要、操作脚本版本、CLI 请求和回执。按下表每端每轮一行，保留错误和缺测原因。原生输入法、Tab 顺序、读屏标签、失焦恢复与真人体验另记验证方式。

| 平台与客户端 | 场景 / 步骤 / 轮次 | 输入与结果身份、启动次数 | 焦点、选行与滚动 | 反馈、帧、停止与回收 ms | IPC 条数 / 字节 | 内存 MiB | 结论与证据 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 待测 | — | — | — | — | — | — | — |

1. 以[七步正确性记录](#2c-双端七步对照)复查两端输入与结果身份。保留失败和取消反例，调试自检与 release 采样分开记录。
2. 对照时先查错误结果、误写、错误焦点与拒收失败，再看响应与资源。任何结果归属错误须定位并复跑该行，不能用性能优势抵消。
3. macOS、Windows 和 Linux 分开出结论。Linux 的 WebKitGTK 渲染与回退单验。完成建图、保存重开、键盘及批量操作等扩展对照后，再依据实测评审迁移范围。保留 egui，未覆盖平台和任务继续列明。
