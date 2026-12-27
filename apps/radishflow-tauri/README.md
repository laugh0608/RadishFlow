# RadishFlow · macOS 单窗口原型

[工作台 03 接入评审](../../docs/architecture/studio-workbench-03-comparison.md#tauri-2-接入评审)给出阶段范围。[共享会话](../radishflow-studio/src/pr76_workbench/mod.rs)持有工程、规格、任务和保存权限。客户端只呈现合成样例，保留原 Studio 和 CLI 入口。

## 构建边界

- 本目录管理 npm 清单和锁文件。`src-tauri/` 使用独立 Cargo 工作区、锁文件与目标目录。根目录的 `cargo test --workspace` 不包含此原型。
- 仅以路径依赖复用关闭默认特性的 Studio 库。不得在根工作区引入 Tauri、前端构建步骤或桌面特性。普通验证不启动 WebView 或 Vite 服务。
- 编译产物、依赖目录、生成的权限 schema 及本地环境文件均不入库。仓库根 `Cargo.lock` 保持不变。
- 本机基线为 Apple Silicon、Rust 1.96.0、Node 24.16.0、npm 11.13.0。原型不参与 Studio 打包、签名或发布。

## 固定版本和许可记录

直接依赖分别见 [Cargo.toml](src-tauri/Cargo.toml) 与 [package.json](package.json)，解析结果见 [Cargo.lock](src-tauri/Cargo.lock) 与 [package-lock.json](package-lock.json)。以下按本次下载的包元数据记录。项目代码及 Studio 沿用[仓库许可](../../LICENSE)。

| 范围 | 版本 | 许可标识 |
| --- | --- | --- |
| Rust 宿主 | tauri 2.13.1、tauri-build 2.8.1、tauri-plugin-dialog 2.9.0 | MIT OR Apache-2.0 |
| 序列化 | serde 1.0.228、serde_json 1.0.149 | MIT OR Apache-2.0 |
| JS 桥与本地 CLI | @tauri-apps/api 2.13.0、@tauri-apps/cli 2.13.1 | Apache-2.0 OR MIT |
| 前端 | react 和 react-dom 19.3.1、@types/react 19.3.4、@types/react-dom 19.3.0 | MIT |
| 构建 | vite 8.4.6、@vitejs/plugin-react 6.4.0 | MIT |
| 类型检查 | typescript 6.0.3 | Apache-2.0 |

Cargo 用 resolver 3 按 Rust 1.96 解析，锁定 cargo-platform 0.3.3。macOS 使用 block2 0.6.2，未沿用根工作区针对 block 0.1.6 的补丁。Studio 库仍传递引入 reqwest，原型不调用控制面。dialog 传递引入文件插件，页面无此权限。

[隔离测试](scripts/isolation.test.mjs)列出 Apple Silicon 依赖元数据中含 MPL-2.0 的条目。Rust 侧有 cssparser、cssparser-macros、dtoa-short、option-ext 与 selectors，前端构建侧有 lightningcss 及平台包。当前只作本机开发。分发前需按实际产物、平台和修改情况复核完整传递依赖、许可文本、声明及源码提供要求。

## 本机复现

在本目录操作。首次获取依赖需联网授权，分别执行 `npm ci --ignore-scripts --no-audit --no-fund` 与 `cargo fetch --manifest-path src-tauri/Cargo.toml --locked --target aarch64-apple-darwin`。缓存齐备后执行下列离线验证。先生成图标和前端资源，再编译 Rust。

```sh
npm ci --offline --ignore-scripts --no-audit --no-fund
npm test
npm run build
cd src-tauri
cargo fmt --check
cargo test --offline --locked
cargo clippy --offline --locked --all-targets --all-features -- -D warnings
cargo build --offline --locked
```

### 普通窗口

在本目录获准后运行 `src-tauri/target/debug/radishflow-tauri`。每次启动在 macOS 应用数据目录 `~/Library/Application Support/org.radishflow.workbench/sample-<时间戳>/` 准备一套合成样例。选择物性包时在默认目录按住 ⌘，同时选取 `full-manifest.json` 和 `full-payload.json`，核对候选后点击“确认并计算”。取消选择保留原绑定。只可保存当前 `acyclic.rfproj.json` 副本。关窗时选择返回、放弃或保存。副本保留在磁盘，下一次启动使用新副本。

### 脚本化实窗

需单独获准开窗。以下命令从本目录执行，使用临时三文件副本。脚本只在带 `native-smoke` 特性、启用调试断言并指定环境变量时启动自检。自检后重新构建普通二进制。

```sh
cargo build --manifest-path src-tauri/Cargo.toml --locked --offline --features native-smoke
node scripts/native-smoke.mjs
cargo build --manifest-path src-tauri/Cargo.toml --locked --offline
```

[自检](scripts/native-smoke.js)通过真实页面点击选包、确认与保存，检查未获授权的改标题命令被拒绝、35 kW 气液出口读数、新视图保留原会话和结果、关窗返回及再次关闭。仅选择器回调由宿主代选固定文件，人工选择、取消和系统退出仍待验。正常结束释放临时副本。[启动脚本](scripts/native-smoke.mjs)在 45 秒后只停止本轮子进程并报告失败，强制停止可能留下临时副本。
