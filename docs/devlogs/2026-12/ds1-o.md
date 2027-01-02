---
maintenance: frozen
status: closed
---

# DS1-O 气量桌面接入、案例库锁与 D3 勘误

2027-01-02，在主仓 `dev` 的 `92686ff3` 上验证工作区。供工作台维护和验收人员复核本机案例库写入与[气量反算](../../topics/modeling/design-specifications.md#ds1-o-桌面气量反算)。本次使用 macOS 临时目录和内置合成四组分，不作真实物性精度或其他平台结论。

## 案例库锁

[原目录锁](../../topics/case-library.md)依赖文件关闭。独立实验把子进程停在执行新程序前。父进程仅关闭文件时，另一把锁仍返回 `WouldBlock`，执行新程序后即能获取。显式解锁时两次均可获取。符合[文件锁的描述符语义](https://doc.rust-lang.org/std/fs/struct.File.html#method.try_lock)。无法追溯确认所有历史偶发冲突都来自同一原因。

| 本机独立对照 | 仅关闭时遇阻 | 显式解锁后遇阻 |
| --- | --- | --- |
| 四个独立目录，另三路启动无关子进程 | 449 / 96,000 | 0 / 48,000 |
| 工作台列出案例后新建空白案，四路启动无关子进程 | 28 / 500 | 0 / 500 |
| 同一工作台路径，无并发子进程 | 0 / 200 | 0 / 200 |

工作台对照每次重新创建独立库。另在[存储回归](../../../apps/radishflow-studio/src/pr76_workbench/files/library/storage.rs)中保留重复描述符，验证真实持有者仍能阻止另一写入。覆盖并发子进程和未发布案清理。[交付回归](../../../apps/radishflow-studio/src/pr76_workbench/tests/workflow/library/delivery.rs)检查目标被锁时保留旧文件并释放源库。未引入等待重试或串行化。先跑锁及中断专项 12 项，再以离线 `./scripts/check-repo.sh` 验证根仓 3,566 项通过，忽略既有计时 1 项。

## 桌面任务

沿用 [DS1-M 基准](ds1-m.md)。从 35000 W 正式结果出发，按绝热闪蒸罐及实际气相出口发起任务。输入 18 kmol/h、35 kW 和 40000 W，预检为 5 mol/s 与 35000–40000 W，负荷与 38160.353089 W 的独立基准相差小于 0.001 W。

- [派发回归](../../../apps/radishflow-studio/src/pr76_workbench/tests/workflow/library/equipment/automatic/design/vapor/desktop.rs)覆盖过期读数、液相冒用、错误单位、温度任务互斥、撤权、重连、诊断、文件变化、预览撤回、一次性采纳、正式验证取消与重试、撤销。进度测试暂缓真实试算的回执，核对进度不签发候选。最初误用正式计算等待函数，改为试算等待并明确断言旧结果保留。
- [前端回归](../../../experiments/radishflow-tauri/scripts/preflight.test.mjs)验证读数、阶段、收支及授权，拒收错误进度和借用的判定。额外采集三项派发回归的 58 组临时视图与回复，按整帧或增量交给前端 `receive`，全部通过。未保留采集代码或原始帧。
- Rust 设计规格专项 50 项通过。Tauri 独立执行离线前端测试 199 项、类型检查与构建，宿主全特性测试 18 项和严格 Clippy 通过。未改变工程、清单、CLI、物性算法或宿主调用权限。

根仓在接入后再次执行 `CARGO_NET_OFFLINE=true ./scripts/check-repo.sh`，治理、文本、格式、严格 Clippy 和 3,569 项测试通过，忽略既有计时 1 项。另跑目录审计无问题。全量体量审计列出 60 个本次未修改的超限文件。单独核对新增文件的行数、字节数及行长均符合限制。

## macOS 定向实窗

2027-01-02 在 [Tauri 工作台](../../../experiments/radishflow-tauri/scripts/native-smoke.mjs)分别运行气量与温度自检。每轮使用独立临时 HOME 与空白案例，从画布建图开始。首个试算暂缓宿主接收，确保可以在界面取消。未阻塞求解线程。完成后恢复普通调试版。

| 入口 | 输入和正式结果 | 观察范围 |
| --- | --- | --- |
| `--vapor` | 18 kmol/h、35 kW、40000 W。采纳 38160.35330295563 W，正式结果距 5 mol/s 不超过 1e−8 mol/s | 同次重试的 8 条求解阶段回执均保留原正式结果及 35000 W。确认后撤值，正式验证后才显示达标。气相读数再次打开时目标为空 |
| `--heater` | 357 K、0 W、50 kW。采纳 39087.17952767505 W，正式温差不超过 1e−4 K | 复测温度任务的设备与读数入口、取消和正式复算。原有温度流程仍可用 |

两轮均验 Tab 焦点循环、第一次试算取消后回收、重试、预览默认焦点与撤回、单次采纳、主动复算、恢复自动计算和页面重连。每轮只发布初始及复算两份正式结果，无隐式保存。重连后保留正式工况，未复用目标、预览或候选。失败诊断和文件变化由离线回归覆盖。未验气量采纳后的保存、重启、分支切换或 CLI 对照。

在 `experiments/radishflow-tauri` 下执行。实窗须另获当次授权，脚本每轮限时 45 秒。

```sh
export CARGO_NET_OFFLINE=true
npm_config_offline=true npm run build
cd src-tauri
cargo build --offline --locked --features native-smoke
cd ..
node scripts/native-smoke.mjs --vapor
node scripts/native-smoke.mjs --heater
cd src-tauri
cargo build --offline --locked
```

## D3 勘误

[原刊对照](../../thermo/pr76-source-review.md#原刊与汇编的温度核对)未确认两篇论文有可据以更改观测的勘误。保留原刊和汇编两组温度标注，113 行候选不评分，原七组 221 点口径不变。待合法原表或勘误正文。未调整适用域、参数或分发条件。

## 架构图核对

[架构图](../../architecture/architecture-map.html)静态复核工作台协议、案例库、通用反算与 D3 证据四处节点及依据锚点。221 个节点和 427 条上游关系保持不变。本轮未复测架构图浏览器交互。
