---
maintenance: frozen
status: closed
---

# DS1-H · 隔离试算与候选证据

2027-01-01，基于 `dev` 的 `99b83607`。本批验证[本机建模案例的 PR76 加热器反算](../../topics/modeling/design-specifications.md#ds1-h-隔离试算与候选证据)。工作台 Rust 会话同步独占执行，返回试算标识。候选只读，按任务和标识重新取得。未改 M07 调度、M08 版本、工程 v4、清单 v7 和 CLI v17。

## 交叉反求

[工作台回归](../../../apps/radishflow-studio/src/pr76_workbench/tests/workflow/library/equipment/automatic/design/trials.rs)从空白新建 Feed → Heater → Valve → 绝热 Flash Drum，使用[既有正向工况](../../topics/studio-main-workflow.md#新建工程与-cli-v17-对照)。先取得两个正式计划的未舍入温度，再分别以另一个计划作为试算起点。以下读数来自本机合成包，末位可能随平台变化。

| 正式负荷 | 目标温度 K | 原始定温负荷 W | 候选负荷 W | 定负荷回算温度 K |
| --- | ---: | ---: | ---: | ---: |
| 40 kW | 354.3824819635605 | 34999.999997982624 | 34999.999999998385 | 354.382481963547 |
| 35 kW | 357.57781718855733 | 39999.999997926716 | 39999.99999998047 | 357.57781718854574 |

首轮原始 TP 负荷与 35 kW 相差约 2.02 微瓦，未通过交叉反求的 1 微瓦断言。核查发现[默认 TP](../../../crates/rf-flash/src/pr76/tp_flash.rs)和[正向 PH 内部 TP](../../../crates/rf-unitops/src/pr76/units.rs)的逸度与物料平衡容差不同。把整遍容差收紧会改变入口焓流，仍未通过。

最终两遍完整流程均沿用原设置。只对所选出口按 PH 内部的 `1e-12` 容差调用现有 TP 求值，减去未改变的实际入口焓流，保留原始定温证据。等温等压转送的焓流不变。未改热力学内核或测试限值。两组负荷偏差均小于 0.020 微瓦。定负荷回算核对入口、出口、温差与全流程收支。两端共用内核，证据只覆盖合成工况的一致性。

## 拒绝与隔离

- **数值。** 等压 330 K 对应 0 W，降压至 4 MPa 后同温仍需热负荷。325 K 接受负值。闭区间端点允许，越界一个可表示值即拒绝，不启动第二遍。另一台设备保留原负荷，另一支路的 PH 失败保留阶段和内层诊断。
- **收支。** [破坏性输入回归](../../../apps/radishflow-studio/src/design_specifications/heater/trial/balance/tests.rs)只改内存副本。覆盖生产者、顺序、进料、分流比例、相、焓流、缩放尺度和各组分。即使步骤与结果表同时被改到一致，收支不闭合仍无候选。
- **物性与资格。** [会话回归](../../../apps/radishflow-studio/src/pr76_workbench/tests/workflow/library/equipment/automatic/design/guards.rs)在独立临时目录模拟清单丢失、同内容换文件、换目录、两遍间及接收前改载荷。覆盖四个阶段边界和两遍求解中的取消，重试、任务改回、负荷撤销、放弃脏稿和同包重绑不能恢复旧候选。对照正式快照、计划及绑定实例，试算不覆盖正式读数。

## 验证范围

```sh
cargo test --offline --locked -p radishflow-studio --no-default-features --lib -- design_specifications:: automatic::design
cargo test --offline --locked -p radishflow-studio --lib -- delivery::import::consent
CARGO_NET_OFFLINE=true ./scripts/check-repo.sh
```

定向通过 76 项，含新增 13 项。首次全仓检查在既有导入授权测试遇到一次 `studio.case.locked`，该组单独复跑 7 项通过，未修改锁或导入测试。全仓复跑中该项通过，首次锁失败的原因未确定。

补齐本记录后，全仓离线复跑通过治理、文本、格式和严格 Clippy 检查，工作区测试通过 3,512 项，0 失败。沿用 1 项 4,096 股进料大图计时忽略设置。定向结果不重复累计。

本批没有启动实窗。后续按 DS1-I 至 L 分别完成差异与采纳、调度与正式复算、桌面交互、跨入口对照。
