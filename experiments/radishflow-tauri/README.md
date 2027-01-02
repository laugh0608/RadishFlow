# RadishFlow · Tauri 2 macOS 单窗口原型

Tauri 2 是[桌面优先候选](../../docs/architecture/studio-ui-topic-plan.md#桌面设计与原型顺序)。[共享会话](../../apps/radishflow-studio/src/pr76_workbench/mod.rs)管理工作区与任务。[M01–M08](../../docs/architecture/studio-workbench-03-modeling.md) 已验建模、计算恢复、历史分支与独立复算。

[同工程七步对照](../../docs/architecture/studio-workbench-03-comparison.md#2c-双端七步对照)含五对 macOS 合成保存件的 CLI v17 复算。[首轮实窗校准](../../docs/devlogs/2026-12/2026-W53.md#2026-12-28-tauri-2-实窗校准)后暂停详细对比，保留[可选采样](#可选性能采样)。正式迁移与发布另审。

## 构建边界

- npm 清单与锁在本目录。`src-tauri/` 有独立 Cargo 工作区、锁和构建目录。根仓测试不含原型。
- 路径依赖关闭默认特性的 Studio 库。根工作区不引入 Tauri、前端构建或桌面特性。普通验证不启动 WebView 或 Vite 服务。
- 产物、依赖、生成的权限 schema 和本地环境文件不入库。根 `Cargo.lock` 不变。
- 本机用 Apple Silicon、Rust 1.96.0、Node 24.16.0、npm 11.13.0。原型不随 Studio 打包、签名或发布。

## 固定版本和许可记录

直接依赖分别见 [Cargo.toml](src-tauri/Cargo.toml) 与 [package.json](package.json)，解析结果见 [Cargo.lock](src-tauri/Cargo.lock) 与 [package-lock.json](package-lock.json)。项目代码及 Studio 沿用[仓库许可](../../LICENSE)。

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

获准后运行 `src-tauri/target/debug/radishflow-tauri`。[新建](../../docs/topics/case-library.md)默认四组分示例，左下选包，⌘S 保存。复刻和交付限兼容模板。

[空白建模](../../docs/architecture/studio-workbench-03-modeling.md)双击或 Shift+F10 选设备，回车放置，Esc 取消，L 预览接线。规格可先填后接。仅完整四组分可算，底部预检定位缺项。首次带包普通保存确认升至 v6，首次建版确认升至 v7。切换或重开须重绑并手动恢复，取消或失败修复后也须手动恢复。

### 工作台 03 悬浮布局

据[03 精细稿](../../docs/architecture/designs/reviews/2026-12-26-studio-workbench-03-detail/workbench.html)实现全幅画布与上下浮条。[离屏对照](../../docs/devlogs/2026-12/2026-W53.md#2026-12-29-工作台-03-悬浮布局)，和 [macOS 普通 release 实窗](../../docs/devlogs/2026-12/2026-W53.md#2026-12-29-工作台-03-悬浮布局实窗验收)已验宽窄窗、画布、回焦、拼音与重开。

- 工程菜单显示工作基线和上次保存差异。旧副本另列目录、修订。左下 PR76 和「检查」可选包、确认、查指纹、组分及进料。
- V 选择，H 平移，R 打开流股表。⌘Z 撤销。仅建模案例可放置、接线和用 ⌘Shift+Z 重做。
- 命令框（⌘K）可查对象，打开工程浏览器、物性包、流股表或帮助。建模助手仅作本地提示。显示设置与关键值菜单可切换点阵。F 切换专注，Esc 逐层关闭。编辑、组字和离开确认优先。
- 核对内容区 980 × 650、1280 × 768、1536 × 960。初始不小于 1120 × 680 时展开 E-101。宽度不足 1120 时左右面板互斥。开表时两侧让位。浮条间可拖画布，切换面板或专注保留手动平移。

### 工作台 03 对象查找与画布定位

[离屏回归](../../docs/devlogs/2026-12/2026-W53.md#2026-12-29-工作台-03-对象查找与画布定位)和 [macOS 普通 release 实窗](../../docs/devlogs/2026-12/2026-W53.md#2026-12-29-工作台-03-对象查找实窗验收)仅覆盖四组分样例。定位共用画布对象，按会话、视图、工程、类型和 ID 核对，不改输入、不触发计算或保存。

1. 按 B 打开工程浏览器，按位号、名称、类型或 ID 过滤四个单元和五股物流。输入 `Feed` 时 F-101 和 S-01 同名，点击或用 ↑ ↓ 选定再按 Enter。空输入回车定位首项。窄于 1120 时定位后收起浏览器。
2. 按 ⌘K 输入 `S-04` 或「气相产品」定位原流股。支持半角或全角斜杠前缀，最多显示六条建议。部分匹配如「产品」可按回车转到过滤后的工程浏览器。未知输入保留原文，不解析 `E-101 40 kW` 等改参指令。
3. 已定位的对象获焦并高亮，再按 Enter 才开规格或详情。无当前结果的流股只定位，不显示旧读数。查找会退出表格，不生成「返回原表」来源。放大至 300% 后平移，再定位同一对象，检查目标可见且手动倍率不变。

### 跨面板键盘与焦点

[实窗步骤](../../docs/devlogs/2026-12/workbench-03-keys.md)。R 优先返回原表，Esc 逐层回焦。关闭确认用 Tab 和 Shift+Tab 循环。

### 工作台 03 选择、回图与开卡

按[决策 01、07](../../docs/architecture/studio-workbench-03-audit.md#第一批交互决策)已验[离屏](../../docs/devlogs/2026-12/2026-W53.md#2026-12-29-工作台-03-选择回图与开卡)和 [macOS 实窗](../../docs/devlogs/2026-12/2026-W53.md#2026-12-29-工作台-03-选择回图与开卡实窗验收)。

1. 关卡并适配全图。双击 S-02 中点，首击高亮、聚焦、显示快捷条，倍率和管线不动，第二击开详情。窄窗 300% 复查右缘 S-02 和出口 S-04 的双击。
2. 单击设备选中，Enter、快捷操作或双击开卡。单击换卡位置不变。专注时缩窗，退出后重试。点负荷标记选中输入值，点产品图符开流股卡。点空白取消，拖动保留选择。
3. [回图](#工作台-03-属性卡与底表)只高亮、聚焦。自动适配恢复全图，手动倍率保留。详情中按 Esc 退回选中态。

### 打开已保存副本

旧件重开见[离屏回归](../../apps/radishflow-studio/src/pr76_workbench/tests/workflow/reopen.rs)和 [macOS 普通 release 实窗](../../docs/devlogs/2026-12/2026-W53.md#2026-12-29-tauri-2-保存副本实窗验收)。自检不重开。

1. 使用已有的 40 kW 旧件 `~/Library/Application Support/org.radishflow.workbench/sample-<时间戳>/`。普通启动不再生成此目录。
2. 从首页或旧件菜单点「打开已保存副本…」，先取消并检查当前工程未变。再从该目录选 `acyclic.rfproj.json`。目录只含这个工程和原配的两个包文件，每个文件最多 1 MiB。缺包或包不匹配时，补齐原配文件后再选。未保存的修改、待应用草稿或后台任务会阻止切换。
3. 核对新目录、「查阅中」、40 kW、空撤销历史和无旧读数。按 PR76 → 选择内置物性包 →「确认物性包」。仍无计算结果。点「恢复自动计算」后核对 S-04、S-05 为 5.0713、4.9287 mol/s。
4. 改为 35 kW 并保存，重开新保存件，按上一步重新选包、确认并显式恢复。核对两股流量为 4.8785、5.1215 mol/s，最早的 40 kW 目录三份文件字节未变。每次重开都创建并保留独立副本，页面刷新仅重连原会话。

### 可选性能采样

默认关闭。离屏回归用上面的 `npm test` 和 `cargo test`，另在 `src-tauri/` 运行 `cargo test --release --offline --locked`。均无需启动窗口。

获准实窗校准后，在 `src-tauri/` 用 `cargo build --release --offline --locked` 构建普通版。对照组直接启动 `target/release/radishflow-tauri`。采样组只为该次进程设置 `RADISHFLOW_TAURI_TRACE`，指向独立临时目录内尚不存在的绝对文件路径。打开失败会报告并停用采样，不覆盖旧文件。不要和 `native-smoke` 合用。

正常关窗或按 ⌘Q，完成退出确认后检查 JSON Lines 末行 `end`、计数与 `complete`。没有末行或标记不完整的样本单列。采样器只核对消息和页面提交，窗口呈现及进程占用另测。详见[工作台 03 采样口径](../../docs/architecture/studio-workbench-03-comparison.md#tauri-2-最小采样)。

### 普通版验收

[案例库实窗](../../docs/devlogs/2026-12/workbench-03-library.md) · [中断隔离](../../docs/devlogs/2026-12/workbench-03-recovery.md) · [单版接收与复算](../../docs/devlogs/2026-12/workbench-03-import.md)

| 操作 | 应观察到的状态 |
| --- | --- |
| 点「选择内置物性包」，取消选择或按 Esc | 回到待选择，修订 1，无计算读数 |
| 取消勾选 Light，按空格重新勾选或点「全选」 | 提示 S-01 仍引用 Light，禁用确认。补齐后恢复。无配方变化 |
| 预览随附包 | 显示 `synthetic-quaternary-v17`、版本、指纹和四个组分的 ID 匹配，确认前不计算 |
| 确认并计算，再重选并取消 | 35 kW，S-04 与 S-05 为 4.8785 和 5.1215 mol/s。重选取消后绑定、读数、修订与未保存状态保持 |
| 有未保存修改时关窗，重复请求并返回 | 只出现一次确认，返回后仍可操作，未写入工程 |
| 按 ⌘Q，返回，再从应用菜单退出并选保存 | 两次均先确认，保存后正常退出。复查包声明，物性包、V0 与仓内原件不变 |

### 规格编辑

示例确认包后双击 E-101，输入 40 kW 再切 W，框内 40000，图上仍为 35 kW。仅改负荷时回车应用。收敛后 S-04 和 S-05 为 5.0713 和 4.9287 mol/s。暂停撤销清空五股读数，恢复后回到原值。

从 F-101 或 S-01 打开[完整进料](../../docs/devlogs/2026-12/workbench-03-feed.md)。Enter 移焦，Esc 还原单格。合计不符禁用应用。整组应用可撤销。旧件只改进料温度与负荷。299 K 触发 Cp 越界，改回 330 K，应用并恢复。切页、关卡保留草稿，保存只写正式值。

组成格按 ⌘V，或用「粘贴组成」从首格开始。[预览](../../docs/devlogs/2026-12/workbench-03-paste.md)无表头 TSV，整批通过才可选行。核对单位和合计后填入，可撤回，再按「应用规格」。

### 系统拼音与回车

点 E-101 负荷标记，保持 W，把草稿改成 `44`。用简体拼音在两数字之间输入 `e`。组字期间检查提示、单位切换及应用按钮，再按回车确认拼音。草稿应为 `4e4`，流程图仍为 35 kW，只有另按一次无修饰键的回车才应用 40 kW。另试 `ni` 后按 Esc 取消、按空格选词。取消应恢复原文，中文候选词只作为草稿接受数值检查。进料规格始终通过「应用规格」提交。

### 平移与缩放

- 拖空白处或用中键平移。画布获焦后按住空格可从图元拖动，松开后双击 E-101 开卡。
- 在 S-04 附近滚动，检查指针锚点不动。Shift 加滚轮横移。底部 ± 每次调整 25 个百分点，点百分比回到稿内原尺寸 100%。适配全图按浮层剩余空间居中，可低于 50%。最右按钮切换专注。
- 画布获焦后方向键平移，Shift 加大步长，`+`、`-` 缩放，`0` 或 Home 适配。将目标移出屏幕后回图，读数可见、手动倍率不变。300% 定位 S-03 后按 Enter，从「连接」切到 V-101，位号应完整露在卡片左侧。

### 工作台 03 属性卡与底表

[离屏回归](../../docs/devlogs/2026-12/2026-W53.md#2026-12-29-工作台-03-属性卡与底表)和 [macOS 普通版实窗](../../docs/devlogs/2026-12/2026-W53.md#2026-12-30-工作台-03-基础交互收口)已验，仅限四组分合成样例。

1. 设备看规格、结果、连接，流股看状态、组成、连接。用左右键、Home、End 切页。拖动卡头再切页，卡头不动、正文可滚，关卡重开居中。E-101 直连 S-01、S-02，关注结果另列 S-04、S-05。开卡从 1280 × 768 缩至 980 × 650，双击 S-02 中点仍打开本股。
2. 应用 40 kW，按 R 或「查看结果」。核对五行来源去向。摩尔组成中 S-04、S-05 的 `comp-a` 为 39.184365、4.318317 mol%。单击选行联动连线，⌘C 复制整格或拖选片段。
3. [只读长表](../../docs/devlogs/2026-12/workbench-03-grid.md)用 Tab 进出，方向键移格，Home / End 到行首末，Page Up / Down 翻页。H 平移后回图应恢复选择工具，窄窗快捷条避开 V-101。
4. 位号、定位、双击行或 Enter 回图。用 R 从图或详情返回，核对原格、页签与滚动，位号入口仍回位号。展开看能量收支，两股出口重试。
5. 画布直接开卡，用「流股表」定位本行。「连接」换设备，焦点、高亮转移，旧入口消失。暂停撤销后表留五行、撤值、禁用位号，图上不能返回。恢复不选旧行。

### 取消计算

求解和接收前复核物性包时都可以点「取消计算」。取消后自动计算暂停，旧任务即使已经算完也不能回填读数。显示「取消中…」时仍可应用新规格，需等后台任务回收后再点「恢复自动计算」。只计算最后一次应用的规格。空闲时点「暂停自动计算」会保留当前有效读数。

四组分样例可能在点击前已完成。要稳定复现[第 07 步](../../docs/architecture/studio-workbench-03-comparison.md#2c-任务取消与迟到回执)，见自检第四、五轮。

### 脚本化实窗

实窗另获准后在此目录执行，结束重建普通版。

```sh
cargo build --manifest-path src-tauri/Cargo.toml --locked --offline --features native-smoke
node scripts/native-smoke.mjs
cargo build --manifest-path src-tauri/Cargo.toml --locked --offline
```

[脚本](scripts/native-smoke.mjs)默认运行 21 个调试窗口。每轮取焦，45 秒超时停本轮，强停可能残留副本。旧版选包与退出见[普通窗口记录](../../docs/devlogs/2026-12/2026-W52.md#2026-12-27-工作台-2b-普通窗口)。

定向运行时，在 `node scripts/native-smoke.mjs` 后加 `--heater` 验[反算与重连](../../docs/devlogs/2026-12/ds1-k.md)，或加 `--heater-history` 用两窗验[保存、重启与分支](../../docs/devlogs/2026-12/ds1-l-native.md)。

- [首轮](scripts/native-smoke-feed.js)验跨格输入、合计、单格还原、64 行粘贴与撤回、S-01 返回、应用及重开。
- [第二、三轮](scripts/native-smoke-workflow.js)在 980 × 650 验选包回焦、35 → 40 kW、暂停撤销与恢复、保存、双出口回表、末行纠偏及 299 K 失败修复。复制仅写内存。
- [第四、五轮](scripts/native-smoke.js)验权限、重连、键盘开卡与关窗保护。分别在求解和复核时取消 39 kW，恢复仅算最新 40 kW。[宿主](src-tauri/src/smoke.rs)推迟回收，不测耗时。
- [第六、七轮](scripts/native-smoke-blank.js)验混库与跨进程重开，无计算，原件不变。
- [第八、九轮](scripts/native-smoke-model.js)验放置、撤销、拖动、视口和重开。
- [第十至十二轮](scripts/native-smoke-topology.js)验半图续接、改接、删除与回放。
- [第十三至十五轮](scripts/native-smoke-basis.js)验子集粘贴、升级重开、换源复核。
- [第十六、十七轮](scripts/native-smoke-equipment.js)验无包规格、继承压力、回放与重开。
- [第十八、十九轮](scripts/native-smoke-calculation.js)验预检、计算、取消恢复与重开。
- [20–21](scripts/native-smoke-history.js)验建版、对比、保护差异、分支与冷重开。

### 双端保存件复算

从[同工程操作表](../../docs/architecture/studio-workbench-03-comparison.md#同工程操作表)的固定三文件开始，两端独立取样。每次保存后、下次编辑前，复制工程、包清单、载荷和已有布局到下列子目录。案例按 `working.sha256` 核对正文，取样时命名为 `acyclic.rfproj.json`，配原模板的双文件。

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
