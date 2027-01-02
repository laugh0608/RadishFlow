---
maintenance: frozen
status: closed
---

# DS1-P 气量反算的保存、历史分支与独立复算

2027-01-02，在主仓 `dev` 的 `2e7c64bb` 上验收[气量保存件](../../topics/modeling/design-specifications.md#ds1-p-气量保存件复算)。供工作台和 CLI 维护者核对同一份正式输入在重开、切换版本和独立进程中的结果。沿用工作台协议 v1、建模清单 v7、工程 v4、物性包 v2 和 CLI v17。两端共用 PR76 内核，合成案例只验证软件一致性。

## 双进料工程

[气量任务](../../../apps/radishflow-studio/tests/headless_cli/v17/quaternary/model_history/heater/vapor.rs)与[温度任务](../../../apps/radishflow-studio/tests/headless_cli/v17/quaternary/model_history/heater.rs)共用保存和分支回归。沿用 [M08](workbench-03-m08.md) 的两个进料、两台加热器、阀和绝热闪蒸罐，共七股流。

1. 回到 35 kW 的 V4。从当前气相出口读数建立任务，目标为空。输入 18 kmol/h、35 kW、40000 W。按实际端口核对气相、液相与上游设备。搜索和候选复算的气量残差绝对值均不超过 `1e-8 mol/s`，负荷与 [DS1-M 基准](ds1-m.md) 相差小于 0.001 W。
2. 预览保留正式结果与 35 kW，宿主以任务占用为由拒绝无凭据的保存请求和使用原凭据的建版请求。采纳后显式复算，按新结果 ID 检查气量和两支流量之和。撤销一次回到 V4，重做恢复未舍入的 W 值。普通保存后立即读取磁盘正文，与 V4 逐字段比较，只有选定设备的 `heatDutiesW` 变化。另一台仍为 25 kW。
3. 销毁宿主，冷重开尚未建版的工作副本。无旧任务、绑定、读数和撤销历史，拒绝旧采纳。重绑并显式恢复后逐股读数复现。建为 V7，正文与普通保存逐字节一致。V7 与 40 kW 的 V5 均由 V4 派生，V4 和 V7 的历史比较只列一项计划差异。
4. 再次冷重开，未重绑拒绝运行。按 V7、V5、V4、V7 顺序复算，气量依次达标、高于目标、低于目标、再次达标。旧采纳仍无效，V7 正文不变。

[CLI 进程回归](../../../apps/radishflow-studio/tests/headless_cli/v17/quaternary/model_history.rs)每轮在宿主核对复核资格后，分别启动查询、持上一版本摘要执行、持当前摘要执行，共 12 次。查询时结果须为未计算，核对工程、计划和包身份。旧摘要均在工程阶段以 `project_conflict` 退出 2，步骤和查询为空。有效执行逐流对照温压、流量、组成、分相和焓，并[复核设备与全流程收支](../../../apps/radishflow-studio/tests/headless_cli/v17/quaternary/model_history/compare.rs)。每次调用前后核对临时目录条目与文件字节。

## macOS 双窗与三份保存件

在 macOS 27.3 arm64 上从空白建案，使用一个进料、一台加热器、阀和绝热闪蒸罐。两次进程启动共用独立临时 HOME。首窗保存手动 V1，试算后采纳并显式复算。关闭任务，普通保存仍基于 V1。撤销、重做并分别恢复自动计算，再建 V2。第二窗冷开 V2，从 V1 继续并手动设为 40 kW，另建 V3。最后从 V2 继续。三次进入保存件均先暂停，无旧读数、运行绑定或撤销历史。

| 版本 | 负荷 / W | CLI 气相出口 / (mol/s) | 工作台读数核对 |
| --- | ---: | ---: | --- |
| V1 | 35000 | 4.878461307962516 | 首次、撤销、从 V1 继续 |
| V2 | 38160.35330295563 | 5.000000008317329 | 采纳、重做、冷启动、从 V3 返回 |
| V3 | 40000 | 5.071318366117444 | 从 V1 改负荷后复算 |

- [实窗驱动](../../../experiments/radishflow-tauri/scripts/native-smoke-calculation.js)从流股表按 ID 读取五股流的温度、压力、总摩尔流量和总摩尔焓。各版本重复读取的 20 个值分别相同。共八次正式求解，均经复核。隔离试算的进度沿用同一运行 ID、旧结果和 35 kW。
- [宿主外检查](../../../experiments/radishflow-tauri/scripts/native-smoke-heater-history.mjs)对照保存回执与磁盘摘要，普通保存已是 V2 正文。V2、V3 同属 V1，最终工作副本回到 V2。原 V1、V2 工程与布局字节不变。
- 第二窗退出后，由自检脚本分别对三份实际工程执行 CLI v17。请求带文档 ID 和文件摘要，复核物性包指纹。对照 60 个显示值，允许差为 `1e-12 × max(1, |显示原值|)`。按闪蒸罐端口另核气液流量和与入口的偏差不超过 `1e-10 mol/s`。V2 气量偏差约 `8.32e-9 mol/s`。每次执行后核对工程与清单字节。正式应用不调用 CLI。
- [温度组](ds1-l-native.md)另用独立临时案例复测双窗，采纳 39087.17952767505 W，出口 357.00000000001296 K。该组实窗未另启 CLI。

### 启动异常

首次气量窗在放置设备前超时。宿主先返回干净空白案，随后一条请求使布局显示未保存，工程正文仍干净。未进入反算。原样复跑通过。补充首台设备放置前的布局检查、异常视口信息和保存回执核对后，两组双窗均通过。尚不能从该次记录确定触发动作，保留异常跟踪，未更改正式画布行为。

## macOS 定向复跑

须另获当次实窗授权。以下从根目录运行。两组各启动两个窗口，每窗 45 秒超时。气量组在清理临时目录前另启三个无界面进程，每次 15 秒超时。结束后恢复普通调试版。

```sh
cargo build --offline --locked -p radishflow-studio --no-default-features --target-dir target/cli
cd experiments/radishflow-tauri
cargo build --manifest-path src-tauri/Cargo.toml --offline --locked --features native-smoke
node scripts/native-smoke.mjs --vapor-history
node scripts/native-smoke.mjs --heater-history
cargo build --manifest-path src-tauri/Cargo.toml --offline --locked
```

## 回归与范围

根仓离线 `./scripts/check-repo.sh` 通过治理、文本、格式、严格 Clippy 和 3,570 项测试，按配置忽略大图计时 1 项。包含 CLI 171 项。另以无桌面特性复跑 CLI v17 通过 27 项。Tauri 前端 199 项、类型检查、构建、宿主全特性 18 项、格式和严格 Clippy 通过。

[架构进度图](../../architecture/architecture-map.html)静态核对通用反算节点、专题锚点与本轮记录。221 个节点与 427 条上游关系不变，未复测图的浏览器交互。D3 保持[原有证据门槛](../../thermo/pr76-source-review.md#原刊与汇编的温度核对)。原七组 221 点口径不变，113 行候选继续不评分，未新增检索、参数或分发结论。
