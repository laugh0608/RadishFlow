---
maintenance: frozen
status: closed
---

# DS1-L 加热器反算的 macOS 重启与分支复算

2027-01-02，在主仓 `dev` 的 `66d01aec` 上补验[保存与跨入口验收](../../topics/modeling/design-specifications.md#ds1-l-保存与跨入口验收)。macOS 27.3、arm64，使用独立临时案例库和内置四组分合成包。一个进料、一台加热器、阀和绝热闪蒸罐，共五股流。[共享会话与 CLI v17 进程回归](ds1-l.md)使用不同的双进料工程，分开计证。

## 两次启动

1. 首窗从空白建案，保存手动 35 kW 为 V1。以 357 K 为目标试算。预览保留旧结果，采纳后暂停并清空结果，显式复算达标。关闭任务，普通保存仍基于 V1。撤销和重做分别恢复两种输入，复算后将采纳值另存为 V2。
2. 首个进程退出后再启动。重开 V2 时无旧结果与撤销记录。重绑、预检就绪并显式恢复后复算。从 V1 继续，手动设为 40 kW，保存为 V3。再从 V2 继续并复算。三次从保存件进入时均先暂停。
3. [宿主外校验](../../../experiments/radishflow-tauri/scripts/native-smoke-heater-history.mjs)独立读取清单、工程和布局。V2 与 V3 均以 V1 为父版本，原 V1、V2 的工程及布局字节未变，最终工作副本回到 V2。工程中保留负荷计划，流股相结果为空。

| 版本 | 计划负荷 / W | 加热器出口 / K | 取得正式读数的操作 |
| --- | ---: | ---: | --- |
| V1 | 35000 | 354.3824819635605 | 首次计算、撤销、从 V1 继续 |
| V2 | 39087.17952767505 | 357.00000000001296 | 采纳后复算、重做、冷重启、从 V3 返回 |
| V3 | 40000 | 357.57781718855733 | 从 V1 改负荷后计算 |

[实窗脚本](../../../experiments/radishflow-tauri/scripts/native-smoke-calculation.js)按流股 ID 读取流股表的温度、压力、总摩尔流量和总摩尔焓。每次读取 20 个值，V1 三次及 V2 四次分别完全一致。八次正式求解均经过结果校验，另一次为隔离试算。加热器出口压力为 5,000,000 Pa，流量为 10 mol/s，气液两支流量和与入口之差小于 `1e-8 mol/s`。

## 复验命令与结论

从 [Tauri 原型目录](../../../experiments/radishflow-tauri/README.md)执行，实窗按当次授权运行，每窗最多 45 秒。

```sh
(cd src-tauri && cargo build --offline --locked --features native-smoke)
node scripts/native-smoke.mjs --heater-history
(cd src-tauri && cargo build --offline --locked)
```

首次运行通过，两窗均正常关闭并排空任务，已重建普通调试版。无需修改代码或复测。结论限于本机的输入恢复与复算一致性。未验证其他平台、实测物性精度或通用有界搜索。

同期 [D3 来源核查](../../thermo/pr76-source-review.md)单独记录。未改变参数、许可状态与适用域。
