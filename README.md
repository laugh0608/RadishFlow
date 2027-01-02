# RadishFlow

RadishFlow 是一个以 Rust 为计算核心的流程模拟平台。当前从稳态流程起步，长期覆盖设备设计与校核、动态、瞬态及多种求解组织方式。

## 当前定位

- Rust Core 提供本地计算。现行 Studio 桌面端使用 `egui`，[纯 CLI](docs/reference/headless-cli.md#构建与启动) 可独立构建。两种入口共用 [rf-app](docs/architecture/app-session-ownership.md) 的文档事务、撤销重做、输入校验、运行接收、结果资格和变量读取。
- Studio 的普通流程使用演示物性或限定的显热模型。[无回路 PR76 编辑](docs/topics/studio-main-workflow.md#可编辑工程实施与验收)支持从空白流程图开始，配置物性、编辑进料与加热器、撤销和保存。自动模式下补齐并应用输入即可计算。已保存的工程也可用 [egui 只读复算](docs/topics/studio-main-workflow.md#用随附工程只读复算)或 [CLI v17](docs/reference/headless-cli-v17.md) 执行。合成样例的验证范围见[热力学模型](docs/thermo/mvp-model.md)。
- [Tauri 2 工作台](experiments/radishflow-tauri/README.md)是独立构建的桌面候选。macOS 已用四组分合成工程验证建模、保存重开、分支复算、温度与气量反算、只读变量浏览及[同次双流股对照](docs/architecture/studio-workbench-03-modeling.md#同次双流股对照)。
- `.NET 10` 专职适配自有 CAPE-OPEN Unit Operation PMC，当前不加载第三方模型。Rust Core 不处理 COM，跨语言边界只允许句柄、基础数值、UTF-8 字符串和 JSON。
- [D3 基础真实物性库](docs/thermo/pr76-evidence.md#d3-公开轻烃包准备)计划在公开仓免费、开放、离线提供。首批用甲烷、乙烷、丙烷和正丁烷跑通 PR76 流程。目前随附的四组分包使用合成参数，真实包和使用条款尚未交付。
- 后续高级物性方法、大规模组分库、商业参数和专有算法归[私有商业仓与项目后端加密库](docs/architecture/commercial-boundary.md#基础真实物性库与私有扩展)。[私有控制面](docs/topics/platform/control-plane-service.md)独立规划，公开构建与本地计算无需 Go。

## 当前状态入口

- [当前阶段、当前重点、当前验证基线和下一步建议](docs/status/current.md)
- [文档总索引](docs/README.md)
- 协作规则入口：[AGENTS.md](AGENTS.md)、[CLAUDE.md](CLAUDE.md)
- [开发与贡献指南](CONTRIBUTING.md)
- [社区交流规范](CODE_OF_CONDUCT.md)
- [漏洞私下报告与处理边界](SECURITY.md)

## 快速开始

初次使用请从 [Studio 启动指南](docs/guides/studio-quick-start.md) 和[首次求解](docs/guides/run-first-flowsheet.md)开始。开发环境使用 `rust-toolchain.toml` 和 `Cargo.lock` 固定工具链与依赖。版本见[当前状态](docs/status/current.md)，本地检查和 CI 范围见[工具链与验证细则](docs/development/toolchain-and-validation.md)。

默认仓库级验证入口：

```powershell
pwsh ./scripts/check-repo.ps1
```

```bash
./scripts/check-repo.sh
```

只检查文本编码与换行格式时：

```powershell
pwsh ./scripts/check-text-files.ps1
```

```bash
./scripts/check-text-files.sh
```

`check-repo` 默认执行仓库治理、文本、格式、严格 Clippy 和工作区测试。显式跳过 Clippy 时才单独执行 `cargo check`，这只覆盖部分验证。

## 文本与格式约束

仓库自有文本资产默认采用：

- `UTF-8` 无 BOM
- `LF` 换行
- 文件末尾保留换行

这些约束由 `.editorconfig`、`.gitattributes` 和 `xtask check-text-files` 共同保证。外部 CAPE-OPEN 参考工程已统一迁出至仓外相对路径 `../ThirdParty/RadishFlow/capeopen-reference/`，不纳入本仓源码与文本门禁。

## 仓库结构

- `apps/radishflow-studio/` 提供 Rust 桌面应用与纯 CLI
- [Tauri 2 原型](experiments/radishflow-tauri/README.md)独立构建，是后续桌面客户端的优先候选。现行 Studio 保留 egui
- `crates/` 包含 Rust 核心、无界面应用层、UI、求解与 FFI
- `adapters/dotnet-capeopen/`: `.NET 10` CAPE-OPEN / COM 适配层
- `docs/`: 架构、MVP、边界、周志与迁移文档
- `examples/`: 示例流程与 PME 验证样例
- `tests/`: 数值回归与互操作测试
- `scripts/` 包含仓库检查、COM 类型库生成、注册和打包脚本

## 关键文档

- [平台规划](docs/architecture/simulation-platform.md) · [路线图与阶段出口](docs/radishflow-mvp-roadmap.md) · [MVP 回归范围](docs/mvp/scope.md)
- [架构总览](docs/architecture/overview.md) · [桌面 App](docs/architecture/app-architecture.md) · [授权与资产](docs/architecture/auth-entitlement-architecture.md) · [CAPE-OPEN 边界](docs/capeopen/boundary.md)
- [分支与 PR 治理](docs/adr/0001-branch-and-pr-governance.md) · [版本与发布轨道](docs/architecture/versioning.md) · [周志](docs/devlogs/README.md)

## 许可

当前仓库采用自定义的 source-available 许可。默认允许阅读源码用于个人参考和学习，但不默认授予复制、分发、修改、衍生开发或商业使用权利。

完整条款见 [LICENSE](LICENSE) 文件。

产品问题、功能建议与代码贡献按项目流程评审；贡献授权和材料边界见 [CONTRIBUTING.md](CONTRIBUTING.md)。

## 参考仓库

- [CapeOpenCore](https://github.com/laugh0608/CapeOpenCore): 用于核对 CAPE-OPEN 接口、GUID、异常与注册语义
- [Radish](https://github.com/laugh0608/Radish): 当前用于参考 OIDC / Auth / Client Registration 能力的统一平台仓库
- [DWSIM](https://github.com/DanWBR/dwsim): 当前用于参考模块拆分、求解组织和自动化入口的工程经验，不直接迁移源码

## ❤️ 致谢

感谢所有为 RadishFlow 的开发、讨论、测试和改进提供帮助的朋友。

### GitHub 贡献者

[![RadishFlow 的 GitHub 贡献者](https://contrib.rocks/image?repo=laugh0608/RadishFlow)](https://github.com/laugh0608/RadishFlow/graphs/contributors)

### 其他协作者

以下以花名列出，感谢他们对项目的支持与帮助（排名不分先后）：

涛哥、宋工、吡翼双菲

> 以及QQ群里的兄弟姐妹们～
