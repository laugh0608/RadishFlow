---
maintenance: living
---

# VB-D02 稳定变量引用契约

更新时间：2026-12-31

## 用途与状态

供 Studio 与 CLI 维护者核对稳定标识、资格重验与跨会话边界。文件编码与展示规则由对应专题维护。

2026-11-12 所有者认可 [变量与对象浏览器](../variable-and-object-browser.md#稳定身份与路径) 的引用解析规则、持久创建标识及旧工程显式初始化。Studio 首批流程标量的复制和跳转已接通。项目存储、迁移与兼容见 [存储契约](identity-storage.md)。持久关注归 VB-D03，外部协议归 VB3。

## 现有身份与生命周期核对

| 核对项 | 当前行为及对引用的影响 |
| --- | --- |
| 变量定位 | `VariableId` 由 `DocumentId`、`UnitId` / `StreamId`、输入或结果分区和 `VariableField` 组成。`ProjectQuery` 以 `ProjectObjectRef` 和 `ProjectField` 在指定工作区内读取。对象显示名可重复或修改。设备工况使用任务 ID 加工况 ID，共同几何归所属任务。见[变量标识](../../../crates/rf-app/src/variable_reference.rs)、[变量描述](../../../crates/rf-ui/src/variable_browser/variables.rs)、[工程查询](../../../crates/rf-ui/src/project_query/mod.rs)。 |
| 保存、另存与重开 | 现有保存链序列化同一文档 ID 和工程对象，另存成功后将工作区路径切到目标，保存失败保留原路径与基线。加载用文件内 ID 构造新的工作区及运行会话。已有 macOS 代表验收中，另存副本和原工程的完整 JSON 相等。见 [生命周期入口](../../../apps/radishflow-studio/src/document_lifecycle_driver.rs)、[另存实窗记录](../../devlogs/2026-11/2026-W46.md#2026-11-11af3-关闭与原生另存补验)。 |
| 删除、恢复与重建 | 流程单元、流股的已分配 ID 在当前工作区保留，撤销恢复原对象。重开只用文件中仍存在的对象重建已分配集合。单元分配器从 `1` 开始寻找可用编号，已删除且未保存进文件的旧 ID 因此可能被重用。见 [工作区](../../../crates/rf-ui/src/state.rs)、[单元分配](../../../crates/rf-ui/src/state/actions.rs)。 |
| 查询上下文 | 会话、修订和快照资格约束读取时的输入与结果。新会话会拒绝旧 `ProjectInputContext`，却仍可按当前对象身份查询。AF4c 的 `file_sha256` 绑定整份磁盘快照，内容变化即失效。见 [上下文回归](../../../crates/rf-ui/src/project_query/tests.rs)、[CLI 快照条件](../variable-and-object-browser.md#输入身份与请求结构)。 |

## 解析规则

**以用户当前打开的工程为解析范围。** 粘贴前后均显示当前工程的名称和文件位置。同 ID 副本由用户通过原工程打开流程主动选择。解析只查询当前可编辑工作区，项目切换会取消待完成的定位。解析器不扫描磁盘、最近项目或其他工作区。

[指定版本与现场时刻的回查](../../architecture/plant-relationships.md#三种查找方式)另需授权范围和配置依据。能在当前副本中定位继承的对象，不保证它仍对应原签发记录中的实物。现有引用文本和解析顺序不变。

| 场景 | 解析结果 |
| --- | --- |
| 原工程普通编辑、重命名、移动、保存重开 | 文档 ID、对象类型、对象 ID、创建标识与字段一致时定位。展示当前名称、值、单位、来源和结果资格。 |
| 另存成功或打开操作系统复制的文件 | 副本保留文件中已有的身份。在副本内可定位继承的对象。另存切换工作区路径后，展示该副本的当前值。取消或保存失败时继续在原工作区解析。 |
| 原件与副本分叉 | 共同继承的对象仍可在当前打开的分支定位。分叉后独立创建的对象分配不同创建标识，即使两边使用了同一对象 ID。旧引用在缺对象的一侧报缺失，在复用 ID 的一侧报身份不匹配。 |
| 删除、撤销及重建 | 删除时对象缺失。撤销或重做若恢复同一对象则恢复其创建标识。重新创建始终分配新标识，同一会话及保存重开后均拒绝旧引用。 |
| 打开不同 `DocumentId` 的工程 | 报工程不匹配，即使存在同名、同类型、同 ID 的对象。禁止按名称、序号、文件名或其他字段推测。 |
| 模型对象复制或未来导入 | 新建对象归目标工程并分配新创建标识。原引用仍指向来源对象。跨工程映射随显式导入或回放功能审定。 |
| 未建立身份记录的旧工程、未知格式只读页 | 旧工程继续使用现有浏览路径，稳定引用功能提示身份未建立。未知格式只读页提示工作区不可用。两种情况都不尝试读取上一个工作区。 |

### 持久身份前置条件

工程保存类型化对象 ID 与不可变的**创建标识**。创建时分配，删除和撤销纳入同一输入事务，保存和恢复随对象处理。各副本独立分配。连接和求解计划继续使用原对象 ID。复制稳定引用只对已在当前目标成功保存身份的对象开放，保存失败时保留既有基线。

旧工程由用户显式初始化并保存身份。共同继承的副本需要从已保存身份的版本复制。两份历史副本分别初始化会得到独立创建标识，缺少原始标识的旧副本无法证明对象相同。存储格式、兼容保护与失败恢复见 [存储契约](identity-storage.md)。

### 文本格式与读取

```text
rfvar:1/<document-id>/<unit|stream>/<object-id>/<creation-id>/<inputs|results>/<field>
rfvar:1/doc-demo/unit/heater-1/b91c614d-4a7a-4d0e-82ba-09c82da255ba/inputs/outlet_temperature
```

- 首批字段为现有目录已描述的单元输入 `name`、`outlet_temperature`、`outlet_pressure`、`outlet_a_split_fraction`，以及流股输入 `name` 与输入 / 结果中的 `temperature`、`pressure`、`molar_flow`。输入和结果使用不同分区。组成、相、设备记录和动作留待各自增量。端口定位到已连接流股的同一引用。
- 固定段和字段令牌显式登记并区分大小写。文档、对象和创建标识按原始字符串逐段编码，ASCII 字母、数字及 `-._~` 原样保留，其余 UTF-8 字节使用大写 `%HH`。先分段，再严格解码一次。拒绝空段、非法 UTF-8、非法转义和非规范编码。ID 区分大小写，保持原有 Unicode 字节序列。v1 暂无别名，未知版本单独拒绝。显示名称、单位、文件路径、会话、修订与快照不进入引用。
- 解析错误区分格式错误、版本不支持、当前工作区不可用、工程不匹配、字段类型尚未纳入、对象缺失、创建标识不匹配和对象上无该字段。结构和版本通过后校验工作区与文档，再查对象、创建标识和字段。格式有效但超出首批字段表时提示覆盖范围。字段存在但未指定、无结果、过期或失败时照常定位，数值按现有资格展示。
- 入口为浏览器中的复制引用与粘贴跳转。输入定位到原编辑器，结果定位到浏览器中的精确字段。解析复用 `ProjectQuery`，草稿确认后再次核对会话与目标。跳转只改变浏览或定位状态。见 [浏览器定位](../../../apps/radishflow-studio/src/studio_gui_shell/variable_browser/navigation.rs)。

### 从单元格复制引用

VB3 远期拟让参数表、结果表与浏览器对同一字段给出相同的稳定引用。可读路径用于辨认位置，复制数值只取有资格的值。粘贴引用只定位或生成[外部绑定预览](external-automation.md#从字段到研究工具)，不携带写权限、工程快照或运行结果。

拟对照同一流股的输入与结果，核对引用分区不同。修改显示单位或对象名称后，仍应定位原字段。缺少已保存身份或不在首批字段表内时说明原因，不用位号拼接引用。PR76 加热负荷、塔板位置等需另审能力，当前不扩展 `rfvar:1` 或 CLI v8。

## 实施验收

| 场景 | 通过条件 |
| --- | --- |
| 文本与字段 | 编解码往返，覆盖中文、空格、`/`、`%`、大小写和不同 Unicode 字节序列。非法编码、未知版本、非法分区组合、未纳入字段及对象上缺字段得到明确拒绝。 |
| 原工程 | 复制引用后修改显示名，保存重开仍跳到原字段。删除后定位失败，Undo 恢复。保存删除并重开，重建同 ID 对象后旧引用报身份不匹配。 |
| 副本与其他工程 | 原件另存和系统复制后均能找到继承对象。原件、副本各自改值，只显示当前打开的一份。两侧独立创建同 ID 对象不能互相定位。不同文档和未初始化的历史副本拒绝。另存失败后仍在原工程解析。 |
| 资格与副作用 | 结果引用覆盖 Current、Stale、Missing、Failed。旧快照、模板和草稿不被当作当前值。草稿确认取消保持原选择，切换会话取消旧导航。验证工程修订、未提交输入、文件内容和运行状态不因复制或跳转变化。 |
| 存储兼容 | 旧格式正常打开，显式升级取消或失败保留原文件。保存重开恢复身份，旧写入器对新能力按现有只读和写入保护处理。 |

阶段验证见 [W46](../../devlogs/2026-11/2026-W46.md)。

## VB3 CLI 只读查询首片

2026-11-15 项目所有者确认后实施。调用场景为维护者复核 Studio 保存后的正式输入。沿用 VB2 双进料实窗验收工程 `VB2-Batch.rfproj.json` 的 r3 副本，外层 v4，已保存对象身份和关注清单。复核 `stream-feed-a` 的输入总摩尔流量 `10 mol/s`，以及 `stream-liquid` 的结果总摩尔流量 `Missing`。用公开算例复现时，在 Studio 对临时副本启用并保存稳定引用，将进料 A 保存为 `10 mol/s`，重开后复制两条引用。自动验收复用同一 Studio 生命周期准备样本。 [公开算例](../../../examples/flowsheets/feed-mixer-flash-binary-hydrocarbon.rfproj.json) · [VB2 实窗证据](../../devlogs/2026-11/2026-W46.md#2026-11-14-vb2-进料流量批量编辑首片)

### 请求与响应

`--headless query <request.json>` 的 `schema_version: 8` 只接受 `stable_variable` 查询。请求字段为 `schema_version`、`project` 和 `queries`。相对路径以请求文件为基准，查询 ID 非空白且唯一，可用空列表读取工程头。保持严格 JSON 校验。复用样例时，将 `project` 和 `reference` 换成自己的保存文件与 Studio 复制的完整引用。

```json
{
  "schema_version": 8,
  "project": "VB2-Batch.rfproj.json",
  "queries": [
    {
      "id": "feed-a-flow",
      "query": {
        "kind": "stable_variable",
        "reference": "rfvar:1/vb2-batch-native-review/stream/stream-feed-a/1d8a0644-26f9-430c-96e1-2943f578a703/inputs/molar_flow"
      }
    }
  ]
}
```

- 复用 v7 的计划读取覆盖，为 v8 `query` 单独启用已知对象身份及关注清单存储能力。工程外层仍为 v4。可识别但无已保存身份的工程按 `object_identities_unavailable` 返回查询错误；未知必需能力仍整份保护，工程头返回只读原因，查询项返回 `unsupported_capability`。
- 用现有 `StableVariableReference` 解析并核对已加载工程，再由 `ProjectQuery` 读取字段。沿用首批标量表及现有流字段序列化形状，在成功项 `value` 中附上规范 `reference`，`variable.writable` 为 `false`。数字沿用 SI，`variable.source` 复用字段来源。工程头的 `read_only` 仍说明文件能力是否触发保护，`file_sha256` 来自本次装载的原字节。
- 复用响应外层及逐项顺序。成功读取进料返回 `state: "valid"`、`value: 10.0`、`unit: "mol/s"`、`source.kind: "document_input"`。新进程从保存文件读取结果字段时返回 `state: "missing"`、`value: null`、`source.kind: "no_result"`，退出 `0`。字段未指定继续使用 `unspecified`。首次查询不恢复求解快照、不启动计算、不读物性缓存、不写工程及用户状态。

### 拒绝顺序与验收

先校验请求版本、结构与路径，再装载工程并执行整份能力保护。可用工作区中的单项错误沿用稳定引用解析顺序。格式错误用 `invalid_variable_reference`，未知引用版本用 `unsupported_reference_version`，未纳入的字段或分区用 `unsupported_field`。解析后按工程 ID、身份区、对象存在性、创建标识、对象字段顺序检查，分别返回 `different_document`、`object_identities_unavailable`、`object_missing`、`object_recreated`、`field_missing`。查询项失败带 `query_id`，后续只读项继续，顶层保留首错，退出 `2`。

`execute` 收到 v8 请求后，在读取工程前返回请求级 `unsupported_version`，沿用未建立协议上下文时的 v3 错误响应，退出 `2`。

| VB-A07 验收 | 通过条件 |
| --- | --- |
| 共享读取 | Studio 保存后重开与 CLI 读取同一文件，两条引用的字段身份、SI 值、来源和结果资格一致。修改显示单位后 CLI 仍为 SI。重命名或另存继承对象身份后按显式选择的文件读取。 |
| 身份与错误 | 覆盖非法文本、未知版本、未纳入字段、合法字段在对象上缺失、不同文档、对象删除、同 ID 重建、旧文件未启用身份、未知必需能力、已知身份区损坏及混合成功与失败的查询。失败项无数值。 |
| 协议兼容 | 旧 `inspect` / `run` 及 CLI v3 保留 v4 拒绝；v4–v7 `query` 仍只给安全元数据，`execute` 对有效请求仍依次核对工程 ID、文件指纹和只读保护。v3–v7 严格拒绝 `stable_variable`。v8 `execute` 在工程 IO 前按现有请求级 `unsupported_version` 拒绝。 |
| 真实进程与磁盘边界 | 复用 CLI 子进程矩阵，验证单份 JSON、退出码、错误阶段和逐项回执。查询成功与失败后逐字节比较工程、现有 sidecar 与目录清单。按影响面跑共享查询回归及正式仓库基线。 |

首片止于本地只读标量复核。CLI 写入、关注清单枚举、运行、多工况、COM 和录制各按对应消费者另行评审。 [CLI 现行版本契约](../../reference/headless-cli.md#版本与兼容边界)

macOS 真实 CLI 进程验收通过，另以 VB2 实窗保存的 r3 文件字节复跑代表场景。 [W46 验收证据](../../devlogs/2026-11/2026-W46.md#2026-11-15-vb3-cli-v8-实现与验收)

## 应用层与宿主的分工

[应用层查询](../../../crates/rf-app/src/variable_reference.rs)借用正式文档和两份创建标识表。先检查对象类型、分区和字段组合，再核对文档、身份区和对象是否仍在当前流程中。历史保留的标识不能让已删除对象通过。单元和流股分表查找，允许两类对象使用相同的 ID 文本。

| 操作 | 创建身份要求 | 不满足时 |
| --- | --- | --- |
| 加入关注清单 | `Current` 取当前分配值 | 对象已删除时为 `ObjectMissing` |
| 复制对外引用 | `Saved` 要求当前与最近保存的创建标识一致 | 新建未保存或身份已变时为 `ObjectNotSaved` |
| 读取已有引用 | `Matches` 要求当前与引用携带的创建标识一致 | 同 ID 重建为 `ObjectRecreated` |

[宿主](../../../crates/rf-ui/src/variable_browser/stable_reference.rs)保留 `rfvar:1` 编解码。通过身份检查后才调用[工程查询](../../../crates/rf-ui/src/project_query/fields.rs)读取正式字段。合法字段在该单元上不存在时返回 `FieldMissing`。工作区保管身份、历史和保存基线，Studio 负责显示与剪贴板，CLI 负责请求保护与回执。

### 两种双进料工程的回归

[组合测试](../../../apps/radishflow-studio/tests/headless_cli/v8/stable_references.rs)仅操作临时副本。两个计划都能保存为 v4，消费者还须支持各自的求解计划。

- [双进料闪蒸](../../../examples/flowsheets/feed-mixer-flash-binary-hydrocarbon.rfproj.json)先用独立临时物性包求解，确认出口流量有效。结束该临时环境后保存关注的进料和出口流量，重开后与[CLI v8 子进程](../../../apps/radishflow-studio/tests/headless_cli/v8.rs)核对 SI 值、来源和结果缺失状态。另加 Heater 跟踪未保存、改名、删除、撤销、重做及重开后同 ID 重建。混合请求保留首错和后续成功项，退出 2，工程、布局及目录内容不变。
- [双进料显热回流](../../../examples/flowsheets/two-feed-single-vapor-recycle.rfproj.json)用 Studio 的计划专用保存入口。进料草稿从 2 改为 4 mol/s 时，关注引用和批量字段仍读 2，产品结果仍为 5 mol/s。提交后产品标为过期，保留来源并撤下数值。重开后进料为 4，产品无结果。CLI v8 对整份工程返回 `unsupported_capability`，优先于引用格式错误。

### 关注行与正式字段读取

[变量浏览器](../../../crates/rf-ui/src/variable_browser/variables.rs)共用一套字段枚举。完整目录保留字段顺序，单字段按分区和字段筛选，稳定引用批次按[可引用范围](../../../crates/rf-app/src/variable_reference.rs)筛选。先筛选再构造描述、单位约束和标签。底层仍会遍历对象字段，组分与相态继续支持单独查询。

[StableVariableReads](../../../crates/rf-ui/src/variable_browser/stable_reference.rs)只借用当前工作区。每条引用先检查身份，再按单元或流股 ID 复用该对象的正式标量。输入和结果分开查找。同一 ID 的旧引用、跨工程引用以及缺字段的错误各自返回，不污染其余行。

- [Studio 关注清单](watch-list.md#列表与详情的读取)按本次绘制的可见范围和选中项取值。详情与列表共用行，动作执行时重新核对工作区。
- [CLI v8](../../../apps/radishflow-studio/src/headless/project/variables.rs)每个请求独立读取。整份工程保护仍先于引用解析，逐项回执保持请求顺序。转换为只读回执时复制所需字段并移除写入动作。
- [字段对照](../../../crates/rf-ui/src/variable_browser/tests.rs)覆盖完整目录、单字段和标量子集。[交错关注行](../../../apps/radishflow-studio/src/studio_gui_shell/variable_browser/watch_list/tests.rs)覆盖两个流股的输入和结果，穿插旧身份与非法引用。草稿不改变正式读数，提交后过期结果保留来源，撤下数值与复制资格。

### 普通目录的可见字段读取

[普通目录](../../../apps/radishflow-studio/src/studio_gui_shell/variable_browser/projection.rs)按工程对象、分区和字段读取。未启用创建身份的工程也能查看组分、相分率和相组成。这里不经过稳定引用的身份检查，也不扩大可复制为 `rfvar:1` 的字段范围。

- 索引只保留检索信息。筛选保持对象顺序，[列表](../../../apps/radishflow-studio/src/studio_gui_shell/variable_browser/render.rs)按滚动范围截取可见行，再将同一对象的字段交给 [`ProjectQuery::read_fields`](../../../crates/rf-ui/src/project_query/fields.rs)。对象记录没有字段值。设备等工程字段沿用按键查找。
- 列表取值时，每个可见流程对象只需遍历一次变量，按分区和字段筛选后构造所请求的描述。结果保留请求顺序、重复项和逐项错误。每次绘制结束即释放本次读数。
- 选中行可见时，宽屏详情沿用本次绘制中最后选中的行。切到窄屏详情、选中行滚出视口或被过滤时，按原字段重新查。共享编辑器可能在本次绘制中提交，激活后须重新查询。支持稳定引用的字段单独检查加入关注的资格。复制和定位仍在执行时校验。

[可见行回归](../../../apps/radishflow-studio/src/studio_gui_shell/variable_browser/tests/viewport.rs)覆盖跨对象滚动、切换选中项、筛选、显示单位和快照替换。[编辑回归](../../../apps/radishflow-studio/src/studio_gui_shell/variable_browser/editing/tests/keyboard.rs)覆盖草稿与提交当帧的读数。[周志](../../devlogs/2026-12/2026-W51.md#2026-12-19-普通目录可见字段)记录枚举次数和测量范围。

### 目录索引与显示切换

[目录索引](../../../apps/radishflow-studio/src/studio_gui_shell/variable_browser/projection.rs)只保存对象、字段、分区、物理量和搜索文本。显示与复制所用的值仍由当前工作区提供。建立索引时不构造完整变量描述，不解析设备输入绑定，也不保存字段值、写入资格或结果载荷。

- [应用层](../../../crates/rf-app/src/stream_query.rs)的字段键与数值查询共用流股字段顺序和快照选择。仅取键时跳过组成数值查找。当前及可追溯的过期快照保留相态字段，失败或缺少快照时不借用旧相态。
- [`ProjectQuery::field_catalog`](../../../crates/rf-ui/src/project_query/fields.rs)按对象顺序枚举元数据。一次遍历只收集一次非 Feed 出口绑定。流股名称始终为输入，只有对应的规格输入标为模板。设备与工程基础沿用完整查询的字段和物理量。
- 正式输入或流程结果上下文变化时重建目录。中英文标签和 SI 符号始终可检索。切换显示单位只更新单位匹配与筛选，撤下已不用的显示符号。切换语言只更新当前标签和换行高度。用户仅改搜索词时不重新枚举字段。

[索引回归](../../../apps/radishflow-studio/src/studio_gui_shell/variable_browser/tests/index.rs)对照完整查询，覆盖单位与语言来回切换、结果过期及同输入再次运行。[测量记录](../../devlogs/2026-12/2026-W51.md#2026-12-19-变量目录索引重建)分开列出索引刷新和筛选耗时。

### 多流股快照查找

[完整目录遍历](../../../crates/rf-ui/src/project_query/fields.rs)需要逐条查找流股所属的相态字段。[应用层](../../../crates/rf-app/src/stream_query.rs)先按原规则选择当前或可追溯的过期快照。缺失及失败时没有可供目录使用的旧快照。创建身份、结果来源、写入及复制资格均不从位置推断。

[宿主查询](../../../crates/rf-ui/src/result_query.rs)仅在工程流股数和快照记录数均达到 128 时，为本次目录遍历建立从流股 ID 到记录位置的索引。这个选择依据[本机测量](../../devlogs/2026-12/2026-W51.md#2026-12-19-多流股快照查找)，不限制工程规模。索引借用同一份快照，遍历结束即释放。小目录和可见行取值保留直接查找。

- 流股顺序仍由工程目录决定。快照乱序时按 ID 定位，重复 ID 保留首次出现的位置。读取前检查位置范围和 ID。找不到的流股不借用其他记录的相态。
- [快照对照](../../../crates/rf-ui/src/project_query/tests/stream_lookup.rs)逐项比较元数据与正式字段，覆盖无结果、过期、失败、重复 ID、缺失记录、同修订替换和顺序变化。
- [后台求解回归](../../../apps/radishflow-studio/src/workspace_run_owner/tests/stream_catalog.rs)用 128 条独立进料检查相组成字段。末条进料从 2 改为 4 mol/s 后，过期结果保留相态字段和来源，撤下数值。复算后来源更新，读到 4 mol/s。

### CLI v3 当前结果查询

[流程结果入口](../../../apps/radishflow-studio/src/headless/results/mod.rs)先检查工作区结果资格。只有 `current` 生成 `fields`。运行回执记录执行时的结果，后续查询按查询时的正式输入判断。过期、失败和缺失都不返回字段数组。

- [应用层](../../../crates/rf-app/src/stream_query.rs)按文档的流股顺序访问结果，沿用同一套组分、相态、缺项及来源处理。快照的记录顺序不决定输出顺序。额外记录不生成对象，重复 ID 取首条。
- [变量浏览器](../../../crates/rf-ui/src/variable_browser/variables.rs)按本次查询规模选择快照查找方式。当前只有流股产生结果字段，因此跳过单元、名称和模板输入。与单对象读取共用字段描述、数值约束与状态。以后新增单元结果时须同步扩展遍历和[全量搜索对照](../../../crates/rf-ui/src/variable_browser/tests.rs)。
- CLI 逐项调用 [`flow_field`](../../../apps/radishflow-studio/src/headless/protocol/query.rs)，无效值仍隐藏。生成的 JSON 字段数组直接移入回执。[旧版 `inspect`](../../../apps/radishflow-studio/src/headless/mod.rs)继续用完整搜索返回输入和结果。
- [进程测试](../../../apps/radishflow-studio/tests/headless_cli/v3.rs)对照公开示例四条流股的逐对象字段、运行回执和查询。求解后修改闪蒸温度，原回执不变，查询保留原来源并撤下字段。[本机测量](../../devlogs/2026-12/2026-W51.md#2026-12-19-cli-v3-当前结果查询)单独记录字段构造、回执组装及编码，未设置时限。

### CLI v3 运行回执复用

`execute` 中的 `run_flow` 已输出完整结果，步骤后的同一份 `results / flow` 查询可以读取该回执。复用范围只在本次 v3 请求内。

1. [执行入口](../../../apps/radishflow-studio/src/headless/protocol/execute.rs)完成全部已执行步骤后，首次遇到流程结果查询时检查工作区资格。只对 `Current` 且有执行证据的结果，用实际运行 ID 找到本次请求内的 `run_flow` 步骤。[执行器](../../../apps/radishflow-studio/src/headless/engine.rs)按顺序发布已尝试步骤的回执，遇到失败即停止。不能按修订号推断来源，同一修订可多次求解。
2. [响应](../../../apps/radishflow-studio/src/headless/protocol/wire.rs)持有不可变步骤回执。后续只读查询共享已核对的回执，序列化时只读取其中的 `result`。每个查询仍有各自的 ID、位置和完整输出。普通查询保持原路径，单项报错不阻止后续成功项。
3. 过期、失败、缺失或无法绑定本次执行时，按[工作区现状](../../../apps/radishflow-studio/src/headless/results/mod.rs)生成查询结果，早先步骤的回执保持原样。独立 `query` 与设备结果不复用流程回执。v4 另验计划资格与版本能力。

[本机进程测量](../../devlogs/2026-12/2026-W51.md#2026-12-19-cli-v3-运行回执复用)覆盖 0、1、4 次附加查询。共享减少内存中的重复字段，输出字节数不变。[进程回归](../../../apps/radishflow-studio/tests/headless_cli/v3.rs)覆盖同修订复算、运行后改输入、复算成功和失败、混合查询与错误顺序。

### CLI v4 运行回执

[计划执行入口](../../../apps/radishflow-studio/src/headless/planned.rs)处理 `run_flow` 时，只构造当前协议需要的步骤结果。v4–v7、v10–v12 和 v16 共用这个入口，各自决定返回的字段及支持的能力。

- 请求级资源、工程身份和只读检查保持原顺序。进入运行步骤后，先检查计划修订，再核对已应用计划与资源是否匹配，随后解析文档修订或前序步骤引用。通过这些检查后才读取物性缓存。
- 使用物性包时直接调用 [`execute_flow`](../../../apps/radishflow-studio/src/headless/protocol/runs.rs)取得运行身份、接收结果和诊断。使用工程自带物性时继续走本地模型。由当前协议的 `P::flow` 一次生成步骤的 `result`，不再先构造一份 v3 结果再覆盖。
- [v4 结果](../../../apps/radishflow-studio/src/headless/flowsheet/sequential/results.rs)继续区分无回路与分块回流，保留实际计划、流股、块报告和求解成本。失败证据仍在 `diagnostic_evidence`。运行后改计划，原回执保留执行时的结果，后续查询重新判断资格。
- [步骤构造对照](../../devlogs/2026-12/2026-W51.md#2026-12-19-cli-v4-运行回执)分别核对执行次数、字段构造次数、输出和内存。

### CLI v4 请求内结果复用

一次 `execute` 的所有步骤结束后，工作区和已发布回执在查询期间保持不变。[查询入口](../../../apps/radishflow-studio/src/headless/planned.rs)在首次遇到 `results / flow` 时判断一次能否共享，后续同类查询沿用这个判断。

1. 仅对 CLI v4 的无回路与固定温压分块计划启用。[工作区](../../../crates/rf-ui/src/result_query.rs)先按会话、输入、计划代次和快照判断 `Current`，再核对计划与结果类型。改回相同配置也须重新运行。
2. 从来源取实际运行 ID，通过本次请求的执行记录定位 `run_flow` 步骤，按已发布顺序借用[不可变回执](../../../apps/radishflow-studio/src/headless/protocol/wire.rs)。同修订复算后取新运行。后续步骤若在启动前因修订冲突被拒，查询仍可读取原来合格的结果。
3. 对固定温压分块计划的 `Failed`，工作区须持有当前分块失败证据。本次实际运行 ID 对应的 `run_flow` 还须与终止执行的 `step / run_failed` 指向同一步，才可复用该步的失败结果。只返回当次诊断与证据。早先的成功回执和已完成的块都不能提供正式字段。
4. 资格不符或找不到回执时，调用本版结果查询。无回路失败、启动失败、物性包过期未进入求解、过期结果及缺失结果都走这条路径。独立 `query`、计划、动作、设备及其他计划协议沿用各自的查询路径。

每个查询仍按请求顺序输出完整的 `value` 或错误，首个错误决定外层状态。分块结果与运行回执的流股、块、成本及实测耗时逐项相同。见[序列化前检查](../../../apps/radishflow-studio/src/headless/tests/sequential.rs)、[真实进程回归](../../../apps/radishflow-studio/tests/headless_cli/v4.rs)和[完整请求测量](../../devlogs/2026-12/2026-W51.md#2026-12-19-cli-v4-请求内结果复用)。

### CLI v4 编码与写出

同一结果即使只在内存中构造一次，每条查询仍要输出完整字段。原先在写入前将全部 JSON 编码到一个字节数组，追加查询时这份数组继续增长。[分段测量](../../devlogs/2026-12/2026-W51.md#2026-12-19-cli-v4-编码与写出)确认大工程的峰值内存随输出量上升。

- [v4 执行入口](../../../apps/radishflow-studio/src/headless/protocol/mod.rs)在全部步骤及查询结束后，用 64 KiB 的 `BufWriter` 写出单份格式化 JSON，末尾追加一个 LF 并刷新。仅限制编码时的额外缓冲，响应对象、完整输出长度和单次底层写入大小不受此值限制。
- 写入失败立即停止，丢弃未写完的缓冲，防止析构时再次写入。序列化、写入或刷新失败都向 stderr 报错并退出 5。消费者须检查退出码，不能采信部分响应。[短写与失败回归](../../../apps/radishflow-studio/src/headless/tests/sequential.rs)覆盖中途断开、末尾换行失败和刷新失败。
- 只调整 CLI v4 的 `execute`。独立 `query` 和其他协议保持原路径。保留步骤与查询各自的编码，未引入持久缓存或多条事件输出。

### CLI v4 重复编码评估

[公开请求测量](../../devlogs/2026-12/2026-W51.md#2026-12-19-cli-v4-重复编码评估)保留计划查询，另加 0、1、4 次流程查询。调压模板有四次独立运行。即使最后恢复原压力，各步仍有自己的修订、序号与相字段。同修订回流复算也须按步骤保留运行身份。只有针对当前成功结果的查询会再次编码共享的那一份值。

两份模板各追加一次流程查询。重复编码约占连续调压整次进程耗时的 1.0%，分块回流的 2.5%。一份回流查询值约 102 kB，已超过 64 KiB 写出缓冲。缓存完整编码会随结果大小增加内存，仍须写出全部字节。暂不引入编码缓存，其他协议另行评估。

只读指定运行和最终计划时，调用方可以[省略流程查询](../../reference/headless-cli-v4-v6.md#只读取指定运行的结果)。[连续调压](../../../apps/radishflow-studio/tests/headless_cli/shared_flow_execution.rs)和[分块回流](../../../apps/radishflow-studio/tests/headless_cli/v4.rs)进程回归核对剩余整份响应，覆盖同修订复算和迭代超限。需要最终结果资格时仍应查询。

### 双进料同修订重开

[双进料回归](../../../apps/radishflow-studio/tests/headless_cli/shared_flow_execution/dual_feed.rs)用同一个 Studio 后台任务管理器依次装载原件、副本、原件。两份工程都是 v2，文档 ID 和修订 r2 相同，计划修订均为 0。只将副本的纯甲烷进料 B 从 3 改为 7 mol/s，纯乙烷进料 A 保持 2 mol/s。

- **会话与回执。** 三次运行的快照序号都是 1，运行 ID 和会话两两不同。返回原件后，首次和副本会话各有一份待接收回执，两者都返回 `DifferentSession`，新工作区保持不变。
- **字段来源。** 混合出口和汽相的结果流量均为 5 → 9 → 5 mol/s，液相始终为零，三个出口的输入模板始终为零。变量浏览器、工程批量和单字段读取、CLI v4 的 `fields` 逐股对照。每轮再核对 `solve` 步骤、`results / flow` 与 Studio 快照中五股物流的 45 个 SI 字段及来源。
- **文件与请求。** 每次执行前后均用新进程冷查，返回 `missing`。执行只接受当前文件的摘要，交叉使用两份文件的摘要会在运行前退出 2，报 `project_conflict`。同一路径换成缺 B 组分零值的 r2 副本时，使用正确摘要会退出 4 并定位 B，无成功字段。换回原字节并复算后恢复原结果与成功摘要。

[回归记录](../../devlogs/2026-12/2026-W51.md#2026-12-19-双进料同修订重开)区分后台运行、离屏操作和 CLI 进程。CLI 步骤 ID 只在请求内有效。两次读取同一原件时，内容相同的成功回执也不能跨会话授权。

### 双进料请求内编辑与复算

[双进料进程回归](../../../apps/radishflow-studio/tests/headless_cli/shared_flow_execution/dual_feed.rs)在同一 Studio 会话正式提交 B 的流量编辑，并与 [CLI v4 的步骤和查询](../../reference/headless-cli-v4-v6.md#改回进料流量与复算)对照。首次运行后把 B 从 3 改到 7 mol/s，再改回 3。原件维持 r2，内存修订依次为 2、3、4。

- 在 7 mol/s 时复算，改回后过期来源指向修订 3、序号 2。跳过中间复算，过期来源仍指向修订 2、序号 1。两条路径都不能直接使用首次运行的结果。
- 过期时，流程查询撤下整组结果。变量浏览器、工程查询与 CLI 逐股查询保留 45 行的上次快照来源，隐藏数值。再次复算后数值、单位和字段目标与首次运行一致，来源全部更新。
- 每个停点另行重复写入当前值，先前回执和全部查询保持不变。早先步骤中的成功回执保留当时的值，末尾查询只反映最后状态。[回归记录](../../devlogs/2026-12/2026-W51.md#2026-12-19-双进料请求内编辑与复算)

### 双进料写入被拒

[双进料回归](../../../apps/radishflow-studio/tests/headless_cli/shared_flow_execution/dual_feed/rejected_writes.rs)把进料 B 从 3 改到 7 mol/s，固定正式输入为修订 3、计划修订为 0。分别在复算前后尝试写入，核对拒绝后仍能读取哪些结果。

- 复算前仍为 `stale`，流程查询没有结果字段。五股物流的 45 个结果行均无值，保留修订 2、序号 1 的来源。复算后仍为 `current`，混合出口为 9 mol/s，来源为修订 3、序号 2。
- [CLI v4](../../reference/headless-cli-v4-v6.md#进料写入被拒)先检查文档修订。写入被拒后停止后续步骤，查询继续执行。即使首条查询也失败，先前回执、后续有效查询和步骤首错仍与预期一致。磁盘原件保持修订 2。
- Studio 已拒绝修订 2 的工程查询上下文。检查器按草稿代次拒绝迟到的提交，保留较新的原文。当前代次的负流量也不能提交。有效但未提交的草稿和无效草稿都会阻止手动复算，正式输入、运行历史和字段来源不变。[验证记录](../../devlogs/2026-12/2026-W51.md#2026-12-19-双进料写入被拒)

### 双进料负流量被拒后的恢复

[恢复回归](../../../apps/radishflow-studio/tests/headless_cli/shared_flow_execution/dual_feed/rejected_writes.rs)沿用上面的两种状态。负流量被拒时，Studio 正式输入仍为修订 3，B 为 7 mol/s。放弃或修正草稿后，手动复算都能启动。

| Studio 操作 | 复算前 | 复算后 |
| --- | --- | --- |
| 放弃草稿 | 正式流量、命令历史、查询上下文和结果资格不变 | 修订 3，混合出口 9 mol/s |
| 修正为 10 mol/s 并提交 | 新增一条命令，旧查询上下文失效。结果为 `stale`，保留最近一次成功运行的来源 | 修订 4，混合出口 12 mol/s |

[CLI v4 新请求](../../reference/headless-cli-v4-v6.md#负流量被拒后重试)从磁盘修订 2 开始，不能沿用上次请求的修订 3。重放有效步骤后再复算，两端的 45 个结果字段、运行序号和诊断一致。拒绝前为 `stale` 时新序号为 2，为 `current` 时新序号为 3。即使修订不变，也须按新运行读取结果。[验证记录](../../devlogs/2026-12/2026-W51.md#2026-12-19-双进料负流量被拒后的恢复)

### 分块回流停供与恢复

[固定温压回流工程](../../../examples/flowsheets/fixed-tp-recycle-binary-hydrocarbon.rfproj.json)的两股新鲜进料分别为 2、3 mol/s。按[两个离线请求](../../reference/headless-cli-v4-v6.md#分块回流停供与恢复)操作，也可互换先停的进料。每次写入改变正式输入，计划仍就绪，修订为 0。

| 观察时点 | 流程查询 | 逐股读取结果 |
| --- | --- | --- |
| 双股运行后 | `current`，产品 5 mol/s | 63 行，来源为第一次运行 |
| 停一股，尚未复算 | `stale / input_changed` | 63 行保留旧来源，值为空 |
| 仅一股供料并复算 | `current`，产品等于仍供料的一股 | 59 行。零流股有 5 个总体字段，无相字段 |
| 另一股也停供，尚未复算 | `stale / input_changed` | 59 行保留第二次运行的来源，值为空 |
| 全停后运行失败 | `failed`，初始化拒绝新鲜进料总量为零 | 35 行均为 `missing / no_result`，无旧值或快照来源 |
| 新请求从磁盘重放有效步骤，恢复一股至 4 mol/s 并复算 | `current`，产品 4 mol/s，回流 6 mol/s | 59 行均来自新请求的第三次运行 |

[进程回归](../../../apps/radishflow-studio/tests/headless_cli/v4/recycle_supply.rs)在每个观察点追加 0、1、4 次流程查询。混排计划、流股和故意失败的查询，核对步骤首错与顺序。超限时只在 `diagnostic_evidence` 保留试值和残差。即使[串联回流](../../../examples/flowsheets/fixed-tp-q7-serial-recycle.rfproj.json)第一段已复核，第二段失败也不发布任何正式结果。[验证与内存对照](../../devlogs/2026-12/2026-W51.md#2026-12-19-分块回流停供与恢复)

### 分块回流失败后的撤销与重做

沿用上面的回流工程。Studio 在同一会话保持手动运行，双股运行后停一股并复算，再停另一股。两种停供顺序下，计划修订均为 0。撤销和重做只回放最后一次停供，每次都产生新的输入修订。[文档历史回放](../../architecture/app-session-ownership.md#文档历史回放)不回放求解结果。

| 输入修订与操作 | 流程状态与结果来源 | 复制和 TXT 导出 |
| --- | --- | --- |
| r2 全停并运行 | `Failed`，仅本次初始化失败和运行来源有效。35 个结果字段无值、无快照来源 | 禁用 |
| r3 撤销最后一次停供 | 输入与 r1 相同。旧失败立即失效，59 个 `Stale` 字段仅保留 r1、序号 2 的来源 | 禁用 |
| r4 重做停供 | 输入与 r2 相同。仍为 `Stale`，不恢复 r2 的失败诊断 | 禁用 |
| r5 将先停的一股恢复至 4 mol/s | 复算前仍为 `Stale`。零流股的相字段按上次成功结果判定 | 禁用 |
| r5 手动复算 | `Current`，59 个字段均来自 r5、序号 3。产品 4 mol/s，回流 6 mol/s | 只允许新快照 |

若全停是首次运行，撤销、重做和恢复输入后均为 `Missing / NoResult`，首次成功的序号为 1。若在 r3 先复算，重做仍可执行，r4 的过期来源改为 r3。相同修订、相同诊断的两次失败各有运行身份，均不占用成功快照序号。

[跨入口回归](../../../apps/radishflow-studio/tests/headless_cli/shared_flow_execution/recycle_history.rs)对照 Studio 后台运行和 CLI v4 的[正式输入重放](../../reference/headless-cli-v4-v6.md#分块回流停供与恢复)。[离屏回归](../../../apps/radishflow-studio/src/studio_gui_shell/tests/flow_plan/zero_flow/history.rs)核对按钮、迟到的点击、复制命令与实际 TXT 文件。即使复算得到相同的流股数值，旧操作也不能输出。[验证记录](../../devlogs/2026-12/2026-W51.md#2026-12-19-分块回流失败后的撤销与重做)

### 分块回流的同修订分支

沿用[全停失败后撤销到 r3](#分块回流失败后的撤销与重做)的工程。先停 `s-fa` 时，撤销后 `s-fb` 恢复到 3 mol/s。此时输入 4 mol/s 仍是草稿。返回编辑、放弃草稿、拒绝负数或提交原值都保留原停供命令。确认放弃并重做会回放这条命令，正式提交不同流量才会截断原重做分支。

保留 r1 的单股成功运行，r3 不复算。以下三条路径均从 r3 开始，计划修订为 0。每条路径都先在 r4 手动运行，再撤销刚才的操作到 r5。

| r4 的操作 | r4 运行后的产品 / 回流（mol/s） | r5 相同输入下的过期字段 |
| --- | --- | --- |
| 重做，`s-fb` 回到 0 | 全停失败，35 个字段无值、无快照来源 | 59 个，来自 r1、序号 2 |
| 提交 `s-fb = 4` | 4 / 6，单股供料 | 59 个，来自 r4、序号 3 |
| 提交 `s-fa = 4` | 7 / 10.5，双股供料 | 63 个，来自 r4、序号 3 |

r5 的三份流程输入一致，所有过期字段的值都为空。再重做到 r6 时，各自只回放所在分支的命令。互换先停的进料后，双股供料时为 6 / 9 mol/s，其余结论相同。

[同会话事务对照](../../../apps/radishflow-studio/tests/headless_cli/shared_flow_execution/recycle_history/branches.rs)核对正式输入身份和实际运行。两份独立提交即使文档、修订、计划和数值相同，也不能互用读取上下文或回执。错投的回执首次被拒为 `InputChanged`，再次提交为 `AlreadySettled`，不覆盖接收方的待发布任务、诊断或成功快照。

[CLI v4](../../reference/headless-cli-v4-v6.md#分块回流停供与恢复)以独立请求重放每条路径。两个成功请求可以有相同的步骤名和快照 ID，读取时必须保留请求范围。[Studio 离屏回归](../../../apps/radishflow-studio/src/studio_gui_shell/tests/flow_plan/zero_flow/history/branches.rs)另验放弃确认，并从同一 r3 会话分别提交两种流量修改。两边都拒绝复制或导出对方的同号快照，各自的复制文本与 TXT 文件一致。[验证记录](../../devlogs/2026-12/2026-W51.md#2026-12-19-分块回流的同修订分支)

### 分块回流的计划代次

沿用[同修订分支](#分块回流的同修订分支)的单股供料路径，在 r4 固定一股为 4 mol/s、另一股为 0。先按原计划（上限 500）运行，得到序号 3。再从同一会话分别应用上限 47 和 48。两份计划的修订均为 1，文档修订仍为 4。以下数值来自这份公开工程，两种停供顺序的结果一致。

| 迭代上限 | 手动运行 | 恢复原计划后、复算前 | 复算成功 |
| --- | --- | --- | --- |
| 47 | 耗尽预算，35 个结果字段均无值、无快照来源 | 59 个过期字段来自原计划的序号 3 | 序号 4 |
| 48 | 48 次迭代和 1 次独立复核，序号 4，59 个当前字段 | 59 个过期字段来自上限 48 的序号 4 | 序号 5 |

恢复后计划修订为 2，配置与已保存计划相同。两条路径均须复算，过期字段只有来源、没有数值。若 r4 未先运行，失败后恢复只能回到更早的成功来源。没有成功历史时为 `missing`，首次成功从序号 1 开始。

- [Studio 与 CLI v4 对照](../../../apps/radishflow-studio/tests/headless_cli/shared_flow_execution/recycle_history/plans.rs)区分正式输入、计划代次和运行身份。改计划保留输入读取上下文。独立应用同一配置也会产生不同代次。另一代次的请求不能启动，迟到回执首次被拒为 `PlanChanged`，重投为 `AlreadySettled`。原地重复应用当前配置或拒绝越界预算不改变代次。
- [CLI v4 的计划引用](../../reference/headless-cli-v4-v6.md#计划修订与过期来源)只在请求内有效。查过期来源时，按步骤名回到当时的成功回执读取计划摘要。
- [Studio 离屏回归](../../../apps/radishflow-studio/src/studio_gui_shell/tests/flow_plan/zero_flow/history/plans.rs)对照表中两份序号 4 的快照。即使 ID、输入和流股结果一致，也不能互用复制和导出请求。撤销再重做计划后，旧覆盖确认不能改写文件。[验证记录](../../devlogs/2026-12/2026-W51.md#2026-12-19-分块回流的计划代次)

## 接下来的事项

出现必须多次返回同一大结果的实际调用时，再按[CLI v4 重复编码评估](#cli-v4-重复编码评估)对照耗时、峰值内存、输出字节和失败诊断。以下为已完成的验证。

### 输入与计划交错撤销

[24 次 CLI v4 探测](../../devlogs/2026-12/2026-W51.md#2026-12-19-分块回流的计划代次)已核对两种停供顺序和编辑顺序。本轮已在同一会话完成两套历史的离屏回放，并用独立 CLI 请求重放各分支，结果记录在 [W51](../../devlogs/2026-12/2026-W51.md#2026-12-20-输入与计划交错撤销)。

- [x] 从 r4 单股 4 mol/s、上限 500、成功序号 3 出发。交换改为 3 mol/s 与应用上限 47 的顺序，两项都完成后再运行。核对文档修订 5、计划修订 1、47 次迭代和 1 次独立复核。
- [x] 从这次成功分出三类路径，只撤销输入、只撤销计划、两者按不同顺序交错撤销并重做。逐步核对文档历史游标、计划撤销与重做栈、两种修订和过期字段来源。旧复制与覆盖确认必须失效，显式复算后再验输出。
- [x] 分别延后交付成功与失败回执。输入和计划均变时首次拒收为 `InputChanged`，只换计划为 `PlanChanged`，重投为 `AlreadySettled`。拒收不能改变新任务或已发布结果。
- [x] CLI v4 显式重放有效步骤，追加 0、1、4 次流程查询。核对原成功回执不变。查询过期原因时，只改输入报 `input_changed`，换过计划报 `plan_changed`，均无正式数值。[接收与查询的区别](../../reference/solve-snapshot-results.md#无界面资格判定)

### 已完成的对照

- [x] [无界面身份检查](../../../crates/rf-app/tests/variable_reference.rs)、双进料工程及关注行对照通过，保留原有 `rfvar:1`、文件和 CLI 协议。
- 目录与呈现：[普通目录的可见字段读取](#普通目录的可见字段读取)、[目录索引与显示切换](#目录索引与显示切换)、[多流股快照查找](#多流股快照查找)。
- CLI：[CLI v3 当前结果查询](#cli-v3-当前结果查询)、[CLI v3 运行回执复用](#cli-v3-运行回执复用)、[CLI v4 运行回执](#cli-v4-运行回执)、[CLI v4 请求内结果复用](#cli-v4-请求内结果复用)、[CLI v4 编码与写出](#cli-v4-编码与写出)。
- 双进料：[双进料同修订重开](#双进料同修订重开)已按[重开清单](../../architecture/app-session-ownership.md#双进料重开回归清单)对照跨文件往返和同路径失败恢复。另见[双进料请求内编辑与复算](#双进料请求内编辑与复算)、[双进料写入被拒](#双进料写入被拒)、[双进料负流量被拒后的恢复](#双进料负流量被拒后的恢复)。
- 分块回流：[分块回流停供与恢复](#分块回流停供与恢复)、[分块回流失败后的撤销与重做](#分块回流失败后的撤销与重做)、[分块回流的同修订分支](#分块回流的同修订分支)、[分块回流的计划代次](#分块回流的计划代次)。
