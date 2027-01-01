---
maintenance: frozen
status: closed
---

# 工作台 03 · M08 历史版本与独立复算验收

2027-01-01，基于 `dev` 的 `8b842547` 后工作区。供开发与验收复跑[完整建模第八批](../../architecture/studio-workbench-03-modeling.md#m08-历史版本与独立复算)。范围为本机建模清单 v5–v7、工程 v4、布局 v1、无回路 PR76 与内置合成包。

## 版本与发布

- [工作台回归](../../../apps/radishflow-studio/src/pr76_workbench/tests/workflow/library/model_history.rs)覆盖从未选包的半图直接建版、首次升级授权检查、从 V0 分支、设备和流股 ID 保留、同正文复核、已保存与未保存布局保护、旧包只读对比、损坏拒绝及并发冲突。写入中断以子进程注入，按正式清单重开并重试。
- [输入比较](../../../apps/radishflow-studio/src/pr76_workbench/model_inputs.rs)按实际对象比较，校验创建祖先。普通保存、只改布局或重复正式输入均不增加历史版本。清单与恢复规则见[案例库](../../topics/case-library.md#本机建模清单-v7)。

## CLI v17 独立复算

[独立进程回归](../../../apps/radishflow-studio/tests/headless_cli/v17/quaternary/model_history.rs)在 V1 半图冷重开后核对原图，继续建成两个进料、两台加热器、一台阀和一台闪蒸罐，共七股流。冷重开后依次恢复 V1–V6。工作台先按 M07 核对资格，独立进程只接收实际工程保存件和包。

| 版本 | 可核对的结果 |
| --- | --- |
| V1 半图、V2 组分子集、V3 换源未复核 | 分别为缺项、暂不支持、待复核，未启动求解 |
| V4 复核后 35 kW | 与 V3 正文摘要相同，待复核列表清空。按 ID 对照设备、流股、相组成和收支 |
| V5 40 kW | 与 V4 修订相同、摘要不同，旧摘要拒绝。另一加热器仍为 25 kW |
| V6 299 K | 执行退出 4，失败阶段为 step，复现 `thermo.pr76.temperature_outside_cp_domain`，无流股结果 |

V4–V6 共三次查询、三次执行、两次旧身份拒绝。查询未计算。逐次核对临时目录文件未变。工作台使用同一求解核心，独立进程验证输入与运行一致性，不能证明工程物性精度。

## macOS 调试实窗

[脚本](../../../experiments/radishflow-tauri/scripts/native-smoke.mjs)使用独立临时 HOME，前十九段延续 M01–M07。[最后两段](../../../experiments/radishflow-tauri/scripts/native-smoke-history.mjs)使用另一份案例，版本编号独立于上表。

1. 将 M07 保存的 40 kW 建为 V1，保留 v6 原件。改至 35 kW 建 V2。切换时保留上次保存 42 kW 和随后应用的 43 kW，分别为 V3 和 V4。
2. 回到 V1，重绑并手动恢复，改为 45 kW 建 V5。核对父版本为 V1，原分支全部保留。再回 V2，结束窗口。该段启动与接收各六次。
3. 冷重开为 V2，确认物性后仍暂停，手动恢复只启动和接收一次。复查各版正文、布局、清单与工作基线，重算未改写文件。

## 复跑与边界

- 根仓离线 `./scripts/check-repo.sh` 通过 3,414 项，其中工作台 251 项，原有 4,096 进料大图计时忽略 1 项。无桌面特性的 `cargo test --locked --offline -p radishflow-studio --no-default-features --test headless_cli v17` 通过 22 项。
- [Tauri 原型](../../../experiments/radishflow-tauri/README.md#脚本化实窗)前端 192 项与生产构建通过，宿主全特性 18 项、格式及严格 Clippy 通过。实窗由脚本驱动，取消沿用受控回收。未测其他平台、人工输入设备、断电或生产打包。
- 仅验内置合成工程，子集求解、真实物性精度、任意工程、整案交付、迁移与回流未纳入。
