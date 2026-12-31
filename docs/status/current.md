---
maintenance: living
---

# 当前状态

更新时间：2026-12-31

## 用途

设计和验收见[专题索引](../topics/README.md)，历史结果见[周志](../devlogs/README.md)。

## 当前结论

- **软件横向建设优先，D3 并行交付。** 公开仓近期目标为免费、开放、离线可用的基础真实物性库。后续高级物性方法、大规模组分库、商业参数和专有算法归[私有商业仓与项目后端加密库](../architecture/commercial-boundary.md#基础真实物性库与私有扩展)。私有 Go 控制面后置，`.NET 10` 专职 CAPE-OPEN / COM。
- [平台长期目标](../architecture/simulation-platform.md#产品目标与使用方式)涵盖稳态、动态、瞬态、间歇、多策略求解、变量与动作树、COM 自动化、录制回放及 Agent-Native。开发顺序不变。
- [模块化交付、插件与公共 API](../radishflow-mvp-roadmap.md#插件与公共-api-的实施切片)未排期。先验证本地按需交付，远程计算与企业部署另审。运行时、分层许可与配额待定。
- [单位系统](../topics/units-and-quantity-system.md)、[规格与辅助](../topics/modeling-assistance-and-specifications.md)、[设备设计与校核](../topics/equipment-design-and-rating.md)首批已实现。设备工程不等完整动态。[独立 rf-cli、版本治理、MCP 与 ACP](../topics/command-line-and-automation.md)未排期，当前不接入 AI。
- [工程基础与来源](../topics/engineering-basis-and-cases.md)已支撑独立设备；变更影响、差异与证据复核纳入[后续切片](../radishflow-mvp-roadmap.md#工程工作流的配套切片)，分离器关联待实施。
- [UI](../architecture/studio-ui-topic-plan.md) 可选本机 Penpot，Pencil 停用，旧稿保留。多专业工作区未排期。
- 尚未进入 tag / release 节点；`v26.5.1-dev` 仅作历史 staging 记录。

## 当前开发范围与优先级

### 正常推进范围

- 按专题验证模拟、物性、单元与 Studio 用户路径。
- 修复保存恢复、句柄生命周期与结果诊断问题。
- 按需评审账户、控制面、发布与安装。实现前明确依赖、接口、兼容性和验收标准。
- 维护文档、CI、治理、安全基线与固定工具链。

### 当前优先级

1. **软件主线**按[四步顺序](../radishflow-mvp-roadmap.md#软件主线的开发顺序)推进。Tauri 2 是后续桌面客户端的优先候选，保留 egui 入口与回退能力。D3 待审不阻塞桌面。影响正确性和结果归属的缺陷及时处理。
2. 沿用 [AF](../radishflow-mvp-roadmap.md#基础架构优先的实施切片) 与 [QS0—QS4](../topics/flowsheet-modeling-and-solve.md) 本机阶段验证，AF1 未定因并独立跟踪。后续算法另审，发布门禁不变。
3. C2-A 广义 Pcm 候选已技术审阅，Parrish 留出及物理资格仍待核对。保留原失败与门槛，不阻塞其他物系的独立验证。C2-B / C3 另审。
4. 用固定工具链在 macOS 验证核心与 Studio；CAPE-OPEN 按需用真实 PME。

### 最近进展

- 12 月 20 日完成 PR76 参数、EOS、TP / PH、泡露点、六类单元及单撕裂回流的内核接入。物性包 v2、工程 v4 能力与只读磁盘 [CLI v17](../reference/headless-cli-v17.md) 已有合成回归。[W51 日终复核](../devlogs/2026-12/2026-W51.md#2026-12-20-日终复核)
- 同模型 134 点核对实现，另有四个二元对共 221 点显式零假设的离线泡点初评。二者均不代表独立物理精度通过，公开包未冻结。[证据与缺口](../thermo/pr76-evidence.md#接下来的事项)
- 12 月 21 日初审 [D3 公开条款与候选参数](../thermo/pr76-evidence.md#首包候选边界)，确定[本地复核基准](../thermo/pr76-evidence.md#本地复核基准)。已分开验证[四组分内存装配与二元包 v17 进程回归](../devlogs/2026-12/2026-W52.md#2026-12-21-d3-候选与工程身份)。
- [固定温度组](../thermo/pr76-evidence.md#固定温度组的身份与独立性)已核对配料、露点和同源文献的 3 对压力与液相组成，未评分。纯组分两相 PH、二元气体等压加热与等焓节流已做合成交叉回归，独立实测验收仍待补。
- 12 月 22 日提供[四组分 CLI v17 合成样例](../reference/headless-cli-v17.md#复跑四组分合成样例)，可直接复跑无回路两相分离与单撕裂回流。已验逐组分和能量收支、缺参、篡改、Cp 越界、初值复用与预算耗尽。
- [逐点核对](../thermo/pr76-evidence.md#泡点压力与汽相组成的逐点对照)发现，221 个泡点仅 41 点落在拟议的 300–1000 K 内，均为丙烷 / 正丁烷。仅 10 点的压力与汽相组成同时落入各自扩展不确定度。其余 31 点的汽相丙烷摩尔分数均偏高且超出该范围。
- [EOS 温压声明复核](../thermo/pr76-evidence.md#eos-温压声明复核)发现，两套样例能拒绝上下限倒置或相等，但进料超出合法声明范围的 40 次执行仍收敛。Cp 温区、EOS 适用域和实验覆盖范围须分开核对。
- 12 月 23 日，egui [编辑区前三阶段](../topics/studio-main-workflow.md#可编辑工程实施与验收)已验离屏操作和保存重开。
- 12 月 24 日，egui 已验[自动计算与诊断](../devlogs/2026-12/2026-W52.md#2026-12-24-pr76-编辑区自动计算与诊断)。[空白建图](../topics/studio-main-workflow.md#新建工程与-cli-v17-对照)三件与 [macOS 实窗](../architecture/studio-pr76-editing.md#macos-编辑区实窗验收)四件复算一致。限合成工程。
- 12 月 26–27 日，egui 已验[建图续建和取消](../architecture/studio-pr76-editing.md#工作台-03-原生实窗验收)。[2C 双端七步](../architecture/studio-workbench-03-comparison.md#2c-双端七步对照)五对保存件复算一致，取消用受控测试核对。
- 12 月 28–30 日，macOS 工作台 03 已验基础交互、内置选包、本机案例库、分支、复刻与恢复。[单版导出与独立预检](../devlogs/2026-12/workbench-03-export.md)已验同机双目录，接收库仍为空。

### 下一步

- [ ] **工作台 03。** 先做[单版本导入复刻](../topics/case-library.md#接收与写入隔离)。确认后创建独立 V0，保留外部来源。验重复导入、中断恢复、移走原件后续作与复算。整案、迁移和回流编辑另审。完整建模与长表待补，保留采样，暂停详比。
- [ ] **通用反算 DS0。** 已用 QS3 离线稿与 CLI v10 对照。待评审[副本候选资格与两种原计划的恢复](../topics/modeling/design-specifications.md#试算到正向复算)，再定 DS1 范围。通用入口未接线。
- [ ] **并行做 D3。** 复核甲烷、乙烷、丙烷、正丁烷和六对参数的来源、用途及适用域。分开评审进料、出口和试探点的 EOS 越界诊断，确认后再改运行时。按[离线验收顺序](../thermo/pr76-evidence.md#首版交付物与离线复算)先跑 PR76 进料与定温定压闪蒸，再验加热、节流和绝热闪蒸。许可、参数与精度待审，真实库未交付。
- [ ] [原表缺口暂缓](../thermo/pr76-evidence.md#d3-原表核对顺序)。补到可逐行核对的材料后再查 Day 的 13 条与 9 条差额、固定温度组的逐点总组成、实测相量和第三点密度。三点保持未评分。1968 年论文扫描独立跟踪。
- [ ] [C2-A](../thermo/mvp-model.md#接下来事项) Parrish 留出待原页与复用依据，对外调阅暂缓。
- [ ] 按已确认的 [I5 延期安排](../topics/units/requirements-traceability.md#i5-受控延期与-u3-开工安排) 保留未验项与补验节点；U / A 首批完成不表示 I5 通过或发布放行。
- [ ] [AF1](../topics/project-lifecycle-storage.md#af1-接下来事项2026-10-23) 11 月 V-202 两版各三轮未复现面板不可见。12 月另有一次取消后回到 Home，待现场证据。
- [ ] [V2 气相摩尔分率](../topics/results-review-diagnostics.md#可视化接下来事项)已用六个工况核对流股快照，R0 待评审，当前建议暂缓图层。

前期验证与平台缺口见[专题索引](../topics/README.md)。已接通的能力不自动取得跨平台、工程精度或发布资格。

### 相关规划

- [物性公式与来源](../topics/property/methods-and-evidence.md)、[自定义组分、虚拟组分与物性估算](../topics/property/component-authoring.md)未排期。[ReShiki](../architecture/open-source-references.md#reshiki) 仅作长期参考。
- [模型装配](../topics/modeling/model-catalog-and-runtime.md)与[多策略](../topics/modeling/solver-strategies-and-assembly.md)按实际能力分期；第三方宿主未实现。
- [变量浏览器](../topics/variable-and-object-browser.md#状态记录)在 macOS 已验 v4 清单、VB2 双进料重选与显热工程 CLI v12 复算。[VB3 首片](../topics/variable-browser/stable-references.md#两种双进料工程的回归)仅支持限定的 v8 只读查询，拒绝该显热工程。衔接 AF4，Q1 暂缓。
- [P5 混合流程](../topics/engineering/batch-continuous.md)、P7 产能比较与[工程顾问](../topics/engineering-advisor.md)未排期。RadishFlowCopilot（Go）具备建仓条件但尚未建仓，集成与跨视图调查后置。
- [VB3 外部绑定与试算](../topics/variable-browser/external-automation.md)与 [P7 工况研究](../topics/engineering/flowsheet-studies.md)未排期。P7 涵盖固定拓扑灵敏度、瓶颈、补算、候选复算与[单塔联合设计](../topics/equipment-design-and-rating.md#单塔联合设计与年度费用)。代理模型按需评估，内置研究不依赖 COM 或 AI。
- [装置工程与数字孪生](../architecture/simulation-platform.md#装置工程与数字孪生愿景)按 DT0—DT4 分期。[对象与关系](../architecture/plant-relationships.md)及 DT0 可选图纸建模未排期。

### 后续事项

- [ ] 功能完善、准备发布并转长期维护时，集中开发 Windows / Linux 兼容，验收原生键盘、保存与输出。macOS 已验远距定位、流股点选与平移、复算受阻后取消和撤销出口修复、Flash 端口恢复。
- VoiceOver 后置，实窗先告知。本机无 Windows / Linux UTM。
- 插件运行时、具体许可政策、公共 API 与完整报告继续按独立规划推进。

## 当前能力基线

- 受控流程覆盖无回路示例、固定温压分块回流、仿射联立、物料 EO 正向／单比例反算及固定压力单气相显热回流。计划、运行、保存重开与审阅已接通，采纳按方法显式执行。
- Studio 主路径覆盖 Home、物性、独立设备、流程图、流程运行和流程结果。独立设备支持尺寸、逐行校核及有限矩阵 CSV / JSON。
- Rust Core 与 `.NET 10` 适配层保持隔离；CAPE-OPEN / COM 语义不进入 Rust Core。
- Studio 主路径使用演示物性、常热容显热和简化单元。PR76 编辑区支持建图、选包、组分、进料与加热器改参、联合撤销、保存重开及无回路自动计算。回流计算沿用 CLI v17 或 egui 只读页。各入口适用范围见[热力学模型](../thermo/mvp-model.md#职责与实际实现)和[工程版本与能力兼容矩阵](../topics/project-lifecycle-storage.md#工程版本与能力兼容矩阵)。
- 能力与命令见[文档索引](../README.md)。

## 已知差异与风险路由

- 架构差异：`rf-canvas` 占位与 Studio 执行边界见 [架构总览](../architecture/overview.md)。
- 原生句柄释放与并发调用契约及验证范围见 [CAPE-OPEN 专题](../topics/capeopen-pmc-adapter.md)。
- Windows 保存替换与回滚失败的恢复契约见 [项目生命周期专题](../topics/project-lifecycle-storage.md)。

可靠性与平台证据见周志，其他边界见专题；顺序见[迭代路线图](../radishflow-mvp-roadmap.md#后续迭代顺序)。

## 工具链现状

最低支持版本为 Rust `1.96`，`rust-toolchain.toml` 与 CI 固定 `1.96.0`。检查用 `--locked`，跨平台兼容见[工具链规则](../development/agent-collaboration.md#rust-工具链与锁定依赖)；macOS `block 0.1.6` 已由本地兼容副本消除警告。

## 当前验证基线

- 文档改动执行 `xtask` 治理、文本、篇幅和 diff 检查。篇幅及分类回归按[验证细则](../development/toolchain-and-validation.md#验证成本与唯一归属)单独执行。工具或编排变化另跑 `cargo test --locked -p xtask`。
- 阶段收口或跨模块验证在 macOS / Linux / CI 用 `./scripts/check-repo.sh`，Windows 用 `pwsh ./scripts/check-repo.ps1`。
- `check-repo` 覆盖治理、文本、格式、严格 Clippy 和测试。钩子与 CI 另查资产、体量和目录。主线执行 [ADR](../adr/0001-branch-and-pr-governance.md) 完整门禁。
- 外部参考源码已外迁至 `../ThirdParty/RadishFlow/capeopen-reference/`。
- 沙盒、还原、项目引用或原生装载影响验证时，先告知并申请最小宿主复验。

- [12 月 30 日](../devlogs/2026-12/workbench-03-export.md)根工作区 3,256 项通过，1 项计时忽略。Tauri 独立构建。
- [12 月 23 日 macOS 只读复算](../devlogs/2026-12/2026-W52.md#2026-12-23-macos-只读复算实窗验收)已验原生选包、取消重算、诊断和重开，关键流股与 CLI v17 一致。
- 共享运行、选包、四组分样例和回流的无窗口对照及门禁见[12 月 23 日复核](../devlogs/2026-12/2026-W52.md#2026-12-23-日终复核)，早期 PR76 与纯 CLI 验证见 [W51](../devlogs/2026-12/2026-W51.md)。
- 大图、首页与 C2-A 工程重放见 [W45](../devlogs/2026-11/2026-W45.md)。

## 当前范围控制

- 有限物料方程任务已接入；完整多策略流程、动态与瞬态仍按后续切片审定；历史 MVP 非目标不构成永久排除。第三方 CAPE-OPEN、完整 Thermodynamics PMC 与通用 CFD 耦合按相应专题和需求评估。
- 控制面、账户登录、完整报表和安装器按实际需求与前置条件安排，不同时作为默认开发主线。设备工程已进入独立规划，尺寸 / 设计 / 校核不等于机械规范或制造认证；当前模型无对应工业精度承诺。
- Tag、发布和部署按各自验收与发布流程推进。
- Rust Core 不承载 COM 语义；新增抽象需服务真实领域职责与维护收益。

## 更新规则

- 本文只维护现状、优先级、临时基线与暂缓项；稳定文档导航统一见 [AGENTS.md](../../AGENTS.md) 与 [docs/README.md](../README.md)。
- 协作规则归协作指南，领域细节归专题，过程与命令证据归周志或记录；最新周志见 [W53](../devlogs/2026-12/2026-W53.md)。
- 先更新专题或治理文档，再同步摘要。
