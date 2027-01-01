---
maintenance: frozen
status: closed
---

# 工作台 03 · M07 自动计算预检与恢复验收

2027-01-01，基于 `dev` 的 `0dd112c7` 后工作区。供开发与验收复跑[完整建模第七批](../../architecture/studio-workbench-03-modeling.md#m07-自动计算预检与恢复)。仅限本机建模 v5/v6、工程 v4、布局 v1 与内置四组分合成包。

## 无窗口回归

- [组分与来源](../../../apps/radishflow-studio/src/pr76_workbench/tests/workflow/library/basis/feeds.rs)验证三组分子集可保存，方法、参数与绑定满足时仍不能启动。追加组分后显式填入零才运行。换源同值确认可解除最后一项阻塞，不改工程修订。[资格单测](../../../apps/radishflow-studio/src/pr76_workbench/preflight/qualification.rs)分别改变 ID、能力与 Cp 数据。
- [正式输入与任务](../../../apps/radishflow-studio/src/pr76_workbench/tests/workflow/library/equipment/automatic.rs)验证多设备与最后端口接通、单改负荷、撤销重做、两阶段取消、连续改参、同值回退及关案回收。原路径替换同字节文件时，求解前和复核阶段均拒收。重选后手动恢复，已取消任务的迟到错误不能解除新资格。
- 交错编辑曾复现漏算。进料粘贴为草稿，另一设备提交新负荷，撤回粘贴后正式工况仍等待。修正后撤回或填回原值清空最后一稿会放行新负荷。仅预览或填入新草稿不算。已有有效读数不重复求解。
- [前端协议](../../../experiments/radishflow-tauri/scripts/preflight.test.mjs)检查快照与增量，拒绝错误的运行身份、清单对象、读数和控制授权。保留建模案例的版本、复刻与交付限制。

## macOS 调试实窗

按[脚本说明](../../../experiments/radishflow-tauri/README.md#脚本化实窗)离线构建并运行 `node scripts/native-smoke.mjs`。独立临时 HOME、WebView 合成输入。保留示例、旧副本、取消、画布、接线、选包和规格等前 17 段。新增脚本起初误用阀门的有效压力控件检查闪蒸罐，修正后分别核对阀门有效压力、闪蒸罐绝热模式和已应用压力。最终 19 段通过，已重建普通调试版。

[新增两段](../../../experiments/radishflow-tauri/scripts/native-smoke-calculation.js)从空白案例建四设备五流股，入口 330 K、5 MPa、10 mol/s，四组分按工程 ID 为 22、18、25、35 mol%。阀与闪蒸出口压力均为 2 MPa。

| 场景 | 实际结果 |
| --- | --- |
| 最后补齐 35 kW | 自动一次。汽、液出口分别为 4.8785、5.1215 mol/s。暂停并恢复保留原结果 |
| 进料压力改为 1.8 MPa | 草稿期间标明读数归已应用工况。应用后撤值，预检定位阀门，零启动。改回 5 MPa 后手动恢复 |
| 进料降至 299 K | 已启动，报告 Cp 温区错误。修正到 330 K 后手动恢复 |
| 39 kW 复核阶段取消 | 回收期间改为 40 kW，恢复后只算最新值。汽、液出口分别为 5.0713、4.9287 mol/s |
| 升级保存和冷重开 | 重开无绑定及结果，重新绑定不启动。显式恢复一次，读数与 40 kW 一致 |

[独立脚本](../../../experiments/radishflow-tauri/scripts/native-smoke.mjs)核对首段 6 次启动、4 次发布和重开 1 次启动、1 次发布。按实际 ID 查流股，校验清单依赖、保存正文摘要、正式 SI 输入和无相结果写入。重开重算后清单与正文逐字节一致。取消由调试宿主控制回收时机，未测自然取消时延。

## 验证范围

根仓离线 `./scripts/check-repo.sh` 通过 3,399 项，含工作台 237 项，忽略 4,096 进料大图计时 1 项。前端 183 项与生产构建、Tauri 宿主全特性 18 项、格式及严格 Clippy 通过。[架构图](../../architecture/architecture-map.html)复核 221 个节点、426 条上游关系和本地依据文件。

未做系统输入设备人工验收、其他平台实窗、组分子集求解、真实物性精度或历史版本 CLI 独立复算。M08 另审。
