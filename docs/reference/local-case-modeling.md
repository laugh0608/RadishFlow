---
maintenance: normative
---

# 本机建模清单与布局

供 Studio 案例库、桌面和存储维护者核对本机建模工程的读写边界。清单记录工作基线与各版正式输入的依据。布局独立存放，任务、计算结果和物性包绑定只在会话内有效。[案例库](../topics/case-library.md)维护操作、离开保护、写入恢复和交付范围。

## 本机建模清单 v5

[建模案例](../architecture/studio-workbench-03-modeling.md#m02-空白案例与保存重开)使用独立的本机清单版本，沿用案例库目录、名称空间、写锁、大小上限和发布规则。工程仍为 `.rfproj.json` v4，单版交付仍为 v1。只支持旧清单的宿主应拒绝新清单。新宿主不会把示例、复刻或导入所得的清单改成 v5。

| 位置 | 读取和发布约束 |
| --- | --- |
| [case.json](../../apps/radishflow-studio/src/pr76_workbench/files/library/record/profile.rs) | `kind=radishflow.local-case`、`schemaVersion=5`。沿用名称、创建时间和软件版本字段。`caseId`、`documentId`、`v0.snapshotId` 是互异的 32 位小写十六进制 ID。禁止 `origin`、`externalOrigin` 和 `versions`，包括空值和空数组 |
| `requirements` | 仅有 `schemaVersion=4`、`requiredCapabilities`、`methodId`、`methodVersion`。依次声明流程计划及 PR76 稳态能力 v1，方法为 PR76 v1。不存在示例包 ID、指纹或组分表 |
| `v0` 与 `working` | V0 编号为 0，写入软件与创建软件一致。初始代次为 0，工作基线指向 V0，两者共用空白正文和摘要。工作副本记录最后写入软件与时间。工程保存推进代次，基线不变，按正文摘要区分与 V0 是否相同 |
| 正文 | 新建时写入不可变的 `v0.rfproj.json`。后续工作副本按摘要定位 `work-<sha256>.rfproj.json`，与 V0 完全相同则复用 V0。两份正文均校验清单中的文档 ID。首份还须为初始修订、空图和默认显示单位 |

[保存](../../apps/radishflow-studio/src/pr76_workbench/files/library/publish.rs)前核对会话、原路径、目录身份、预检凭据和原摘要。写入后回读目标正文和候选清单，再以替换正式清单为发布点。明确拒绝未修改时重复保存。打开时只载入已发布工作副本，不要求存在旧模板的标量历史，也不在本机准备示例物性包。

[恢复扫描](../../apps/radishflow-studio/src/pr76_workbench/files/library/recovery.rs)从已核验清单直接取得 V0、工作副本和所有冻结版本的保留路径。其他按摘要命名的正文只有在文件身份、摘要和对应案例的输入检查都通过时才隔离。来源不明、文档 ID 不符或正式清单损坏时保留原件，不根据文件时间或候选清单推断新工作副本。详见[混库与中断验证](../devlogs/2026-12/workbench-03-m02.md)。

未选包也能保存已应用的设备温压和计划热负荷。继承压力不写成显式值，编辑模式由正式值还原。清单不记草稿、非活动字段或显示单位。

[拓扑编辑](../architecture/studio-workbench-03-modeling.md#m04-拓扑事务)允许保存只有来源、只有目标或两端均未连接的流股。重开可按同一 ID 补接。删除设备后保存仍保留相邻流股和对端。清单不保存预览、撤销栈或已移除设备的恢复坐标。纯布局保存不改变工程代次，也不截断当前会话的重做。

## 本机建模清单 v6

普通保存和保存关闭在首次带包发布至 v6 前须[确认升级](../architecture/studio-workbench-03-modeling.md#m05-组分与选包)。[保全原件](../../apps/radishflow-studio/src/pr76_workbench/files/library/upgrade.rs)在案内 `v5-<摘要>` 逐字节保存旧清单、V0、工作正文和已有布局。确认后以替换清单为发布点。中断按正式清单重开，重试先核对备份。旧版可能无法读取 v6，不自动降级。

[清单核验](../../apps/radishflow-studio/src/pr76_workbench/files/library/record/profile.rs)保持文档、案例、V0 身份及工程 v4。`requirements.package` 为内置包 ID、版本、载荷指纹及工程组分 ID，须与实际正文、内置资源一致。撤销至无包为 `null`。`working.reviewStreams` 只含有配方且待复核的流股 ID。只保存同值复核时推进清单与布局代次，沿用工程正文和摘要。重开不恢复绑定、任务或结果，重绑后须手动恢复。示例 v1–v4 规则不变。

### 建模案例的独立布局 v1

[布局文件](../../apps/radishflow-studio/src/pr76_workbench/files/library/layout.rs)用于 v5–v7 工作副本。宿主按正式清单在本案目录定位 `layout-<generation>-<sha256>.json`，不接收前端路径。缺少该文件仍能读工程。空白 V0 不要求布局。工程 v4、单版交付 v1 和 egui 布局不变。

| 字段 | 含义 |
| --- | --- |
| `kind`、`schemaVersion` | 固定为 `radishflow.local-case-layout` 和 `1` |
| `caseId`、`documentId`、`generation`、`projectSha256` | 与本案、文档、工作代次及正文摘要逐项相等。不得借用同名或同修订案例 |
| `positions` | 设备 ID 到中心点 `{x,y}` 的映射，世界坐标绝对值不超过 1 000 000 |
| `viewport` | 自动适配为 `null`，手动视口为中心和倍率 `{x,y,zoom}`，倍率范围 0.0001 至 3 |

读入时拒绝重复键、未知字段和越界值。布局缺失、损坏或身份不符时按设备 ID 稳定排列并提示。仅设备集合有差异时保留匹配位置，补齐缺项。打开和临时定位均不写盘。原文件不可安全读取时禁止原位覆盖，修复可读的异常布局前另存 `layout-backup-<id>.json`。

[保存](../../apps/radishflow-studio/src/pr76_workbench/files/library/layout/publish.rs)在案例库写锁内复核原件身份及内容。纯布局以临时文件回读后替换为发布点，清单、工程代次和正文不动。联合保存先准备并回读新代正文与布局，再替换清单。旧布局只在发布后且原件核对无误时清退。恢复时按正式清单保留现用布局，核对残留文件名、归属、对应正文及真实设备集合后才隔离。无法确认的文件留在原处。

## 本机建模清单 v7

第一次冻结建模版本（含切换时保留尚未建版的输入）须明确确认。宿主在案内 `v5-<摘要>` 或 `v6-<摘要>` 保留旧清单、V0、工作正文与已有布局，再发布 v7。仅浏览、普通保存和返回已有版本无需升级到 v7。旧宿主应拒绝新版本。模板 v1–v4、工程 v4、布局 v1 及单版交付 v1 均不变。

- [清单](../../apps/radishflow-studio/src/pr76_workbench/files/library/record/profile.rs)沿用 v6 的工作依赖与 `working.reviewStreams`。V0 仍为空图、无包、无待复核项。非空 `versions` 沿用[版本记录](../topics/case-library.md#案例内的历史分支)的编号、父快照、时间、名称、说明和摘要。每项必须记录正文写入软件，并另有 `requirements`、`reviewStreams` 与 `layoutSha256`。禁止复刻及导入来源。
- [读取](../../apps/radishflow-studio/src/pr76_workbench/files/library/record/model.rs)逐份核对正文、文档 ID、能力、方法、组分和引用。依赖按该版声明核对，未选包为 `null`。待复核列表按 ID 升序且不重复，只含已有配方的流股。相同正文在复核前后可以分别建版。工作包必须匹配本机。旧版包版本或指纹不同时允许比较，阻止切换。正文损坏、身份冲突或声明与正文矛盾时阻止打开。
- 每个版本按摘要指向独立的[冻结布局](../../apps/radishflow-studio/src/pr76_workbench/files/library/layout/frozen.rs) `frozen-<摘要>.json`，保留建版时的代次。恢复时核对摘要、归属与设备，缺失或损坏则提示并按 ID 排列。工作布局按新代次另写。仅改布局不增版。切换时，已保存且与冻结图不同的布局、选择保留的未保存布局可分别留作 `layout-backup-<摘要>.json`。
- [切换](../../apps/radishflow-studio/src/pr76_workbench/files/library/publish/model.rs)遵守[离开保护](../topics/case-library.md#防止切换时丢失工作)。新版本、目标工作正文与工作布局全部就绪后只替换一次正式清单。清单与每个单文件仍各限 1 MiB。普通保存不改已冻结的正文、复核要求和布局。重开不复用运行资格，详见 [M08](../architecture/studio-workbench-03-modeling.md#m08-历史版本与独立复算)。
