---
maintenance: frozen
status: closed
---

# DS1-I、J 加热器采纳与正式复算

2027-01-02，基于 `dev` 的 `ebb044f2`。在工作台 Rust 会话验证[本机建模案例](../../topics/modeling/design-specifications.md#ds1-i-差异预览和单次采纳)。用内置四组分合成包，保持工程 v4、建模清单 v7、CLI v17 和桌面协议。未接 Tauri 界面，未验实窗、保存后独立复算或真实物性精度。

## 从候选到计划

[采纳回归](../../../apps/radishflow-studio/src/pr76_workbench/tests/workflow/library/equipment/automatic/design/adoption.rs)从 35 kW 反求 357 K 出口，另一台加热器固定 25 kW。分别保留继承压力与显式 4 MPa。核对未舍入负荷、区间余量和温差，检查计划之外的流程与修订不变。一次撤销恢复原工况，重做恢复所采纳负荷。零负荷同值采纳保留旧读数和重做分支。

预览替换、取消确认、任务改回及丢弃未决进料均不允许复用旧确认。分别在预览和采纳前改清单或载荷，拒绝后恢复原字节仍需重新试算。

## 从暂停到新结果

[调度回归](../../../apps/radishflow-studio/src/pr76_workbench/tests/workflow/library/equipment/automatic/design/scheduling.rs)复用[四单元工况](ds1-h.md#交叉反求)。取 35 与 40 kW 两次完整精度出口温度，交叉反求并采纳，负荷与对应原值相差不超过 `1e-6 W`。正式复算再跑进料、加热器、节流阀和绝热闪蒸，按正式出口核对原目标。

- **身份与读数。** 同值与改值都要取得新运行、新结果。两阶段之间没有可用正式读数。仅在副本中改动返回的对照报告，核对温差超限与证据缺失的不同判定，宿主正式结果保持不变。取消后恢复自动计算所得读数不能替代原任务的显式复算。
- **撤权与回收。** 让线程先完成，再取消已排队的成功或失败试算，以及正式求解或文件复核。回收前拒绝重试和恢复自动计算，回收后允许按当前资格重新请求。覆盖丢弃任务、改回、编辑草稿、断线重连、离开工程和旧取消请求。
- **物性文件。** 在后台完成后、宿主接收前分别更改清单或载荷。试算拒收并保留诊断。若装包时清单已经损坏，接收时的再次失败须保留首个装包错误及原有正式读数。正式复核发现载荷变化时撤销绑定。两种情况均不能给出达标结论。

## 验证

```sh
cargo test --offline --locked -p radishflow-studio --no-default-features --lib -- design_specifications:: automatic::design
cargo clippy --offline --locked -p radishflow-studio --all-targets -- -D warnings
CARGO_NET_OFFLINE=true ./scripts/check-repo.sh
```

定向测试 88 项通过，含本批新增 12 项。根仓离线治理、文本、格式和严格 Clippy 通过。全仓测试 3,524 项通过，按配置忽略大图计时 1 项。架构图静态核对 221 个节点、427 条上游关系。[D3 温压查证](../../thermo/pr76-domain-review.md)独立记录，未改变本轮求解条件。
