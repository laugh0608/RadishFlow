---
maintenance: frozen
status: closed
---

# 工作台 03 · M06 单元规格验收

2027-01-01，基于 `dev` 的 `2190ead4` 后工作区。供开发与验收复跑[完整建模第六批](../../architecture/studio-workbench-03-modeling.md#m06-单元规格)。范围限本机建模 v5/v6、工程 v4、布局 v1 与 PR76 无回路合成工程。

## 无窗口检查

- [共享事务](../../../crates/rf-ui/src/state/pr76_edit/tests.rs)核对入口压力继承链、模板初值、来源歧义、循环、超压与相同输入。定温定压闪蒸、绝热闪蒸、加热器计划和阀门共用历史。误投设备、非法数值、缺失压力均不部分写入。
- [工作台协议](../../../apps/radishflow-studio/src/pr76_workbench/tests/workflow/library/equipment.rs)覆盖双加热器、0 W、负热负荷、跨模式撤销重做、清空热规格保留压力、定温定压只填压力后保存重开、过期凭据及旧示例隔离。无效原文拒绝换单位。
- 从空白建四台设备与五股物流。先填阀出口 2 MPa、加热器 35 kW，再选包、粘贴四组分进料。加热器沿用进料时，阀入口为 5 MPa。改加热器出口至 1.8 MPa，原阀出口保留并标错。清空阀压后沿用入口，撤销两步恢复。闪蒸设绝热 2 MPa，升级 v6、重开并确认同一包后，正式输入一致、无计算启动。
- 另将已存配方改接到加热器，设 368 K、3 MPa，重开后接回另一台进料。温压、流量和组成与原配方一致，仍须复核来源。[输入队列](../../../experiments/radishflow-tauri/scripts/equipment.test.mjs)验证切设备、回车、计划单改和端口失效。
- 回归曾发现，若将建模压力继承检查直接替换共享运行预检，旧示例将跳过既有的求解失败与显式恢复场景。本批在建模编辑与规格事务核对压力，保留原有示例运行路径和断言。M07 另审建模运行前的整图检查。

## macOS 调试实窗

在[独立原型](../../../experiments/radishflow-tauri/README.md#脚本化实窗)离线构建 `native-smoke`，运行 `node scripts/native-smoke.mjs`。17 段通过，使用独立临时 HOME 和 WebView 合成事件，结束后已重建普通调试版。前 15 段沿用示例、失败和取消恢复、空白建模、画布、拓扑及选包回归。

[新增两段](../../../experiments/radishflow-tauri/scripts/native-smoke-equipment.js)在未选包、未接线的三台设备上切换热规格、撤销重做、回车提交负荷、清空阀压、切换闪蒸模式及放弃草稿。保存并跨进程重开。[独立读盘核对](../../../experiments/radishflow-tauri/scripts/native-smoke.mjs)确认热负荷 −2,500 W、加热器出口 3,250,000 Pa、阀出口 2,000,000 Pa、闪蒸 298.15 K 和 1,500,000 Pa。未启动求解，V0 和原 M05 案例未改写。

## 验证口径

根仓离线 `./scripts/check-repo.sh` 通过 3,384 项，含工作台 222 项，忽略大图计时 1 项。Tauri 前端生产构建与 178 项测试、宿主全特性 18 项、格式和严格 Clippy 通过。复核[架构图](../../architecture/architecture-map.html)的 221 个节点及既有关系，内部协议 v1 的 47 个动作均有采样名称和文档入口。

未以系统鼠标、键盘或输入法人工复验，未验证其他平台、建模自动计算、组分子集求解或真实物性精度。组分与物性方法独立选用仍属[后续设计](../../topics/property-basis-and-components.md#工程组分与物性方法的独立配置)。
