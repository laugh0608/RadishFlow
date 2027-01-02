---
maintenance: frozen
status: closed
---

# 空白案例布局排查与 DS1 单目标验收审查

2027-01-02，以主仓 `dev` 的 `5f2ef518` 为基线，供工作台、求解器和验收人员复核。本文记录本次诊断和 [DS1 A–P](../README.md#ds1) 证据审查，范围限已选模型和合成案例。未改变正式交互、保存语义、物性参数或开发优先级。

## 空白案例布局排查

[首次异常](ds1-p.md#启动异常)发生在放置第一台设备之前。旧日志中，宿主先返回干净的 V0，再接受请求 4。工程仍干净，布局变为未保存，界面显示 300%。当时没有记录请求类别和输入事件。**本次复现了同样的状态变化，原事件的来源仍未确定。**

### 如何区分自动适配和手动视口

- [空白场景](../../../experiments/radishflow-tauri/src/modelGeometry.ts)有默认边界。[自动适配](../../../experiments/radishflow-tauri/src/diagramView.ts)对建模场景的缩放上限为 1。适配状态下窗口尺寸变化会更新取景，单靠适配无法产生 300%。
- [视口](../../../experiments/radishflow-tauri/src/DiagramViewport.tsx)处理画布上的滚轮事件。垂直像素滚动按 `原缩放 × exp(−Δy / 500)` 换算，上限 3。由 100% 起，单次 −550 像素足以到达 300%。按钮和键盘每次加 25 个百分点。前端[队列](../../../experiments/radishflow-tauri/src/canvasQueue.ts)可合并连续视口操作，不能按请求数推断输入次数。
- [画布](../../../experiments/radishflow-tauri/src/ModelCanvas.tsx)通过已有 `set_viewport` 发送手动视口或适配值 `null`。[宿主](../../../apps/radishflow-studio/src/pr76_workbench/canvas.rs)按当前编辑凭据更新布局。[布局比较](../../../apps/radishflow-studio/src/pr76_workbench/files/library/layout.rs)同时核对设备位置和视口。没有设备也可以留下手动视口。只有位置、视口都回到保存基线，布局才恢复干净。

### macOS 实窗对照

macOS 27.3 arm64，独立临时 HOME。每轮从新建空白案例开始。静置 1 秒，向当前窗口 SVG 派发零增量滚轮，等待 250 ms，再派发一次 −550 像素滚轮，最后点击「适配全图」。这是脚本输入，未测试实体滚轮或触控板。

| 操作 | 画面 | 宿主手动缩放 | 布局未保存 | 普通保存凭据 |
| --- | ---: | --- | --- | --- |
| 新建、静置、零滚动 | 100% | 空 | 否 | 无 |
| 受控滚轮 | 300% | 3 | 是 | 有 |
| 适配全图 | 100% | 空 | 否 | 无 |

[宿主回执](../../../experiments/radishflow-tauri/src-tauri/src/smoke.rs)只出现一次手动视口和一次适配。设备位置数始终为 0，V0 保存摘要不变，工程没有未保存更改，无撤销凭据、运行、结果或保存动作。气量双窗另验首台设备放置，首次布局变化与 `place` 对应，位置数由 0 变 1，手动视口为空。两个定向模式均先跑一次，补充事件序列和首次放置断言后各复测一次，均通过。未观察到静置自行改写布局。

### 复发时核对

[调试驱动](../../../experiments/radishflow-tauri/scripts/native-smoke-calculation.js)仅在对照窗和气量首窗的空白画布阶段记录事件类别、顺序和浏览器可信标志。未记录键值、指针位置或滚动量。`trusted` 表示浏览器标记，无法据此确认某个人或输入设备。[宿主接收循环](../../../experiments/radishflow-tauri/src-tauri/src/session.rs)只给即时回执标记布局动作，轮询不会继承上一动作。

再次出现时，对照 `rf-smoke:canvas` 与 `native-run` 的动作、手动缩放、位置数、保存凭据和两种未保存状态。若未收到手动视口或设备编辑就变为未保存，优先追查宿主的布局基线。若收到手动视口却没有对应输入，检查页面事件和队列。保留原失败，禁止自动适配掩盖变化。已有手动视口的案例点「适配全图」本身也可能是新编辑。

实窗需当次授权。先在主仓准备[无界面 CLI](ds1-p.md#macos-定向复跑)，在原型目录离线构建前端后执行以下命令。每窗 45 秒超时，结束重建普通调试版。

```sh
cargo build --manifest-path src-tauri/Cargo.toml --offline --locked --features native-smoke
node scripts/native-smoke.mjs --blank-layout
node scripts/native-smoke.mjs --vapor-history
cargo build --manifest-path src-tauri/Cargo.toml --offline --locked
```

## DS1 单目标验收表

按[单目标操作的验收条件](../../topics/modeling/design-specifications.md#长期范围)复核。三个代表场景均已走通，未发现需要撤销既有通过结论的证据。单目标操作仍有分支待补测。表中实窗为 macOS 自动化，历史记录与当次复测分列于文末。

| 验收项 | 双进料组成 · egui | 加热器出口温度 · Tauri | 闪蒸气量 · Tauri |
| --- | --- | --- | --- |
| 已知解与方法 | [解析衡算](ds1-f.md#交叉核对)独立反解 α。35、40 mol% 分别得 0.5、0.75 | [交叉反求](ds1-h.md#交叉反求)用 35、40 kW 两工况的未舍入读数互验。定温求负荷，定负荷复核温差与收支 | [固定汽化率](ds1-m.md#固定汽化率复核)独立算得 38160.353089 W。5 mol/s 反算的负荷偏差小于 0.001 W |
| 单位和边界 | [预检](ds1-a.md)核对 mol% 和 mol/mol、端点、尺度和输入退回 | [试算](../../../apps/radishflow-studio/src/pr76_workbench/tests/workflow/library/equipment/automatic/design/trials.rs)含零负荷、负值、越界拒绝。达标按原始 K，限差 1e-4 K | [两端点](../../../apps/radishflow-studio/src/pr76_workbench/tests/workflow/library/equipment/automatic/design/vapor.rs)可按完整精度反求，显示舍入值可能无根。18 kmol/h 为 5 mol/s，限差 1e-8 mol/s |
| 无依赖与冲突 | 等组成进料、错误释放量、零流组成、计划冲突分别拒绝 | [资格](../../../apps/radishflow-studio/src/pr76_workbench/tests/workflow/library/equipment/automatic/design.rs)核对本设备实际出口、定温冲突、未决复核和物性绑定 | 跨支路、无效闪蒸罐、策略不符或与温度试算争用名额均阻止运行 |
| 多根与内层失败 | [试算](../../../apps/radishflow-studio/src/design_specifications/trial/tests.rs)核对区间端点、内层失败与未括根。选定正流量案例在给定区间单调 | 由焓流差直接求值，无多根搜索。另一台设备失效也会阻止全流程候选 | [标量测试](../../../crates/rf-solver/src/bounded/tests.rs)拒绝多个命中、多个变号、跳变不达标和预算耗尽。流程中已变号但后续失去两相仍拒绝 |
| 隔离、过期与取消 | [后台试算](ds1-b.md)、[一次性采纳](ds1-c.md)和[正向复核](ds1-d.md)逐次核对任务、计划、来源与结果 | [预览与调度](ds1-ij.md)核对撤权、同值采纳、包文件变化、后台回收和显式复算 | [后台](ds1-n.md)与[桌面](ds1-o.md)验进度不授权、取消与晚到回执、重连、旧确认拒绝和新运行身份 |
| 撤销、重开与跨入口 | [实窗](ds1-e.md)和[保存件](ds1-f.md)覆盖撤销重做、清空旧结果、CLI v5 / v10 对照 | [重启和分支](ds1-l-native.md)与[双进料 CLI v17](ds1-l.md)是两套工程，分别验收 | [DS1-P](ds1-p.md)双进料分支重放，另对实窗单进料三个实际保存件独立执行 v17。复算按气相出口 ID 核对目标 |

### 证据边界与建议补测

1. **气量路径。** [依赖检查](../../../apps/radishflow-studio/src/design_specifications/heater/vapor.rs)允许加热器直连绝热闪蒸罐，或经连续等焓阀到达。现有[成功样例](../../../apps/radishflow-studio/src/pr76_workbench/tests/workflow/library/equipment/automatic/design/trials.rs)与 [CLI 分支工程](../../../apps/radishflow-studio/tests/headless_cli/v17/quaternary/model_history.rs)均经一台阀。建议在现有合成域内补直连和两阀串联。先以中间负荷正向取得两相目标，再从另一负荷反求，按实际端口复核两股流量、压力、组分和能量收支。
2. **同值采纳。** 气量已验端点精确命中。温度已验同值不破坏重做。两者共用[负荷写入](../../../apps/radishflow-studio/src/pr76_workbench/design/adoption.rs)，尚未见气量端点从预览到同值采纳的专项断言。建议用当前负荷的完整读数命中端点，检查候选仅消费一次、历史和重做不变、旧结果不能代替显式复算，新运行重新判定目标。
3. **适用范围。** 通用有界搜索按采样发现歧义，不能排除网格间漏根。合成 PR76 案例没有证明全域唯一性。CLI 与桌面共用求解核心，独立进程能检查输入身份、保存和复算一致性。独立固定汽化率算法仍用相同模型和参数。未验真实物性精度、其他平台或 DS2 多变量资格。

## 本轮验收范围

- 离线专项共 144 项。Studio 库的设计规格 57、工作台反算 50、画布 7、调度互斥 3，egui 设计规格 14，标量求解器 6，CLI 保存件与反算 7。根仓离线 `./scripts/check-repo.sh` 通过，3,570 项成功，按配置忽略大图计时 1 项。专项与全仓有重叠。
- Tauri 前端 199 项、类型检查与构建通过。宿主普通与全特性各跑相同的 18 项，格式和两种配置的严格 Clippy 通过。本次实窗限空白布局和气量历史，气量三个保存件的 v17 复算值与 [DS1-P](ds1-p.md#macos-双窗与三份保存件) 一致。双进料与温度实窗、固定汽化率独立计算沿用历史证据。
- [架构图](../../architecture/architecture-map.html)静态核对 Tauri 和通用反算节点及依据，节点与上游关系未变，未重测浏览器交互。D3 保留[原刊核对门槛](../../thermo/pr76-source-review.md#原刊与汇编的温度核对)，原七组 221 点不变，113 行候选仍不评分，未追加检索。
