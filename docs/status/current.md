---
maintenance: living
---

# 当前状态

更新时间：2026-12-23

## 用途

供维护者确认近期目标、暂停项和验证边界。设计与逐项验收见[专题索引](../topics/README.md)，历史结果见[周志](../devlogs/README.md)。

## 当前结论

- 2026-12-22 调整[宽底座实施顺序](../radishflow-mvp-roadmap.md#宽底座实施顺序)。**软件横向建设优先，D3 物性研究并行。** 用小流程先完善整体架构、UI 和功能完整性，合成工程可用于桌面验收。真实包公开交付与工程精度另验。私有 Go 控制面后置，`.NET 10` 仅负责 CAPE-OPEN / COM。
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

1. **软件主线**按[四步顺序](../radishflow-mvp-roadmap.md#软件主线的开发顺序)推进。先贯通共享运行路径，同步做工作台交互设计。随后打通 CLI 与 egui 同一工程，评估 Tauri 2，再补齐跨页功能与扩展验证。[D3](../thermo/pr76-evidence.md#d3-公开轻烃包准备)并行推进，独立实验和许可待审不阻塞合成工程。影响正确性与结果归属的缺陷及时处理。
2. 沿用 [AF](../radishflow-mvp-roadmap.md#基础架构优先的实施切片) 与 [QS0—QS4](../topics/flowsheet-modeling-and-solve.md) 本机阶段验证，AF1 未定因并独立跟踪。后续算法另审，发布门禁不变。
3. C2-A 广义 Pcm 候选已技术审阅，Parrish 留出及物理资格仍待核对。保留原失败与门槛，不阻塞其他物系的独立验证。C2-B / C3 另审。
4. 用固定工具链在 macOS 验证核心与 Studio；CAPE-OPEN 按需用真实 PME。

### 最近进展

- 12 月 20 日完成 PR76 参数、EOS、TP / PH、泡露点、六类单元及单撕裂回流的内核接入。物性包 v2、工程 v4 能力与只读磁盘 [CLI v17](../reference/headless-cli-v17.md) 已有合成回归。[W51 日终复核](../devlogs/2026-12/2026-W51.md#2026-12-20-日终复核)
- 同模型 134 点核对实现，另有四个二元对共 221 点显式零假设的离线泡点初评。二者均不代表独立物理精度通过，公开包未冻结。[证据与缺口](../thermo/pr76-evidence.md#接下来的事项)
- 12 月 21 日完成[文档与架构图复核](../devlogs/2026-12/2026-W52.md#2026-12-21-文档与架构图复核)，勘误 D3 资料编号。
- 12 月 21 日初审 [D3 公开条款与候选参数](../thermo/pr76-evidence.md#首包候选边界)。221 个泡点中仅 41 点落在拟议的 300–1000 K 温区，全部为丙烷 / 正丁烷。当天分开验证[四组分内存装配与二元包 v17 进程回归](../devlogs/2026-12/2026-W52.md#2026-12-21-d3-候选与工程身份)。
- 同日确定 [D3 本地复核基准](../thermo/pr76-evidence.md#本地复核基准)。按 SI 定义推导 R，摩尔质量优先 PR、保留 CEA 对照，300 K 理想气体焓置零并另计残余焓。许可仍待审。
- [固定温度组](../thermo/pr76-evidence.md#固定温度组的身份与独立性)已核对配料、露点和同源文献的 3 对压力与液相组成，未评分。纯组分两相 PH、二元气体等压加热与等焓节流已做合成交叉回归，独立实测验收仍待补。
- 12 月 22 日提供[四组分 CLI v17 合成样例](../reference/headless-cli-v17.md#复跑四组分合成样例)，可直接复跑无回路两相分离与单撕裂回流。已验逐组分和能量收支、缺参、篡改、Cp 越界、初值复用与预算耗尽。
- [逐点核对](../thermo/pr76-evidence.md#泡点压力与汽相组成的逐点对照)发现，温区内 41 点仅 10 点的压力与汽相组成同时落入各自扩展不确定度。其余 31 点的汽相丙烷摩尔分数均偏高且超出该范围。Rust 与 CoolProp 同模型对照不改变工程精度结论。
- [EOS 温压声明复核](../thermo/pr76-evidence.md#eos-温压声明复核)发现，两套样例能拒绝上下限倒置或相等，但进料超出合法声明范围的 40 次执行仍收敛。Cp 温区、EOS 适用域和实验覆盖范围须分开核对。

### 下一步

- [ ] **贯通桌面工作流。** CLI v17 与 [egui 只读页](../topics/studio-main-workflow.md#用随附工程只读复算)已共用 PR76 执行路径。[无回路 PR76 编辑](../topics/studio-main-workflow.md#可编辑工程实施与验收)已验建图、保存重开、选包、组分、进料与加热器规格和联合撤销，实窗待验。下一步做[预检、自动计算和诊断](../architecture/studio-pr76-editing.md#自动计算与失效)。
- [ ] **同步做 UI。** [工作台交互草稿 01](../architecture/designs/reviews/2026-12-23-studio-workbench/README.md)整体布局已获认可。视觉细节与功能随对应任务细化，接线前评审具体交互与命令映射。继续在 [egui 验证同一工程](../topics/studio-main-workflow.md#同一工程的桌面验收)，再用于 Tauri 2 原型对照。
- [ ] **并行做 D3。** 分开梳理进料、单元出口与迭代试探点的 EOS 越界处理和诊断，确认后再改运行时。继续[本地复核](../thermo/pr76-evidence.md#真实包逐项复核)四组分与六对的字段来源、用途和有效范围。许可、参数与精度仍待审，未交付真实包。
- [ ] [原表缺口暂缓](../thermo/pr76-evidence.md#d3-原表核对顺序)。补到可逐行核对的材料后再查 Day 的 13 条与 9 条差额、固定温度组的逐点总组成、实测相量和第三点密度。三点保持未评分。1968 年论文扫描独立跟踪。
- [ ] [C2-A](../thermo/mvp-model.md#接下来事项) Parrish 留出待原页与复用依据，对外调阅暂缓。
- [ ] 按已确认的 [I5 延期安排](../topics/units/requirements-traceability.md#i5-受控延期与-u3-开工安排) 保留未验项与补验节点；U / A 首批完成不表示 I5 通过或发布放行。
- [ ] [AF1](../topics/project-lifecycle-storage.md#af1-接下来事项2026-10-23) 11 月 V-202 两版各三轮未复现面板不可见。12 月另有一次取消后回到 Home，待现场证据。
- [ ] [V2 气相摩尔分率](../topics/results-review-diagnostics.md#可视化接下来事项)已用六个工况核对流股快照，R0 待评审，当前建议暂缓图层。

前期代表验证及平台缺口按[专题索引](../topics/README.md)查阅。已接通的能力不自动取得跨平台、工程精度或发布资格。

### 相关规划

- [自定义组分、虚拟组分与物性估算](../topics/property/component-authoring.md)列入远期规划，未排期。[ReShiki](../architecture/open-source-references.md#reshiki)作为开源项目长期重点跟踪，软件主线和并行 D3 均不依赖它。
- [模型装配](../topics/modeling/model-catalog-and-runtime.md)与[多策略](../topics/modeling/solver-strategies-and-assembly.md)按实际能力分期；第三方宿主未实现。
- [变量浏览器](../topics/variable-and-object-browser.md#状态记录)在 macOS 已验 v4 清单、VB2 双进料重选与显热工程 CLI v12 复算。[VB3 首片](../topics/variable-browser/stable-references.md#两种双进料工程的回归)仅支持限定的 v8 只读查询，拒绝该显热工程。衔接 AF4，Q1 暂缓。

- [流程工况研究与优化](../topics/engineering/flowsheet-studies.md)归入 P7 远期规划，固定拓扑参数扫描、候选复算与可选代理模型筛选均未排期，不依赖 AI。
- [装置工程与数字孪生](../architecture/simulation-platform.md#装置工程与数字孪生愿景)按 DT0—DT4 分期，DT0 可选的图纸辅助建模未排期。

### 后续事项

- [ ] 功能完善、准备发布并转长期维护时，集中开发 Windows / Linux 兼容，验收原生键盘、保存与输出。macOS 已验远距定位、流股点选与平移、复算受阻后取消和撤销出口修复、Flash 端口恢复。
- VoiceOver 后置，实窗先告知。本机无 Windows / Linux UTM。
- 插件运行时、具体许可政策、公共 API 与完整报告继续按独立规划推进。

## 当前能力基线

- 受控流程覆盖无回路示例、固定温压分块回流、仿射联立、物料 EO 正向／单比例反算及固定压力单气相显热回流。计划、运行、保存重开与审阅已接通，采纳按方法显式执行。
- Studio 主路径覆盖 Home、物性、独立设备、流程图、流程运行和流程结果。独立设备支持尺寸、逐行校核及有限矩阵 CSV / JSON。
- Rust Core 与 `.NET 10` 适配层保持隔离；CAPE-OPEN / COM 语义不进入 Rust Core。
- Studio 主路径使用演示物性、常热容显热和简化单元。PR76 编辑区支持建图、选包、组分、进料与加热器改参、联合撤销及保存重开。计算使用 CLI v17 或 egui 只读页。各入口适用范围见[热力学模型](../thermo/mvp-model.md#职责与实际实现)和[工程版本与能力兼容矩阵](../topics/project-lifecycle-storage.md#工程版本与能力兼容矩阵)。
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
- 阶段收口或跨模块治理在 macOS / Linux / CI 用 `./scripts/check-repo.sh`，Windows 用 `pwsh ./scripts/check-repo.ps1`。
- `check-repo` 检查治理、文本、格式、严格 Clippy 和测试并计时。稳定主线 CI 走 [ADR](../adr/0001-branch-and-pr-governance.md) 的完整门禁。
- `adapters/reference/` 保留上游编码、BOM 和换行格式。
- 重要验证若受沙盒权限、restore、project reference 或 native 装载限制，先告知用户，再申请最小范围宿主复验。

- [12 月 23 日 PR76 建图](../devlogs/2026-12/2026-W52.md#2026-12-23-pr76-空白建模与重开)、[本机选包](../devlogs/2026-12/2026-W52.md#2026-12-23-pr76-本机选包与组分配置)和[规格与联合撤销](../devlogs/2026-12/2026-W52.md#2026-12-23-pr76-规格与联合撤销)已通过离屏和磁盘回归。
- [12 月 23 日 macOS 只读复算](../devlogs/2026-12/2026-W52.md#2026-12-23-macos-只读复算实窗验收)已验原生选包、取消重算、诊断和重开，关键流股与 CLI v17 一致。
- [12 月 23 日共享运行与只读会话](../devlogs/2026-12/2026-W52.md#2026-12-23-pr76-共享运行与只读会话)无窗口覆盖同路径换包、取消和迟到回执。
- [12 月 23 日共享运行审计](../devlogs/2026-12/2026-W52.md#2026-12-23-共享运行审计与工作台讨论)补验同一工程的桌面读取、改热负荷与两类缺参。仅为无窗口基线。
- [12 月 22 日样例验证](../devlogs/2026-12/2026-W52.md#2026-12-22-d3-泡点对照与可运行样例)覆盖 `525daeda` 加四组分样例与非法区间回归。上一批见[回流验证](../devlogs/2026-12/2026-W52.md#2026-12-22-d3-回流复验与原表查证)。
- 先前的[12 月 19 日全仓与纯 CLI 全套](../devlogs/2026-12/2026-W51.md#2026-12-19-日终复核)、[12 月 20 日 PR76 切片](../devlogs/2026-12/2026-W51.md#2026-12-20-pr76-v4-工程能力共享执行入口与只读-cli-v17d1-s2)保留在各自版本下。
- 大图、首页与 C2-A 工程重放见 [W45](../devlogs/2026-11/2026-W45.md)。

## 当前范围控制

- 有限物料方程任务已接入；完整多策略流程、动态与瞬态仍按后续切片审定；历史 MVP 非目标不构成永久排除。第三方 CAPE-OPEN、完整 Thermodynamics PMC 与通用 CFD 耦合按相应专题和需求评估。
- 控制面、账户登录、完整报表和安装器按实际需求与前置条件安排，不同时作为默认开发主线。设备工程已进入独立规划，尺寸 / 设计 / 校核不等于机械规范或制造认证；当前模型无对应工业精度承诺。
- Tag、发布和部署按各自验收与发布流程推进。
- Rust Core 不承载 COM 语义；新增抽象需服务真实领域职责与维护收益。

## 更新规则

- 本文只维护现状、优先级、临时基线与暂缓项；稳定文档导航统一见 [AGENTS.md](../../AGENTS.md) 与 [docs/README.md](../README.md)。
- 协作规则归协作指南，领域细节归专题，过程与命令证据归周志或记录；最新周志见 [W52](../devlogs/2026-12/2026-W52.md)。
- 先更新专题或治理文档，再同步这里的摘要。
