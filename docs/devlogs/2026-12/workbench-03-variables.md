---
maintenance: frozen
status: closed
---

# 工作台 03 结果显示与只读变量浏览

2027-01-02，在主仓 `dev` 的 `8f0037a1` 上验证。供桌面、模型与验收人员复核[步骤 4 的五项工作](../../architecture/studio-workbench-03-modeling.md#步骤-4-功能缺口与验收安排)。本轮不改变内核、工程与案例清单、CLI 或桌面内部协议，未开放跨会话变量引用或批量改参。

## 显示问题与回归

- [PR76 单相分离](../../../crates/rf-unitops/src/pr76/units.rs)为不存在的相保留流量 0、空相列表及占位组成。原先界面直接加总，可能误读为实际产品组成。Tauri 的[流股行](../../../experiments/radishflow-tauri/src/StreamRows.tsx)、分相卡、变量页及 egui 的[组成表](../../../apps/radishflow-studio/src/studio_gui_shell/pr76_auto/table/grid.rs)和[分相详情](../../../apps/radishflow-studio/src/studio_gui_shell/project_read_only/pr76/results.rs)显示空值与原因。正式配方、物理相数据和真实零分率均保留。
- 工程浏览器和样例画布原先固定四位小数。`0.00001 mol/s` 曾显示为 `0.0000`。现与[流股表](../../../experiments/radishflow-tauri/src/streamValues.ts)共用数值格式化规则。采样只在两股均与显示相符时确认读数。
- [egui 离屏测试](../../../apps/radishflow-studio/src/studio_gui_shell/pr76_auto/tests/ui/readings.rs)从真实求解回执读取 180 kW 的零流量出口。检查原始占位组成仍在，流量显示 0，表与卡均给出无定义提示，另四股合计正常。恢复 35 kW 后提示撤下。Tauri 另以合成快照离屏核对气、液两种空出口及撤回后的空表。

## macOS 定向实窗

在 Tauri 原型目录离线构建前端，在 `src-tauri` 用 `cargo build --offline --locked --features native-smoke` 构建调试宿主，再从原型目录执行 `node scripts/native-smoke.mjs --variables`。仅在当次授权下运行。使用单独临时 HOME 和本机空白案例，未写入用户案例。首轮通过后增加微小流量复测，最终一窗按下表运行。每次新建独立工程，结束关闭并重建普通调试版。

| 过程 | 核对结果 |
| --- | --- |
| 建图及首次计算 | 四组分、10 mol/s、35 kW。气液出口分别约为 4.8785 和 5.1215 mol/s |
| 浏览与定位 | 搜索「进料 绝压」，方向键和 Enter 定位输入格。只看当前进料得到 7 行。实际热负荷定位到 35000 W 的单元能量收支，液相流量返回对应表格单元 |
| 暂停与改参 | 输入 180 kW 草稿后正式计划仍为 35000 W，提示未计草稿。应用后读数撤回，提示暂无当前结果。恢复后才收到新结果 |
| 单相出口 | 从空液相的组成变量进入对应表格单元，四组分中的目标格显示「—」，合计注明无定义。Enter 回图，打开分相详情复核提示 |
| 微小流量 | 暂停后同步把进料调为 0.00001 mol/s、负荷调为 0.035 W。恢复后工程浏览器显示 1.000e-5 mol/s，工况表显示 0.000010，原值为 0.00001 |
| 任务归属 | [驱动断言](../../../experiments/radishflow-tauri/scripts/native-smoke.mjs)确认依次只启动三次正式计算，三份独立结果，无保存、拒绝或额外启动，关窗后任务已回收 |

## 验证范围

- 先修显示问题。根仓 `CARGO_NET_OFFLINE=true ./scripts/check-repo.sh` 通过，共 3,575 项，忽略既有 4,096 进料计时 1 项。前端 202 项通过。此后新增浏览与实窗自检均在独立 Tauri 原型中。
- 接入浏览后前端 205 项、类型检查与构建通过。含[变量定位回归](../../../experiments/radishflow-tauri/scripts/variableBrowser.test.mjs)，覆盖同名、正式值与草稿、未配置、未复核、改接、旧结果与视图切换。Vite 主脚本约 505 kB，触发默认体积提醒。宿主全特性 18 项、格式与严格 Clippy 通过。
- [扩展兼容性](../../topics/modeling/model-catalog-and-runtime.md#工作台模型扩展兼容性审查)本轮核对源代码、保存限制和既有 CLI 合成回归。未做二元与四组分桌面换包，未扩展单元种类。实窗仅覆盖本机 macOS 调试版。未验其他平台、真实物性精度或发布资格。
