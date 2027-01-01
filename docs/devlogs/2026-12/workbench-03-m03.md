---
maintenance: frozen
status: closed
---

# 工作台 03 · M03 流程图放置与布局验收

2027-01-01，基于 `dev` 的 `1d41fe42` 后工作区。供开发与验收复跑[建模第三批](../../architecture/studio-workbench-03-modeling.md#m03-流程图放置与布局)。范围限本机建模清单 v5、无回路 PR76 半图和四类设备。四组分示例保留原图。

## 工作台与落盘

- [序列化请求](../../../apps/radishflow-studio/src/pr76_workbench/tests/workflow/library/canvas.rs)从新建开始，放置两个进料及加热器、阀、闪蒸罐。核对不同设备 ID、真实端口和空流股表。拒绝旧凭据、越界几何与未知对象。已有热负荷的半图在编辑期间禁止放置，移动与取景保留草稿。撤销放置不回滚其他设备的手动布局。
- [本机布局](../../../apps/radishflow-studio/src/pr76_workbench/files/library/layout/tests.rs)覆盖缺失、损坏、身份不符、只读、链接、并发改写和可疑残留。核对回退、保护原件、保存失败后保留现场与重复扫描。纯布局保存不推进清单代次，移动回保存位置可恢复干净状态。
- [创建和联合保存](../../../apps/radishflow-studio/src/pr76_workbench/tests/workflow/library/interruption/authoring.rs)分别在 4 和 7 个位置注入失败与子进程退出。纯布局另验写入中、替换前和替换后。共 28 种组合，以正式清单或布局替换区分发布前后。没有模拟硬件断电。
- [前端几何](../../../experiments/radishflow-tauri/scripts/modelGeometry.test.mjs)与[队列](../../../experiments/radishflow-tauri/scripts/connection.test.mjs)用合成输入检查端口、布局、缩放下的坐标换算、合并视口、拖动中请求保存、关窗返回及跨会话撤权。

## macOS 调试实窗

在[独立原型](../../../experiments/radishflow-tauri/README.md#脚本化实窗)构建 `native-smoke`，独立临时 HOME 下运行 `node scripts/native-smoke.mjs`。九段通过，结束后重建普通调试版。使用 WebView 脚本触发交互，未用系统鼠标、触控板或输入法复跑。

| 场景 | 观察 |
| --- | --- |
| [放置](../../../experiments/radishflow-tauri/scripts/native-smoke-model.js) | 取消预览不留历史。通过工具条、右键、双击和缩放后立即按 Shift+F10 打开设备库。搜索选型，单击或回车放置后选中新对象。撤销额外设备，四类共五台，无自动连线。拖动、放大、平移后保存 |
| [跨进程重开](../../../experiments/radishflow-tauri/scripts/native-smoke.mjs) | 比对图元、端口、位置与视口。取消拖动保持原状，完成拖动只标记布局。保存后清单、工作正文和 V0 字节不变。建模期间未启动计算 |
| 既有七段 | 保留进料、粘贴、正常与失败恢复、求解与复核时取消、空白与示例混库及重开。正常路径启动五次、采纳五次、保存三次。失败路径启动三次、采纳两次、保存两次。取消回收后仅算最近的 40 kW 一次 |

## 验证口径

根仓离线 `./scripts/check-repo.sh` 通过 3,340 项，其中工作台 189 项，忽略计时 1 项。Tauri 独立构建，前端 153 项、宿主全特性 18 项和严格 Clippy 通过。[架构图](../../architecture/architecture-map.html)更新桌面候选、命令、完整性与案例库节点，保留原关系。连接、断开、改接、删除和重做归 M04。未验证其他平台、建模案例求解、物性精度或交付兼容性。
