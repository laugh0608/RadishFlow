---
maintenance: frozen
status: closed
---

# 工作台 03 · M05 组分与选包验收

2027-01-01，基于 `dev` 的 `bca38c01` 后工作区。供开发与验收复跑[建模第五批](../../architecture/studio-workbench-03-modeling.md#m05-组分与选包)。范围为本机建模清单 v5、v6，PR76 工程 v4、布局 v1 和内置四组分合成包。

## 工程与存储

- [序列化选包](../../../apps/radishflow-studio/src/pr76_workbench/tests/workflow/library/basis.rs)覆盖先选包或先建图、空组分、单组分、子集与全选、未知与重复 ID、文件替换、在途确认及失效候选。按工程组分 ID 关联，不按包内 C、A、D、B 的顺序改配方。同值重绑不截断放置的重做分支。
- [进料与粘贴](../../../apps/radishflow-studio/src/pr76_workbench/tests/workflow/library/basis/feeds.rs)覆盖双进料独立草稿、粘贴预览与撤回、孤立流股显式零、新增空行和旧预览失效。仅改下游无需复核。改接已指定温压的来源时有效值为 343 K、7 MPa，流股保留 10 mol/s 和原有组成。补齐缺项后才能应用。撤销、重做复核对应来源。
- [保存与重开](../../../apps/radishflow-studio/src/pr76_workbench/tests/workflow/library/basis/persistence.rs)覆盖普通保存及保存退出的升级取消与确认、视图重载、外部改写拒绝、断源保存、声明重绑、同值复核和撤销至无包。重开不继承旧候选、会话绑定或复核凭据。验证 v1–v6 混库。
- [升级故障注入](../../../apps/radishflow-studio/src/pr76_workbench/files/library/tests/modeling.rs)在备份写入中、备份就绪、正文就绪、布局就绪、清单替换前和发布后分别注入失败与子进程退出。12 组核对 V0、原有 v5 文件、发布边界、冷开和重试。未模拟物理断电。

## macOS 调试实窗

使用[独立原型](../../../experiments/radishflow-tauri/README.md#脚本化实窗)的 `native-smoke` 构建，在独立临时 HOME 下运行 `node scripts/native-smoke.mjs`。15 段通过，结束后已重建普通调试版。通过 WebView 触发控件及合成粘贴事件，不写系统剪贴板。未用系统鼠标、触控板或输入法复验。

| [场景](../../../experiments/radishflow-tauri/scripts/native-smoke-basis.js) | 验收内容 |
| --- | --- |
| 原有 12 段 | 进料、取消计算、失败恢复、混库、空白建案、布局与拓扑回放继续通过 |
| 首选与保存 | 在五台设备、五股物流的 v5 工程中，从默认四项改选 A、B。检查空进料，粘贴两行配方，明确选取 100%、0%。无法移除零分率组分。取消首次保存后再确认，升级至 v6 |
| 重开与换源 | 主动重绑，换至另一台进料设备。核对待复核提示、撤销重做和保存后的归属 |
| 重开与复核 | 从流股进入新来源，同值复核不生成工程历史。保存后正文摘要不变，工作代次推进 |

[脚本](../../../experiments/radishflow-tauri/scripts/native-smoke.mjs)检查各代工作正文、流股 ID、组分和已存复核标记，核对原 v5 备份、V0、旧示例、位置和视口。三段建模期间求解启动数为零。

## 验证口径

根仓离线 `./scripts/check-repo.sh` 通过 3,372 项，含工作台 217 项，忽略计时 1 项。Tauri 独立前端构建、171 项测试、宿主全特性 18 项、格式和严格 Clippy 通过。[架构图](../../architecture/architecture-map.html)更新桌面候选、内置包、共享命令、完整性和案例库，核对 221 个节点及原有关系。内部协议 v1 共 46 项动作，均有对应采样名称。未验其他平台、子集求解、真实物性精度、通用迁移或交付兼容性。
