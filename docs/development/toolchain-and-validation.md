---
maintenance: normative
---

# Rust 工具链与仓库验证细则

用途：说明 RadishFlow 的本地与 CI 验证归属、耗时统计口径、Rust 工具链锁定策略与跨平台兼容性检查流程。

读者：维护者、贡献者及需要执行验证、调整测试或升级工具链的 Agent。

不包含：通用协作流程、授权边界、当前阶段具体工具链版本号或最近验证通过记录（这些内容分别见 [Agent 协作与执行规则](agent-collaboration.md) 与 [当前状态](../status/current.md)）。

## 验证成本与唯一归属

- 本地 `check-repo` 按治理、文本、格式、严格 Clippy、workspace 测试执行；Clippy 覆盖相同 workspace 的全部 targets，默认入口不再重复执行独立 `cargo check`。保留原默认 feature 与 doc-test 覆盖，不以 `--all-features` 代替不同配置。显式跳过 Clippy 时仍先执行 `cargo check`，但只能报告局部验证。
- 本地 `check-repo` 和 CI 的 `validate-workspace` 使用 `cargo run --locked --quiet --target-dir target/xtask -p xtask -- ...` 启动检查工具。子命令仍在原 workspace target 中验证，避免 Windows 锁定运行中的 `xtask.exe` 干扰集成测试重建。PR 规划、独立治理和文本检查的工作流命令使用默认构建目录。
- 入口报告各阶段通过 / 失败及耗时、调用总耗时；计时从 `xtask` 启动开始，不含最外层 Cargo 构建它的时间，也不把缓存下实测当作冷构建或 CI 承诺。中断不形成通过结论。
- CI 中治理、文本与格式归 `Repo Hygiene`。各平台通过 `validate-workspace --skip-format` 运行 Clippy 与测试，单独通过不代表完整仓库检查。
- 文档篇幅及分类回归独立于本地 `check-repo`。按 [PR 工作流](../../.github/workflows/pr-check.yml)复验时，另跑 `bash scripts/check-doc-size.sh --include-advisory --fail-on-exceeded` 和 `bash scripts/test-doc-size.sh`。手动 Release 的差异见 [ADR 0001](../adr/0001-branch-and-pr-governance.md#pr-检查的影响范围2026-10-26)。
- 文档分类回归在 macOS 本地只运行 Bash 扫描器，通过即满足本机要求。CI 和其他平台在 `pwsh` 可用时用同一批临时样本复核 PowerShell 扫描器，缺失时报告跳过。
- PR 选择与聚合由 `xtask` 维护。`dev` 按整个 merge-base 差异路由；稳定主线和手动 Release 仍完整验证。具体范围见 [ADR 0001](../adr/0001-branch-and-pr-governance.md)。不缓存验证结论、不增加自动重试或跨 revision 接续。
- 测试数量不能代替成本和覆盖分析；先量化慢用例、fixture 与跨层断言的职责，再收敛确实冗余的组合。领域边界、存储恢复、互操作及真实进程契约不因瘦身而删除。

## 目录结构门禁

[目录检查器](../../.radish-layout/check.sh)和[策略](../../.radish-layout/policy.tsv)随仓库分发。仓库根目录运行 `bash .radish-layout/check.sh --audit` 检查 Git 索引与本地嵌套仓。提交钩子使用 `--staged`，推送钩子将同一组引用分别传给资产、体量和目录检查。PR 和手动 Release 在 Repo Hygiene 中做全量目录审计。

- 正式源码按领域组织，协议分派集中维护版本号。技术选型放在 `experiments/`，说明转正或移除条件。个人运行配置留在本地。
- 根工作区的 `third_party/rust/block/` 是构建补丁，须随仓保留。公开构建与门禁不读取仓外私有资料或参考源码。
- 升级家族 `layout-policy/v1` 时核对脚本 SHA-256 和策略版本。确需过渡时，逐条写明规则、限定路径、原因和退出条件。

## 单文件体量门禁

[体量脚本](../../.radish-size/check.sh)按文件类别检查行数、UTF-8 字节数、最长单行字节数和非空行平均字节数。平均值在至少 20 个非空行时参与检查。新增文件须满足适用的预算，已有文件仍超限的指标不得比父版本增加。采用基线见[仓库策略](../../.radish-size/policy.tsv)。外部参考工程已迁出，原目录豁免已移除。

- 提交前用 `bash .radish-size/check.sh --staged` 核对暂存内容。启用 [Git 钩子](../adr/0001-branch-and-pr-governance.md#二进制资产门禁)后，提交与推送前分别检查暂存区和待推提交。
- [PR 工作流](../../.github/workflows/pr-check.yml)用 `bash .radish-size/check.sh --range <base> <head>` 逐笔检查策略采用基线之后的新增提交。合并前修小最终版本不能消除中间提交的超限。
- 这项检查独立于 Markdown 字符数、二进制资产策略和 `check-repo`。文档要同时满足各自适用的限制。

## Rust 工具链与锁定依赖

- `Cargo.toml` 的 workspace `rust-version` 声明仓库选择支持的最低 Rust 版本；它不是对“理论上最老能编译的版本”的探测结果。未在候选低版本运行完整验证前，不下调声明或承诺兼容。
- `rust-toolchain.toml` 固定日常验证工具链到具体补丁版本；`PR Checks` 与 `Release Checks` 中所有 Rust setup 使用同一版本。当前数值和验证证据见 [当前状态](../status/current.md)。本机可用 `rustup show active-toolchain` 排查环境变量或目录 override，不能只凭配置文件判断实际运行版本。
- 正式 Rust 构建、测试、clippy 和 CI 的 `xtask` 入口使用 `--locked`，锁文件需要变化时直接失败；该选项允许下载已有锁定版本，不等于离线。依赖缓存齐全时可设置 `CARGO_NET_OFFLINE=true` 复验。
- `.github/workflows/rust-compatibility.yml` 仅由 `workflow_dispatch` 手动触发，在 Linux amd64 和 Windows 上运行浮动 `stable` 的 `check-repo`；job 显式设置 `RUSTUP_TOOLCHAIN=stable`，让子命令也使用待评估工具链。它不进入 `Candidate Quality`，不自动更新基线、依赖或产物。
- 日常 PR 和发行前 Rust 检查使用 Linux amd64 与 Windows runner，另保留 Windows COM 与安装包作业。涉及 macOS 原生文件选择器、窗口接线或系统动态效果偏好时，在本机 macOS 复跑 `cargo test --locked --offline -p radishflow-studio studio_gui_shell::tests`。其他原生路径按相应专题补验，PR 记录宿主、提交和结果。需要核对 macOS 浮动 `stable` 时，在已安装该工具链的机器执行 `RUSTUP_TOOLCHAIN=stable ./scripts/check-repo.sh`。
- 维护工具链时，先用 `cargo metadata --locked --format-version 1` 核对锁定依赖及 `rust_version`，再在选定版本执行正式检查。依赖声明的最高版本只是下界线索；缺失声明、目标平台、features 和源码使用的语言特性都可能影响实际兼容性。
- 更新固定版本时，同步工具链文件、两个正式 workflow 和必要的最低版本声明；先通过本机正式基线，再通过对应 CI 验证其他平台。记录未执行的平台和运行态检查，不用 macOS 成功替代 Windows / Linux 或 `.NET` / COM 验证。
- 固定 Rust 和 `Cargo.lock` 用于复现编译器与 Rust 依赖组合；CI runner 镜像、系统库、Actions 引用和 `.NET` SDK 未全部固定，因此不承诺逐字节一致的构建产物。

字段与工具行为参考 [Cargo rust-version](https://doc.rust-lang.org/cargo/reference/rust-version.html) 和 [Rust toolchain Action](https://github.com/dtolnay/rust-toolchain)。
