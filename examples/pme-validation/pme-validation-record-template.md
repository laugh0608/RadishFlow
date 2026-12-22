---
maintenance: living
---

# PME Validation Record Template

本模板供验证人员记录一次真实宿主、一次注册范围的人工验收。执行条件与预期见[复验矩阵](../../docs/capeopen/pme-validation.md#单入口单出口复验矩阵)。逐项填写实际观察，未能执行的项目标明原因，不能以托管回归或其它宿主的结果补填。

建议文件名：`YYYY-MM-DD-<pme>-<scope>.md`

```text
Date:
Validator:
RadishFlow commit:
OS:
Host hardware architecture:
Guest OS architecture (or native):
Emulation (yes/no, details):
PME process architecture:
COM host / native DLL architecture:
CAPE-OPEN interface version:
PME:
PME version:
PME bitness:
Registry scope:
Comhost path:
Dry-run command:
Registration command:
Unregistration command:
Preflight result:
Warnings accepted:
Register post-check:
Discovery:
Activation:
Identity:
Parameters:
Project / package id and version / compound order:
Ports:
Connection:
Validate:
Calculate:
Report:
Single-inlet / single-outlet positive case:
Changed Feed / recalculation / component flows / saved configuration:
Product TP / flow / composition / phases / host equilibrium / zero flow:
Reordered / missing / extra / ambiguous compounds:
Double-outlet rejection (water-ethanol / binary hydrocarbon):
Feed read failure / Product flash failure / partial updates:
Success → failure → correction → rerun / previous result invalidation:
Disconnect / reconnect / case close / release:
Unverified scenarios and reasons:
Unregister:
Unregister post-check:
Logs:
Decision:
Follow-up:
```

补充建议：

- `Register post-check` 记录三棵 registry tree 是否按顺序确认存在
- `Unregister post-check` 记录三棵 registry tree 是否按顺序确认删除
- `Logs` 至少写明本地 `artifacts/registration-validation/...` 目录、execution log 文件和任何 PME 截图/诊断输出的存放位置
- `Decision` 建议直接写 `Pass`、`Blocked` 或 `Fail`
