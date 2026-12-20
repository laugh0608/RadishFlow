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
| 文档分类、索引和篇幅 | [docs/README.md](docs/README.md) |
| 外部参考与许可边界 | [docs/architecture/open-source-references.md](docs/architecture/open-source-references.md)、根 `LICENSE` |

## 协作与推进规则

- **开工保护脏工作区**：开工先查 `git status`，保护用户与并行协作者的现有修改，基线与描述不符先报告。
- **生命周期只读降级**：若 `docs/status/current.md` 标注 `PAUSED`、`FROZEN` 或 `MAINTENANCE`，默认锁定只读，直至用户明确解除。
- **两级方案确认**：审阅或诊断保持只读；需求明确且不触及架构、阶段边界、接口契约、安全、依赖或热力学/许可边界时直接实施。
- **高风险先查证再确认**：存在实质歧义或触及上述高风险边界时，先完成独立只读查证，再一次性集中列出方案与待确认项。
- **子代理分工**：允许自主使用只读调研/审阅子代理；并发写入型子代理须明确文件分工并指定单一整合者。
- **私有仓查证与降级**：涉及工程方法、物性数据、参考软件或商业验收时，先查本地 `RadishFlowResearch/` / `RadishFlowCommercial/` 并按[资料使用规则](docs/development/private-research-resources.md)区分来源与许可；无权读取时明确标注“未核查（私仓不可访问）”，仅基于公开证据推进。
- **原子工作流包与防 AI 噪音**：未要求提交时只交付本地差异与验证结果；用户可一次授权整条“精确提交 → 推 dev → PR → 合入 master/main → 快进回流 dev”原子流；默认不将 push、PR 或部署作为下一步建议或反复追问。

## 操作与授权边界

### 可直接执行

- 受托范围内的代码、文档与配置读写。
- `cargo check`、`cargo test`、`cargo fmt --check`、`cargo clippy --workspace --all-targets`。
- 仓库治理与文本检查脚本、只读 Git 操作。

### 须事前说明并取得当次授权

（以下操作须事前说明目标、命令、副作用或时长，历史记录不延续授权。）

- 实窗 / GUI 或 `cargo run` 检查（事前说明命令、时长与停止方式）。
- COM 注册/反注册、证书、系统注册表等本机环境写入。
- 联网操作，或修改依赖与 lockfile（如 `cargo add`、`cargo update`、`dotnet add package`）。
- 打包、发布、安装与远端写入（push、创建 PR、Release、修改仓库设置）。
- 沙盒受限导致必要构建或测试失真时，可在告知后申请最小范围提权，不扩大授权。

### 默认不执行 / 严禁

- 严禁未授权自动 `git commit`、改写共享历史，或使用 `reset` / `checkout` / 清理覆盖脏工作区。
- 严禁编造不可访问的私仓数据，或将私有原始资料带入公开仓与打包产物。
- 严禁通过删除断言、静默吞错或放宽检查来掩盖失败与漂移。
- 严禁未经授权跨工作区修改外部参考仓或整包迁入外部代码。

## 本项目长期边界与领域红线

- **平台定位**：以 Rust Core、可替换桌面客户端与 `.NET 10` CAPE-OPEN / COM 适配层构建可扩展流程模拟平台；从稳态起步，长期覆盖动态与瞬态（见 `docs/architecture/simulation-platform.md`）。
- **控制面隔离**：私有控制面与公共构建、本地计算保持隔离。
- **SI 基本单位**：全链路统一使用 SI 基本单位——温度 K、压力 Pa、摩尔流量 mol/s。
- **Rust 禁 COM**：Rust Core 严禁引入 COM 语义或类型；CAPE-OPEN / COM 语义只留在 `.NET` 适配层。
- **`rf-model` 边界**：`rf-model` 只承载对象模型，不提前承载求解策略或 COM 语义。
- **公私仓隔离**：保持公开仓与 `RadishFlowResearch/`、`RadishFlowCommercial/` 严格隔离。
- **外部参考边界**：`CapeOpenCore` 与 `DWSIM` 仅作语义、架构与测试参考，不跨工作区修改，不整包迁入代码。
- **实现质量与拆分**：优先根因治理、类型系统、结构化错误与清晰模块边界，拒绝字符串标记、全局状态、吞异常或多层 fallback；单源码文件接近 1500 行时按职责拆分。
- **验证与文档同步**：按风险分层验证并核对 `docs/status/current.md` 基线；架构、接口、项目格式或规则变更须同步更新 `docs/` 真相源。

## Git、验证与高频命令

- **常态开发与分支**：常态串行任务直接在 `dev` 开发（`dev` 不启用 branch protection，普通 push 不触发 CI），不自动创建临时分支或 worktree；隔离、并行写入、高风险改动或外部贡献使用 `agent/<topic>` 或对应主题分支，细则见 [ADR 0001](docs/adr/0001-branch-and-pr-governance.md)。
- **主线 PR 与回灌底线**：`master` / `main` 只通过 PR 合并（允许 merge / rebase，禁用 squash）；合并到 `master` / `main` 后须先将最新主线回灌并推送到 `dev`（可快进优先 fast-forward，禁止使用 rebase、reset、force push）。
- **提交规范**：遵循 Conventional Commits，按可审阅主题拆分，不添加 AI 协作者署名。

```sh
./scripts/check-repo.sh
./scripts/check-text-files.sh
bash scripts/check-doc-size.sh --include-advisory --fail-on-exceeded
cargo run --locked --quiet --target-dir target/xtask -p xtask -- check-repository-governance
```

## 入口文件维护

- 仅跨任务、跨阶段且必须在读取专题前生效的长期约束写入 `AGENTS.md`；阶段状态、临时门禁与历史流水归 `docs/`。
- `CLAUDE.md` 保持精确 3 行 `@AGENTS.md` 指针模板，不复制正文。
- 入口文件硬上限为 `300 行 / 20 KB`（`scripts/check-doc-size.sh` 强制上限 `8000` 字符）。
