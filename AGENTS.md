# RadishFlow 协作约定

本文件与 [RadishIntelligence/.github `agent-policy/v1`](https://github.com/RadishIntelligence/.github/tree/main/agent-policy/v1) 对齐，且**单仓完全自包含**（单仓会话启动时无需跨仓读取外部文件）。仓库专属边界与例外以本文及 `docs/` 为准。

## 称呼、语言与基本原则

- 对话开始或结束总结时称呼项目所有者为 `萝卜SAMA`。
- 默认使用简体中文讨论、说明与编写文档；代码、命令、路径、配置键、类型名和接口名保留原文。
- `docs/` 是正式文档源；当前状态、优先级、临时门禁与“当前不做”只读 `docs/status/current.md`。
- 按任务路由读取最少相关文档，不默认展开整篇周志、历史草案或归档记录。
- 项目所有者当次明确要求优先于默认流程，但触及架构、接口、热力学、许可或运行时边界时须先确认。
- 严格区分设计、实现、静态检查、合成测试、实机验证以及已提交/已推送/已发布状态；结论不得超过本轮证据，严禁删断言、静默吞错或放宽检查掩盖漂移。

## 任务文档路由

| 任务 | 优先读取 |
| --- | --- |
| 当前状态、优先级、临时门禁、下一步 | [docs/status/current.md](docs/status/current.md) |
| 功能范围、阶段目标、非目标 | [docs/topics/README.md](docs/topics/README.md)、[docs/mvp/scope.md](docs/mvp/scope.md) |
| 仓库分层与 App 边界 | [docs/architecture/overview.md](docs/architecture/overview.md)、[docs/architecture/app-architecture.md](docs/architecture/app-architecture.md) |
| 命名、抽象和实现风格 | [docs/development/code-style.md](docs/development/code-style.md) |
| Agent 协作、操作授权、验证与文档归位 | [docs/development/agent-collaboration.md](docs/development/agent-collaboration.md) |
| 私有工程资料、参考软件与商业验收 | [docs/development/private-research-resources.md](docs/development/private-research-resources.md) |
| CAPE-OPEN / COM 边界与验证 | [docs/capeopen/boundary.md](docs/capeopen/boundary.md)、[docs/capeopen/pme-validation.md](docs/capeopen/pme-validation.md) |
| 分支、PR、合并与回灌治理 | [docs/adr/0001-branch-and-pr-governance.md](docs/adr/0001-branch-and-pr-governance.md) |
| 文档分类与索引 | [docs/README.md](docs/README.md) |
| 文档编写标准、篇幅、元数据与 A/B/C 同步 | [docs/STANDARDS.md](docs/STANDARDS.md) |
| 外部参考与许可边界 | [docs/architecture/open-source-references.md](docs/architecture/open-source-references.md)、根 `LICENSE` |

## 协作与推进规则

- **开工保护脏工作区**：开工先查 `git status`，保护用户与并行协作者的现有修改，基线与描述不符先报告。
- **项目生命周期口径**：以 `docs/status/current.md` frontmatter 的 `projectLifecycle` 为准（`active` 持续迭代、`maintenance` 观察维护且不停止迭代、`paused` 外部阻塞暂缓、`frozen` 整仓只读）。**仅 `frozen` 锁定整仓只读**；`maintenance` / `paused` 期间仓库治理、文档维护、缺陷修复与所有者安排的新功能照常推进，且**不得因发布正式版或阶段收口自行切换生命周期**。
- **两级方案确认**：审阅或诊断保持只读；需求明确且不触及架构、阶段边界、接口契约、安全、依赖或热力学/许可边界时直接实施。
- **高风险先查证再确认**：存在实质歧义或触及上述高风险边界时，先完成独立只读查证，再一次性集中列出方案与待确认项。
- **带建议提问**：遇到无法确定、需要项目所有者决策的事项时，提出问题的同时须附带推荐方案或建议及简短理由。
- **私有仓查证与降级**：涉及工程方法、物性数据、参考软件或商业验收时，先查本地 `../Private/RadishFlowResearch/` / `../Private/RadishFlowCommercial/` 并按[资料使用规则](docs/development/private-research-resources.md)区分来源与许可；无权读取时明确标注“未核查（私仓不可访问）”，仅基于公开证据推进。
- **原子工作流包与防 AI 噪音**：未要求提交时只交付本地差异与验证结果；用户可一次授权整条“精确提交 → 推 dev → PR → 合入 master/main → 快进回流 dev”原子流；默认不将 push、PR 或部署作为下一步建议或反复追问。

## 子代理调度

- 默认由主代理独立完成任务；仅当存在边界清晰、低耦合、可并行或适合独立验证的子问题时，才派发子代理。任务难度本身不是增派子代理的理由，难而耦合紧密的工作由主代理亲自推进。
- 每个子代理只承担一个明确的交付物，派发时说明目标、范围、输出格式和停止条件；需要写文件时，各子代理的写入范围不得重叠。
- 控制规模：简单任务不派；一般任务允许派 1～2 个；确有多个独立子问题时再并行派发 3～4 个，单轮任务最大并发不超过 5 个，如需更大并发可向用户申请增派；非用户明确要求不做多层嵌套。
- 子代理只回传结论、关键证据（文件路径与行号、命令或测试结果）、不确定性和未完成项；不回传原始日志、大段代码和探路过程。
- 主代理负责汇总、决策、写回和最终验收；子代理的结论须核对关键证据后方可采信。

## 操作与授权边界

### 可直接执行

- 受托范围内的代码、文档与配置读写。
- `cargo check`、`cargo test`、`cargo fmt --check`、`cargo clippy --workspace --all-targets`。
- 仓库治理与文本检查脚本、只读 Git 操作。
- **离线 xtask 免确认白名单**：仅限本仓 `cargo run --locked -p xtask --` 执行 `check-text-files`、`check-private-resources`、`check-repository-governance`、`validate-workspace` 或 `check-repo`。包括对应的仓内检查脚本及已授权提交自带的检查钩子。使用 `CARGO_NET_OFFLINE=true` 覆盖子进程，单层 Cargo 调用也可用 `--offline`。仅允许现有检查参数和本地引用。缺缓存时停止，不自动联网或改锁文件。该例外只免除上述检查的 `cargo run` 确认，不授权提交或其他副作用。

### 须事前说明并取得当次授权

（以下操作须事前说明目标、命令、副作用或时长，历史记录不延续授权。）

- 实窗 / GUI 或白名单以外的 `cargo run` 检查（事前说明命令、时长与停止方式）。
- COM 注册/反注册、证书、系统注册表等本机环境写入。
- 联网操作，或修改依赖与 lockfile（如 `cargo add`、`cargo update`、`dotnet add package`）。
- 打包、发布、安装与远端写入（push、创建 PR、Release、修改仓库设置）。
- 沙盒受限导致必要构建或测试失真时，可在告知后申请最小范围提权，不扩大授权。

### P0 不可逾越红线

- 严禁未授权自动 `git commit`、改写共享历史，或使用 `reset` / `checkout` / 清理覆盖脏工作区。
- 严禁编造不可访问的私仓数据，或将 `../Private/RadishFlowResearch/` / `../Private/RadishFlowCommercial/` 私有原始资料带入公开仓与打包产物。
- 严禁在 Rust Core 引入 COM 语义/类型，或在全链路偏离 SI 基本单位（K / Pa / mol/s）。
- 严禁通过删除断言、静默吞错或放宽检查掩盖失败与漂移，或未经授权跨工作区修改外部参考仓/整包迁入其代码。

## 本项目长期边界与领域红线

- **平台定位**：以 Rust Core、可替换桌面客户端与 `.NET 10` CAPE-OPEN / COM 适配层构建可扩展流程模拟平台；从稳态起步，长期覆盖动态与瞬态（见 `docs/architecture/simulation-platform.md`）。
- **控制面隔离**：私有控制面与公共构建、本地计算保持隔离。
- **SI 基本单位与层隔离**：全链路统一使用 SI 基本单位（温度 K、压力 Pa、摩尔流量 mol/s）；CAPE-OPEN / COM 语义只留在 `.NET` 适配层。
- **`rf-model` 边界**：`rf-model` 只承载对象模型，不提前承载求解策略或 COM 语义。
- **公私仓与外部参考边界**：公开仓与 `../Private/RadishFlowResearch/`、`../Private/RadishFlowCommercial/` 物理隔离；`CapeOpenCore` 与 `DWSIM` 仅作语义、架构与测试参考。
- **验证与真相源**：按风险分层验证并核对 `docs/status/current.md` 基线；架构、接口、项目格式或规则变更须同步更新 `docs/` 真相源。

## Git、验证与高频命令

- **按风险分层验收**：文档与小改动做相关静态检查和定向验证，常规功能做专项测试、格式与 Clippy，跨模块改动或阶段收口按[当前验证基线](docs/status/current.md#当前验证基线)做完整检查。提交本身不触发全仓回归，保留钩子和 CI 门禁。

- **常态开发与分支**：常态串行任务直接在 `dev` 开发（`dev` 不启用 branch protection，普通 push 不触发 CI），不自动创建临时分支或 worktree；隔离、并行写入、高风险改动或外部贡献使用 `agent/<topic>` 或对应主题分支，细则见 [ADR 0001](docs/adr/0001-branch-and-pr-governance.md)。
- **主线 PR 与回灌底线**：`master` / `main` 只通过 PR 合并（允许 merge / rebase，禁用 squash）；合并到 `master` / `main` 后须先将最新主线回灌并推送到 `dev`（可快进优先 fast-forward，禁止使用 rebase、reset、force push）。
- **机械兜底与规范**：提交卫生（Conventional Commits）与 AI 署名由 `.githooks/commit-msg` 强制拦截；文本格式、文档体量、链接与仓库治理由下方检查脚本兜底，代码风格与拆分见[代码风格](docs/development/code-style.md)，架构图同步见[协作规则](docs/development/agent-collaboration.md#架构进度图同步)。
- **目录结构**：遵守[目录结构门禁](docs/development/toolchain-and-validation.md#目录结构门禁)。提交及推送由钩子增量检查，PR 与手动 Release 用 `bash .radish-layout/check.sh --audit` 全量检查。
- **单文件体量门禁**：单文件源码与文档体量由 `.radish-size/check.sh`（`.radish-size/policy.tsv`）在 Git 钩子与 CI 强制约束（行数、UTF-8 字节数、最长单行与非空行平均字节数四维硬上限；存量超标文件只许缩小或持平，禁止压成长行规避）。

```sh
CARGO_NET_OFFLINE=true ./scripts/check-repo.sh
CARGO_NET_OFFLINE=true ./scripts/check-text-files.sh
bash scripts/check-doc-size.sh --include-advisory --fail-on-exceeded
CARGO_NET_OFFLINE=true cargo run --locked --quiet --target-dir target/xtask -p xtask -- check-repository-governance
```

## 入口文件维护

- 仅跨任务、跨阶段且必须在读取专题前生效的长期约束写入 `AGENTS.md`；阶段状态、临时门禁与历史流水归 `docs/`。
- `CLAUDE.md` 保持精确 3 行 `@AGENTS.md` 指针模板，不复制正文。
- 入口文件硬上限为 `300 行 / 20 KB`（`scripts/check-doc-size.sh` 强制上限 `8000` 字符）。
