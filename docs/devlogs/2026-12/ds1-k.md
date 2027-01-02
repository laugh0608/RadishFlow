---
maintenance: frozen
status: closed
---

# DS1-K 加热器反算与 D3 温压回归

2027-01-02，基于 `dev` 的 `ebb044f2` 和 [DS1-I、J](ds1-ij.md) 工作区改动。在工作台 03 接入[本机建模加热器任务](../../topics/modeling/design-specifications.md#ds1-k-工作台加热器反算)。内部协议 v1 增加一次性动作和只读状态。宿主权限、工程 v4、建模清单 v7、物性包 v2 与 CLI v17 格式不变。

## 会话和页面

[Rust 派发测试](../../../apps/radishflow-studio/src/pr76_workbench/tests/workflow/library/equipment/automatic/design/desktop.rs)覆盖真实出口身份、错误输入与重试、预览冒用和重复采纳、后台回收中重连。[前端校验](../../../experiments/radishflow-tauri/scripts/preflight.test.mjs)对照阶段、运行、工况与结果身份。页面只能提供设备或当前读数引用、目标和范围，不能指定采纳值。

## macOS 实窗

在 macOS 27.3 的调试窗口运行[定向脚本](../../../experiments/radishflow-tauri/scripts/native-smoke-calculation.js)，使用独立临时目录和内置四组分合成包。

1. 从 35 kW 工况的正式结果打开加热器，输入 357 K、0 W 和 50 kW。首次试算暂停自动计算，取消并等回收，原读数保留且无可采纳候选。
2. 再次试算，预览默认聚焦取消。撤销确认后原读数不变。重新预览并采纳，正式计划负荷变为 `39087.17952767505 W`，旧结果失效，无自动求解或二次采纳。
3. 显式复算经历求解和物性复核，获得新结果。出口温度与目标相差不超过 `1e-4 K`。手动恢复自动计算后仍为该结果。从读数打开时目标为空。重载页面后保留正式结果和计划，旧任务消失。

窗口由脚本自动聚焦、操作与关闭。Tab、Shift+Tab 和方向键为合成事件。预览取消向对话框发送 Escape 对应的 `cancel` 事件。未验证实体键盘、其他平台或普通版交互。重载沿用同一宿主，保存、冷重开和独立进程复算留给 DS1-L。

## D3 并行验证

[温压规则及 40 组对照](../../thermo/pr76-domain-review.md)覆盖纯组分和二元对。30 组在进料、加热器 PH 或节流压力处失败，均不发布部分结果。10 组域内通过。回流加速回退、初值和最终复验另由内核测试覆盖。实窗仍使用原合成包，未验证真实轻烃精度或再分发资格。

## 离线检查

根仓执行 `CARGO_NET_OFFLINE=true ./scripts/check-repo.sh`。首次 CLI 历史快照测试遇到 `studio.case.locked`。保持锁与断言不变，单项和 CLI 全部 169 项复跑通过。将历史快照与两项 EOS 声明测试并行复跑三轮均通过，首次冲突原因未确定。原配置全仓复跑通过治理、文本、格式、严格 Clippy 和 3,543 项测试，忽略大图计时 1 项。

在 `experiments/radishflow-tauri` 单独运行以下检查。前端 195 项和宿主 18 项通过。实窗只跑加热器，结束后重建普通调试版。

```sh
npm test
npm run build
cd src-tauri
cargo fmt --check
cargo test --offline --locked --all-features
cargo clippy --offline --locked --all-targets --all-features -- -D warnings
cargo build --offline --locked --features native-smoke
cd ..
node scripts/native-smoke.mjs --heater
cd src-tauri
cargo build --offline --locked
```
