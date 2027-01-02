---
maintenance: frozen
status: closed
---

# DS1-G · 多模型任务与能力预检

2027-01-01，基于 `dev` 的 `dc8c802d`。供维护者复核[多模型接入首批](../../topics/modeling/design-specifications.md#ds1-g-多模型任务与能力预检)。本批覆盖 Studio Rust 共享层与工作台 03 的本机建模会话。没有启动原生窗口、接入 Tauri 页面或执行 PR76 反算。

## 变更与证据

- [共享预检](../../../apps/radishflow-studio/src/design_specifications/preflight.rs)提取任务代次、流程与原计划快照、策略判断。两个模型使用不同的引用、检查凭据与诊断。[QS3 回归](../../../apps/radishflow-studio/src/design_specifications/tests.rs)保留 EO 装配、显式尺度、运行与采纳资格。PR76 工程不能套用该任务。
- [加热器任务](../../../apps/radishflow-studio/src/design_specifications/heater/mod.rs)允许从设备开始或带入同次结果的出口。检查目标与释放量属于同一台定负荷加热器。目标和区间留空，由调用者填写。只读预检以序贯模块为支持策略，不检查区间内能否得到解。
- [工作台入口](../../../apps/radishflow-studio/src/pr76_workbench/design.rs)按正式工况重建 M07 清单，保留原定位和运行失败诊断。会话[物性包](../../../apps/radishflow-studio/src/pr76_edit_session/binding.rs)复用已装配焓模型的共同 Cp 温区。预检只读内存中的当前绑定。后续试算仍须查验专属目录、清单和载荷，按原绑定重读并在接收前复核。

## 工作台回归

[新增 10 项](../../../apps/radishflow-studio/src/pr76_workbench/tests/workflow/library/equipment/automatic/design.rs)使用独立临时案例，从空白建图，经现有工作台命令配置设备。部分测试显式运行已有 PR76 正向流程，以取得真实的结果引用。

| 核对项 | 结果 |
| --- | --- |
| 手填与带入 | 无结果时可手填。带入只返回同一生产者的观测值。旧结果标识、跨设备或错误端口、定温设备、受管示例均拒绝 |
| 热负荷与温区 | 验证 K、°C、W、kW 及显式单位冲突。功率边界允许负数和零，非有限数、空值、颠倒或相同端点拒绝。目标 300 和 1000 K 允许，299 和 1001 K 拒绝。299 K 进料定位到对应 Feed |
| 资格变化 | 两台加热器的 35、25 kW 按设备 ID 区分。只改负荷再撤销，即使文档修订不变，旧检查也失效。任务改回、相同包重绑、冷重开和结果替换同样拒绝 |
| 正式工况 | 组分子集、换源待复核、脏稿、粘贴预览、后台未回收分别阻止预检。预检不改变正式值、历史、运行模式或结果 |

## 验证范围

```sh
cargo test --locked --offline -p radishflow-studio --no-default-features --lib -- design_specifications:: automatic::design
CARGO_NET_OFFLINE=true ./scripts/check-repo.sh
```

无默认特性定向测试通过 63 项。根仓治理、文本、格式、严格 Clippy 和工作区测试通过，共 3,499 项通过，0 失败。沿用 1 项 4,096 股进料大图计时忽略设置。定向结果不重复累计。

工程 v4、建模清单 v7、CLI v17、依赖和热力学算法未改。合成包的 Cp 温区不授予 EOS 适用域或真实工程精度资格。批次 H 至 L 的数值、写入、调度、桌面和独立复算仍待实施。
