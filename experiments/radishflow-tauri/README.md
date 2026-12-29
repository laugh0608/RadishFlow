# RadishFlow · Tauri 2 macOS 单窗口原型

Tauri 2 是[后续桌面客户端的优先候选](../../docs/architecture/studio-ui-topic-plan.md#桌面设计与原型顺序)。本原型仍限 macOS 单窗口与 PR76 合成样例。[共享会话](../../apps/radishflow-studio/src/pr76_workbench/mod.rs)持有工程、规格、任务和保存权限。保留现有 Studio 与 CLI 入口。

[同工程七步对照](../../docs/architecture/studio-workbench-03-comparison.md#2c-双端七步对照)已覆盖 macOS 合成工程和五对保存件的 CLI v17 复算。[首轮实窗校准](../../docs/devlogs/2026-12/2026-W53.md#2026-12-28-tauri-2-实窗校准)后暂停详细对比，保留[可选采样](#可选性能采样)。继续在 `experiments/` 验证工作流。正式迁移与发布另审。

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

### 工作台 03 悬浮布局

按[03 精细稿](../../docs/architecture/designs/reviews/2026-12-26-studio-workbench-03-detail/workbench.html)还原全幅画布和三组顶部、三组底部控件。已做[离屏对照](../../docs/devlogs/2026-12/2026-W53.md#2026-12-29-工作台-03-悬浮布局)，并在 [macOS 普通 release 实窗](../../docs/devlogs/2026-12/2026-W53.md#2026-12-29-工作台-03-悬浮布局实窗验收)复验宽窄布局、画布操作、回图焦点、拼音输入和副本重开。

- 左上工程菜单显示当前副本目录、修订和未保存状态，提供保存、打开副本。左下 PR76 可选包、确认、查看指纹、组分及进料。「检查」也可进入。工程浏览器（B）按当前流程图列出单元和物流。
- 顶部可切换选择（V）、平移（H）、撤销、打开流股表（R）。受限样例禁用添加设备、连线、标注和重做。右上状态菜单可刷新快照、暂停或恢复。主按钮按真实状态查看草稿、检查、定位问题、取消、恢复或查看结果。
- 底部命令框（⌘K）支持查找对象、打开工程浏览器、物性包、流股表与帮助。建模助手显示本地提示。显示设置与关键值菜单可开关点阵。按 F 进入或退出专注，Esc 逐层关闭。文本编辑、组字和离开确认优先。
- 按 WebView 内容区核对 980 × 650、1280 × 768 和 1536 × 960。首次宽度至少 1120 且高度至少 680 时展开 E-101。窄于 1120 时左面板与右卡互斥。打开表格时两侧让位。检查浮条空隙可拖画布，开关面板和专注不覆盖手动平移。

### 工作台 03 对象查找与画布定位

[离屏回归](../../docs/devlogs/2026-12/2026-W53.md#2026-12-29-工作台-03-对象查找与画布定位)和 [macOS 普通 release 实窗](../../docs/devlogs/2026-12/2026-W53.md#2026-12-29-工作台-03-对象查找实窗验收)仅覆盖四组分样例。定位共用画布对象，按会话、视图、工程、类型和 ID 核对，不改输入、不触发计算或保存。

1. 按 B 打开工程浏览器，按位号、名称、类型或 ID 过滤四个单元和五股物流。输入 `Feed` 时 F-101 和 S-01 同名，点击或用 ↑ ↓ 选定再按 Enter。空输入回车定位首项。窄于 1120 时定位后收起浏览器。
2. 按 ⌘K 输入 `S-04` 或「气相产品」定位原流股。支持半角或全角斜杠前缀，最多显示六条建议。部分匹配如「产品」可按回车转到过滤后的工程浏览器。未知输入保留原文，不解析 `E-101 40 kW` 等改参指令。
3. 已定位的对象获焦并高亮，再按 Enter 才开规格或详情。无当前结果的流股只定位，不显示旧读数。查找会退出表格，不生成「返回原表」来源。放大至 300% 后平移，再定位同一对象，检查目标可见且手动倍率不变。

### 工作台 03 选择、回图与开卡

按[决策 01、07](../../docs/architecture/studio-workbench-03-audit.md#第一批交互决策)已验[离屏](../../docs/devlogs/2026-12/2026-W53.md#2026-12-29-工作台-03-选择回图与开卡)和 [macOS 实窗](../../docs/devlogs/2026-12/2026-W53.md#2026-12-29-工作台-03-选择回图与开卡实窗验收)。

1. 关闭属性卡，适配全图后双击 S-02 管线中点。首击高亮、聚焦、显示快捷条，倍率和管线位置不变。第二击打开 S-02 详情。窄窗放大到 300%，复查右缘 S-02 和出口 S-04，快捷条应避开第二击。
2. 单击设备选中，按 Enter、点快捷操作或双击开卡。首次居中，单击换卡位置不变。专注时缩窗，退出后重试。点 E-101 负荷标记选中输入值，点产品图符看流股详情。点空白取消选择，拖动保留选择。
3. [回图](#流股表与回图)只高亮并聚焦流股。自动适配恢复全图，手动倍率保留。用快捷条或详情卡返回原表。详情中按 Esc 退回选中态。

### 打开已保存副本

以下路径已通过[离屏回归](../../apps/radishflow-studio/src/pr76_workbench/tests/workflow/reopen.rs)和 [macOS 普通 release 实窗](../../docs/devlogs/2026-12/2026-W53.md#2026-12-29-tauri-2-保存副本实窗验收)。原生自检没有重开权限。

1. 确认初始样例的物性包，改 E-101 至 40 kW 并保存，记下左上工程菜单中的 `sample-<时间戳>`。退出，再启动。首页仍是新样例。
2. 从工程菜单点「打开已保存副本…」，先取消并检查当前工程未变。再从刚记下的目录选 `acyclic.rfproj.json`。目录只含这个工程和原配的两个包文件，每个文件最多 1 MiB。缺包或包不匹配时，补齐原配文件后再选。未保存的修改、待应用草稿或后台任务会阻止切换。
3. 在工程菜单核对新工作目录与「查阅中」。检查 40 kW、空撤销历史、无旧读数。在新目录选两个包文件并「确认物性包」。仍无计算结果。点「恢复自动计算」后核对 S-04、S-05 为 5.0713、4.9287 mol/s。
4. 改为 35 kW 并保存，重开新保存件，按上一步重新选包、确认并显式恢复。核对两股流量为 4.8785、5.1215 mol/s，最早的 40 kW 目录三份文件字节未变。每次重开都创建并保留独立副本，页面刷新仅重连原会话。

### 可选性能采样

默认关闭。离屏回归用上面的 `npm test` 和 `cargo test`，另在 `src-tauri/` 运行 `cargo test --release --offline --locked`。均无需启动窗口。

获准实窗校准后，在 `src-tauri/` 用 `cargo build --release --offline --locked` 构建普通版。对照组直接启动 `target/release/radishflow-tauri`。采样组只为该次进程设置 `RADISHFLOW_TAURI_TRACE`，指向独立临时目录内尚不存在的绝对文件路径。打开失败会报告并停用采样，不覆盖旧文件。不要和 `native-smoke` 合用。

正常关窗或按 ⌘Q，完成退出确认后检查 JSON Lines 末行 `end`、计数与 `complete`。没有末行或标记不完整的样本单列。采样器只核对消息和页面提交，窗口呈现及进程占用另测。详见[工作台 03 采样口径](../../docs/architecture/studio-workbench-03-comparison.md#tauri-2-最小采样)。

### 普通版验收

每轮记录构建、样例副本、操作方式和进程退出状态。只选择这次启动生成的文件，按下列顺序检查。

| 操作 | 应观察到的状态 |
| --- | --- |
| 打开原生文件面板，取消 | 回到待选择，修订 1，无计算读数 |
| 只选一份 JSON，或在两份中混入工程文件 | 报 `studio.pr76.sample_access`，无新候选、无路径泄露，仍可重选 |
| 选清单和载荷 | 显示 `synthetic-quaternary-v17`、版本、指纹和四个组分的 ID 匹配，确认前不计算 |
| 确认并计算，再重选并取消 | 35 kW，S-04 与 S-05 为 4.8785 和 5.1215 mol/s。重选取消后绑定、读数、修订与未保存状态保持 |
| 有未保存修改时关窗，重复请求并返回 | 只出现一次确认，返回后仍可操作，未写入工程 |
| 按 ⌘Q，返回，再从应用菜单退出并选保存 | 两次均先确认，保存后正常退出。复查工程副本中的包声明，清单、载荷及仓内原件不变 |

### 规格编辑

确认物性包后双击流程图的 E-101，切到 kW，输入 40，再切回 W。输入框应为 40000，流程图仍显示已应用的 35 kW。只改热负荷时按回车即可应用。收敛后 S-04 和 S-05 应为 5.0713 和 4.9287 mol/s。暂停后撤销，五股读数清空。恢复计算后回到原值。

双击 F-101，将进料温度改成 299 K 并点「应用规格」。检查 Cp 越界诊断，点「定位进料温度」，改回 330 K 并应用。此时仍暂停，需点「恢复自动计算」。在输入框外按 Esc 关闭属性卡，焦点回到图元。未应用草稿保留在当前会话，保存副本只写入已应用规格。

### 系统拼音与回车

点 E-101 负荷标记，保持 W，把草稿改成 `44`。用简体拼音在两数字之间输入 `e`。组字期间检查提示、单位切换及应用按钮，再按回车确认拼音。草稿应为 `4e4`，流程图仍为 35 kW，只有另按一次无修饰键的回车才应用 40 kW。另试 `ni` 后按 Esc 取消、按空格选词。取消应恢复原文，中文候选词只作为草稿接受数值检查。进料温度始终通过「应用规格」提交。

### 平移与缩放

- 拖动图中空白处平移。流程图获焦后按住空格也可从图元开始拖动。松开后双击 E-101 应正常打开设备。中键可直接拖动。
- 在 S-04 附近滚动，检查指针所指的图上位置保持稳定。Shift 加滚轮横移。图下方的减号和加号每次调整 25 个百分点，点百分比回到 100%，点「适配全图」按浮层剩余空间居中。100% 按稿内图元原尺寸显示，适配值可低于 50%。最右侧按钮切换专注模式。
- 流程图获焦后用方向键平移，按住 Shift 加大步长。`+`、`-` 调整倍率，`0` 或 Home 适配全图。把目标移到屏幕外，从流股表回图，检查读数标记可见、手动倍率不变、返回后仍聚焦原行。放大至 300%，定位 S-03 后按 Enter，从连接切到下游 V-101，检查位号完整露在卡片左侧。

### 流股表与回图

1. 应用 40 kW 后点「查看结果」或工具栏「流股表」。也可在输入框外按 R。切到「摩尔组成」，核对 S-04、S-05 的 `comp-a` 分别为 39.184365 和 4.318317 mol%。单击数值选行并高亮连线。⌘C 复制整格或拖选的片段。
2. 滚动到底表右下角。点位号、点「定位」、双击数据行或在数值格按 Enter 回图。直接点「返回原表」，再试一次回图后按 Enter 打开详情再返回。检查原行、位号焦点、页签及滚动位置。「展开」可看能量收支，在展开页对两股出口重复上述操作。
3. 在图中双击流股，再点卡片的「流股表」定位该行。点产品图符可直接看分相与组成。通过详情的「连接」切换设备时，检查焦点和高亮转移、旧返回入口消失。
4. 暂停后撤销热负荷。检查已打开的表保留五行，数值清空，旧位号禁用。另从图上撤销，检查原表入口失效。恢复计算后不能自动选回旧行。

### 取消计算

求解和接收前复核物性包时都可以点「取消计算」。取消后自动计算暂停，旧任务即使已经算完也不能回填读数。显示「取消中…」时仍可应用新规格，需等后台任务回收后再点「恢复自动计算」。只计算最后一次应用的规格。空闲时点「暂停自动计算」会保留当前有效读数。

四组分样例可能在点击前已完成。要稳定复现[第 07 步](../../docs/architecture/studio-workbench-03-comparison.md#2c-任务取消与迟到回执)，见下方自检的后两轮。

### 脚本化实窗

需单独获准开窗。以下命令从本目录执行，使用临时三文件副本。脚本只在带 `native-smoke` 特性、启用调试断言并指定环境变量时启动自检。自检后重新构建普通二进制。

```sh
cargo build --manifest-path src-tauri/Cargo.toml --locked --offline --features native-smoke
node scripts/native-smoke.mjs
cargo build --manifest-path src-tauri/Cargo.toml --locked --offline
```

[启动脚本](scripts/native-smoke.mjs)依次启动四个独立窗口，逐轮检查 Rust 回执、运行和结果身份。每轮限 45 秒，超时只停止本轮子进程并报告失败。正常退出释放副本，强制停止可能留下临时副本。调试窗口会请求焦点，宿主代选固定文件。原生选包、取消、⌘Q 和应用菜单退出另见[普通窗口记录](../../docs/devlogs/2026-12/2026-W52.md#2026-12-27-工作台-2b-普通窗口)。

- [前两轮](scripts/native-smoke-workflow.js)用 WebView 页面事件走真实 IPC。第一轮用 980 × 650 内容区，核对悬浮控件、开卡边界、无结果定位、查找时保留草稿、35 → 40 → 暂停撤销 → 恢复、三次保存、自动改参和自动撤销。S-04、S-05 在底表和展开页分别直接返回和经详情返回，复现末行聚焦后滚动与用户立即滚动两种情况。复制事件只写内存。第二轮验证 299 K 失败、保存后定位、修复 330 K 和显式恢复。
- [后两轮](scripts/native-smoke.js)检查越权改标题被拒、35 kW 出口读数、保存、重连、查找 E-101 后按回车开卡、关窗返回和再次关闭。分别在求解和复核阶段取消 39 kW，依次应用 30、40 kW，回收后显式恢复。期间无旧结果、物性包仍绑定、只重算一次 40 kW。[调试宿主](src-tauri/src/smoke.rs)只推迟回收，不阻塞计算线程，不能据此测量取消耗时。

### 双端保存件复算

从[同工程操作表](../../docs/architecture/studio-workbench-03-comparison.md#同工程操作表)的固定三文件开始，分别用 egui、Tauri 普通窗口和独立副本。每次保存成功后、下次改动前，把该端的 `acyclic.rfproj.json`、`full-manifest.json`、`full-payload.json` 及已有布局文件原样复制到各自根目录的以下子目录。

| 目录 | 取样时机 |
| --- | --- |
| `base35`、`heat40`、`undo35` | 同一次会话的步骤 01、03、05 |
| `fail299`、`fixed330` | 步骤 06 从另一份原始副本开始，分别在失败与修复后保存 |

从本目录执行。将三个变量设为两端的取样根目录和输入目录以外尚不存在的输出目录。CLI 使用独立目标目录，避免覆盖桌面程序。

```sh
cargo build --manifest-path ../../Cargo.toml --offline --locked --target-dir ../../target/cli \
  -p radishflow-studio --no-default-features --bin radishflow-studio
node scripts/compare-saved.mjs "$PWD/../../target/cli/debug/radishflow-studio" \
  "$EGUI_SNAPSHOTS" "$TAURI_SNAPSHOTS" "$NEW_EVIDENCE"
```

[复算脚本](scripts/compare-saved.mjs)逐份核对工程、包与文件摘要，独立执行查询、旧摘要拒绝和当前身份复算。确认输入文件未变，逐对比较计划、包、五股分相组成、焓、单元收支或失败诊断。输出 `summary.json` 和每次请求、回执、进程状态。请求带本机路径，保留在本地。省略最后一个参数时自动创建临时目录。
