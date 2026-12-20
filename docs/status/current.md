# 当前状态

更新时间：2026-12-20

## 用途

设计与验收见[专题索引](../topics/README.md)。

## 当前结论

- 2026-12-14 确定[宽底座优先](../architecture/overview.md#2026-12-14-底座重构与路线决策)。先核查资料并抽离无界面 `rf-app`，再贯通公开物性与本地流程，验证 [Tauri 2 原型](../architecture/studio-ui-topic-plan.md)，随后启动私有 [Go 控制面](../topics/platform/control-plane-service.md)。`.NET 10` 仅负责 CAPE-OPEN / COM。
- 长期覆盖稳态、动态、瞬态、间歇与多策略求解，统一 API 采用变量 / 动作树、COM 自动化与录制回放，见[模拟平台规划](../architecture/simulation-platform.md)；目标未实现。
- 插件、分层许可与公共 API 授权 / 配额已纳入 [规划](../radishflow-mvp-roadmap.md#插件与公共-api-的实施切片)；运行时、许可政策、接口和部署待切片决策。
- [单位系统](../topics/units-and-quantity-system.md)、[规格与辅助](../topics/modeling-assistance-and-specifications.md)、[设备设计与校核](../topics/equipment-design-and-rating.md) 首批已实现，详见下文；设备工程不等待完整动态，未来 Agent 复用统一入口，当前不接入 AI。
- [工程基础与来源](../topics/engineering-basis-and-cases.md)已支撑独立设备；变更影响、差异与证据复核纳入[后续切片](../radishflow-mvp-roadmap.md#工程工作流的配套切片)，分离器关联待实施。
- 交互评审可选本机 Penpot；旧稿保留，Pencil 停用。见 [UI 计划](../architecture/studio-ui-topic-plan.md)。
- 尚未进入 tag / release 节点；`v26.5.1-dev` 仅作历史 staging 记录。

## 当前开发范围与优先级

### 正常推进范围

- 按专题验证模拟、物性、单元与 Studio 用户路径。
- 修复保存恢复、句柄生命周期与结果诊断问题。
- 按需评审账户、控制面、发布与安装。实现前明确依赖、接口、兼容性和验收标准。
- 维护文档、CI、治理、安全基线与固定工具链。

### 当前优先级

1. 顺序 1 无界面应用层（`rf-app`）达成阶段性收口；顺序 2 的 PR76 全链路内核（[`rf_thermo::pr76`](../../crates/rf-thermo/src/pr76/mod.rs)、[`rf_flash::pr76`](../../crates/rf-flash/src/pr76/mod.rs)、[`rf_unitops::pr76`](../../crates/rf-unitops/src/pr76/mod.rs) 六类单元与 `SequentialModularSolver::solve_pr76_*`）已通过自编守恒回归及冻结 CoolProp 8.0.0 PR76 108 点离线同模型交叉验证（仅证实现保真度，不改动 C2-A 结论）。下一步推进 [PR76 原始观测与许可核查](../thermo/pr76-evidence.md#接下来的事项) 以解除真实轻烃数据阻塞。Go 与换壳后置。
2. 沿用 [AF](../radishflow-mvp-roadmap.md#基础架构优先的实施切片) 与 QS0—QS4 本机阶段验证，AF1 未定因并独立跟踪。后续算法另审，发布门禁不变。
3. C2-A 广义 Pcm 候选已技术审阅，Parrish 留出及物理资格仍待核对。保留原失败与门槛，不阻塞其他物系的独立验证。C2-B / C3 另审。
4. 用固定工具链在 macOS 验证核心与 Studio；CAPE-OPEN 按需用真实 PME。

### 最近进展

- 2026-12-14 已核对研究仓 15 份原件，另 4 项未取得。38 条身份记录不能代替参数。公开与商用须逐件审阅。[W51](../devlogs/2026-12/2026-W51.md)
- [PR #24](https://github.com/laugh0608/RadishFlow/pull/24) 以 `7457ceb6` 合入 `master`，已快进回灌并推送 `dev`。
- AF4／AF5 已验 macOS 回路定位、复算与运行号、快照更换时的复制和导出，以及独立物料诊断返回与复制。
- macOS 已验 [Mixer 双入口恢复与复算](../topics/flowsheet-modeling-and-solve.md#mixer-双入口旧名恢复与重连2026-11-30)、N2 步骤审阅、N3 单步与 N4 出口温度停点。
- [PMC](../topics/capeopen-pmc-adapter.md)物料治理本机通过，x64 PME 待验；Mac 主开发，COBIA 暂不接入 / 安装 SDK。
- [共享稳态执行](../topics/modeling/solver-strategies-and-assembly.md#共享稳态执行契约)已接通 Studio／CLI／FFI。
- [QS4 M2](../topics/modeling/mixed-partition-execution.md)已验。[M3 串联回流](../topics/modeling/mixed-serial-recycle.md)已通过核心、v4、CLI v15 和 macOS Studio 验收。
- macOS 已验六类单元编辑、流股重连及固定温压回流搭建、复接、撕裂纠错、串联恢复、零流、初值与尺度草稿、高回流与失败恢复。已验同股重复被拒后保留原快照及失效 ID 改绑。
- Studio 已接入[命令面板视口与结果显示复用](../architecture/app-architecture.md#维护性与执行边界)。
- S-09、Q7、Q9 已验。Q8 已验全汽、全液、两相恢复、降压纠错、撤销重做及复算受阻后返回草稿和原诊断。Q10 三类衡算失败已接通 Rust、Studio 和 [CLI v16](../reference/headless-cli.md#v16-分块物料衡算失败回执)，七个旧版 CLI 通过兼容对照。
- macOS 已验另存重试、覆盖保存后恢复手动视口、关闭时补写布局、键盘确认覆盖与导出重试、窄窗长文件名及工程与布局路径保护。
- macOS 已验 [H3](../topics/equipment/heat-exchanger-design-and-rating.md) 解除关联、混合工程重开、独立编辑复算与关闭时来源复核。
- [物性包](../architecture/commercial-boundary.md)已验选包、到期、完整性及重放。回执区分调度前停止与求解失败。
- P3 [固定 K TP](../thermo/mvp-model.md#固定-k-tp-接下来事项)已验 Studio 微相与失败恢复，以及 Linux GNU／musl、Windows MSVC 无界面回归。

### 下一步

- [x] `rf-app` 已验独立构建、新建、v1–v4 装载、计划代次、回执及[双进料重开](../architecture/app-session-ownership.md#双进料重开回归清单)。
- [x] [离开、保存与布局](../architecture/app-session-ownership.md#路径比较与文件操作)保留原生路径，最近项目 v1 拒绝有损转换。
- [x] [应用层](../devlogs/2026-12/2026-W51.md#2026-12-17-两日提交复核)已验纯 CLI、文档事务、输入校验、求解状态、结果守卫、对象与变量、规格检查。
- [x] 关注与 CLI v8 逐条验身份。v3、v4 请求内复用回执。v4 含分块失败，分段写出，不缓存编码。
- [x] [输入与计划交错撤销](../topics/variable-browser/stable-references.md#输入与计划交错撤销)已完成同会话历史、迟到回执和 CLI v4 追加查询对照，顺序 1 达成阶段性收口；仍未扩展到 Studio 原生实窗或跨平台验收。
- [x] 顺序 2 的 PR76 参数校验、立方 EOS、残余焓与分段理想气体 Cp、组成相关 TP / PH 闪蒸、六类核心单元与顺序求解串联已通过自编守恒回归与冻结 CoolProp 8.0.0 PR76 离线同模型交叉验证；尚未冻结真实实验参数或接入产品物性包 / UI / CLI。
- [x] 已验[版本探测、布局损坏重试与 V-202 未保存导出](../topics/project-lifecycle-storage.md#接下来的事项)、[未命名覆盖保存](../topics/project-lifecycle-storage.md#未命名工程覆盖保存并关闭)及 [AF3](../topics/runtime-messages/requirements-traceability.md#接下来的事项) macOS 2× 回执、键盘返回、自动重算与长轨迹。
- [x] macOS 已验双流股端口、[组分查询与保护、选包、补零及重开](../topics/property/component-catalog-and-selection.md)、双进料跨运行返回、移出重选、同路径及带草稿重开。
- [x] 显热回流已验 v4、CLI v12、失败定位恢复、撕裂边、物料及显热衡算、[Q2 工程表逐组分收支](../guides/review-solve-results.md#导出显热回流工程表)。
- [ ] [C2-A](../thermo/mvp-model.md#接下来事项) Parrish 留出待原页与复用依据，对外调阅暂缓。
- [x] macOS 已验 QS3 11 个 EO、QS4 13 个 Mixed 安全点取消及 QS3 英文窄区焦点。[专题](../topics/modeling/equation-oriented-block.md#接下来事项)
- [ ] 按已确认的 [I5 延期安排](../topics/units/requirements-traceability.md#i5-受控延期与-u3-开工安排) 保留未验项与补验节点；U / A 首批完成不表示 I5 通过或发布放行。
- [x] G0 / S1、S2-A、G2-B 与 [C1](../architecture/designs/studio-equipment-adoption-brief.md#接下来事项)已通过代表验证，分离器关联另审。
- [ ] [AF1](../topics/project-lifecycle-storage.md#af1-接下来事项2026-10-23) 两版各三轮未复现面板不可见，待现场证据。
- [x] AF2a/b 与 AF3—AF6 已接通批准范围。[流股检查器](../topics/modeling/material-stream.md)已通过 macOS 代表验收。
- [x] Studio R2、V1 动效与 V2 三个流股图层通过 macOS 代表验证。 [UI 计划](../architecture/studio-ui-topic-plan.md)
- [ ] [V2 气相摩尔分率](../topics/results-review-diagnostics.md#可视化接下来事项)已用六个工况核对流股快照，R0 待评审，当前建议暂缓图层。

### 相关规划

- [模型装配](../topics/modeling/model-catalog-and-runtime.md)与[多策略](../topics/modeling/solver-strategies-and-assembly.md)按实际能力分期；第三方宿主未实现。
- macOS 已验 v4 清单保存、VB2 双进料重选及 CLI v12 复算。VB3 CLI 只读首片已验，衔接 AF4，Q1 暂缓。

- [装置工程与数字孪生](../architecture/simulation-platform.md#装置工程与数字孪生愿景)按 DT0—DT4 分期，DT0 可选的图纸辅助建模未排期。

### 后续事项

- [ ] 功能完善、准备发布并转长期维护时，集中开发 Windows / Linux 兼容，验收原生键盘、保存与输出。macOS 已验远距定位、流股点选与平移、复算受阻后取消和撤销出口修复、Flash 端口恢复。
- VoiceOver 后置，实窗先告知。本机无 Windows / Linux UTM。
- 插件运行时、具体许可政策、公共 API 与完整报告继续按独立规划推进。

## 当前能力基线

- 受控流程覆盖无回路示例、固定温压分块回流、仿射联立、物料 EO 正向／单比例反算及固定压力单气相显热回流。计划、运行、保存重开与审阅已接通，采纳按方法显式执行。
- Studio 主路径覆盖 Home、物性、独立设备、流程图、流程运行和流程结果。独立设备支持尺寸、逐行校核及有限矩阵 CSV / JSON。
- Rust Core 与 `.NET 10` 适配层保持隔离；CAPE-OPEN / COM 语义不进入 Rust Core。
- 数值实现仍使用演示物性、常热容显热和简化单元行为；golden、结果透传与用户路径验收不等于独立物理准确性证明，见 [热力学模型](../thermo/mvp-model.md)。
- 能力与命令见[文档索引](../README.md)。

## 已知差异与风险路由

- 架构差异：`rf-canvas` 占位与 Studio 执行边界见 [架构总览](../architecture/overview.md)。
- 原生句柄释放与并发调用契约及验证范围见 [CAPE-OPEN 专题](../topics/capeopen-pmc-adapter.md)。
- Windows 保存替换与回滚失败的恢复契约见 [项目生命周期专题](../topics/project-lifecycle-storage.md)。

可靠性与平台证据见周志，其他边界见专题；顺序见[迭代路线图](../radishflow-mvp-roadmap.md#后续迭代顺序)。

## 工具链现状

最低支持版本为 Rust `1.96`，`rust-toolchain.toml` 与 CI 固定 `1.96.0`。检查用 `--locked`，跨平台兼容见[工具链规则](../development/agent-collaboration.md#rust-工具链与锁定依赖)；macOS `block 0.1.6` 已由本地兼容副本消除警告。

## 当前验证基线

- 文档改动执行 `xtask` 治理、文本、篇幅和 diff；工具或编排变化另跑 `cargo test --locked -p xtask`。
- 阶段收口或跨模块治理在 macOS / Linux / CI 用 `./scripts/check-repo.sh`，Windows 用 `pwsh ./scripts/check-repo.ps1`。
- `check-repo` 检查治理、文本、格式、严格 Clippy 和测试并计时。稳定主线 CI 走 [ADR](../adr/0001-branch-and-pr-governance.md) 的完整门禁。
- `adapters/reference/` 保留上游编码、BOM 和换行格式。
- 重要验证若受沙盒权限、restore、project reference 或 native 装载限制，先告知用户，再申请最小范围宿主复验。

- [macOS 回归](../devlogs/2026-12/2026-W51.md#2026-12-19-日终复核)全仓 2,826 项、纯 CLI 1,067 项通过。另验大图测量通过。
- 大图、首页与 C2-A 工程重放见 [W45](../devlogs/2026-11/2026-W45.md)。

## 当前范围控制

- 有限物料方程任务已接入；完整多策略流程、动态与瞬态仍按后续切片审定；历史 MVP 非目标不构成永久排除。第三方 CAPE-OPEN、完整 Thermodynamics PMC 与通用 CFD 耦合按相应专题和需求评估。
- 控制面、账户登录、完整报表和安装器按实际需求与前置条件安排，不同时作为默认开发主线。设备工程已进入独立规划，尺寸 / 设计 / 校核不等于机械规范或制造认证；当前模型无对应工业精度承诺。
- Tag、发布和部署按各自验收与发布流程推进。
- Rust Core 不承载 COM 语义；新增抽象需服务真实领域职责与维护收益。

## 按需阅读

- 文档总索引与篇幅治理：`docs/README.md`
- [协作与本机测试](../development/agent-collaboration.md#本机测试环境)
- 开发专题与能力索引：`docs/topics/README.md`
- 未排期账户与联合登录规划：`docs/topics/platform/account-and-federated-login.md`；实现前完成 M0 范围与架构决策。
- 插件与许可边界：[插件系统](../architecture/simulation-platform.md#插件系统)、[授权分层](../architecture/auth-entitlement-architecture.md#软件许可产品授权与操作权限)；公共凭据、资源权限与计算限额见 [公共 API 专题](../topics/platform/public-api-and-access-control.md)。
- MVP 冻结范围与非目标：`docs/mvp/scope.md`
- 仓库分层与模块边界：`docs/architecture/overview.md`
- 长期能力地图、弱耦合边界与模拟 / 求解方式：`docs/architecture/simulation-platform.md`
- App / Canvas / UI 边界：`docs/architecture/app-architecture.md`、`docs/architecture/canvas-interaction-contract.md`
- [热力学模型与自适应闪蒸规划](../thermo/mvp-model.md)
- CAPE-OPEN / COM 边界：`docs/capeopen/boundary.md`
- 代码风格、命名和抽象判断：`docs/development/code-style.md`
- 分支与 PR 治理：`docs/adr/0001-branch-and-pr-governance.md`
- 最新周志：[W51](../devlogs/2026-12/2026-W51.md)。

## 更新规则

- 本文只维护现状、优先级、临时基线与暂缓项。
- 协作规则归协作指南，领域细节归专题，过程与命令证据归周志或记录。
- 先更新专题或治理文档，再同步这里的摘要。
