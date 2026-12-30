---
maintenance: normative
---

# 单版本离线交付格式 v1

2026-12-30 冻结。供桌面、存储和测试维护者实现一个冻结版本在两个独立案例库之间的离线交接。本文定义交换字节、允许披露的内容和接收条件。[工作流与验收矩阵](../topics/case-library.md#单版本离线交付验收矩阵)维护实施状态。完整案例、任意工程、签名、加密、商业资产分发和迁移器均不在 v1 范围内。

## 文件与校验顺序

`*.rfcase.json` 是独立的 UTF-8 JSON 文件。扩展名只用于选择器。宿主按内容识别，旧工程、裸案例清单、目录和压缩包均不得解释成交付件。导出只读一个已授权快照，不复制所在目录。导入只读授权的这一个文件，不读取相邻文件、访问网络或执行文件中的内容。

外层、清单和工程各为一个完整 JSON 对象。三层分别检查 UTF-8、重复键（包括转义后重名）、嵌套深度和尾随内容。禁止 BOM、非法 Unicode、隐式类型转换、非有限数、注释及尾随非空白。最大嵌套深度每层 64，根对象计 1，进入对象或数组加 1。外层和清单对象只接受下表列出的字段，各出现一次。仅明确可空的字段接受 `null`。整数只用无符号十进制整数字面量。数组按下文约束，不排序修复、去重或跳过未知项。工程另按 v4 严格解析和模板校验。

| 外层字段，按写出顺序 | 类型与取值 |
| --- | --- |
| `kind` | 字符串 `radishflow.case-delivery` |
| `schemaVersion` | 整数 `1`，仅指交付格式 |
| `scope` | 字符串 `snapshot`，精确一个冻结版本。缺失、未知或表示整案时拒绝，禁止截取其中一版 |
| `manifestUtf8` | 字符串，JSON 解转义一次后为完整清单文本，重编码为 UTF-8 得 M |
| `manifestSha256` | M 的 SHA-256，64 位小写十六进制，无前缀 |
| `projectUtf8` | 字符串，同样解转义一次后得到原工程文本，重编码为 UTF-8 得 P |

1. 只接受普通、无链接的文件。限定读取整件至 **8 MiB**，超出即停。对原始文件字节计算 `fileSha256`，供预览、发布前复核与已导入提示使用。该值不写回文件。1 MiB 为 1,048,576 字节。
2. 校验固定外层。M 限 **16 KiB**，P 限 **1 MiB**，均非空，限制作用于解转义后字节。先校验 M 的摘要，再读取清单。清单中长度和摘要必须同时匹配 P。保留原文件、M 和 P 的字节边界。校验前禁止重新排版、统一换行、裁掉末尾换行或做 Unicode 归一化。
3. 用 [v4 读取器](../../crates/rf-store/src/project_v4/mod.rs) 和[四组分模板约束](../../apps/radishflow-studio/src/pr76_workbench/files/saved.rs)核验 P，执行[依赖核对](#依赖清单)。确认前重新核对文件身份和整件摘要。即使 P 未变，仅修改来源也须重新预览。
4. 发布后本机 V0 与 P 逐字节相等。导出路径、外层文件名及清单均不可成为工程写入目标。摘要用于检测内容变化，无法证明作者、授权或真实性。接收端将合法来源字段标为「发送方声明」。

字符串承载两段独立原文，避免用解析后的工程重建源字节。读者允许合法的外层字段顺序和空白差异。发送端按表中字段顺序紧凑写出两个对象，键和值前后不加额外空白，原工程只做 JSON 字符串转义。

## 交付清单

| M 中的字段 | 约束 |
| --- | --- |
| `projectBytes` | P 的字节数，整数 1 至 1,048,576 |
| `projectSha256` | P 的 SHA-256，64 位小写十六进制，须等于发送端所选快照的正文摘要 |
| `caseSoftwareVersion` | 直接来源案例的创建软件，可空 |
| `snapshotSoftwareVersion` | 直接来源快照的建版软件，V0 取该案创建软件，可空 |
| `writtenWithVersion` | P 最后一次实际写入软件，沿用原字节时保留历史值，可空 |
| `exportedWithVersion` | 本次导出宿主的构建版本，必填非空 |
| `source` | 符合[来源披露规则](#来源披露规则)的一种对象 |
| `requirements` | 符合[依赖清单](#依赖清单)的完整对象 |

软件版本沿用[本机清单](../../apps/radishflow-studio/src/pr76_workbench/files/library/record.rs)的格式。每个非空值是 1 至 80 个 ASCII 字符，仅允许字母、数字及 `. - + _` 四个符号。历史未知写 `null` 并显示提示，禁止用当前构建、文件时间或另一版本倒填。开发构建保留 `-dev`。导出工具、工程格式、物性包版本和 CLI 请求版本各自独立。

## 来源披露规则

| 选择 | `source` 的完整字段 | 建议名称 |
| --- | --- | --- |
| 隐藏案例身份（默认） | 仅 `mode = "hidden"` | 文件 `RadishFlow.rfcase.json`，新案「外部副本」 |
| 披露直接来源（每次显式选择） | `mode = "direct"`、`caseId`、`caseName`、`snapshotId`、`number` | 文件如 `C_V1.rfcase.json`，新案如 `C_Copy` |

- 两个 ID 均为 32 位小写十六进制字符串，彼此不同。`number` 是案例内的版本编号，整数 0 至 4,294,967,295。`caseName` 为 1 至 60 个 Unicode 标量，无首尾空白、控制字符、正斜线或反斜线。名称和编号只供显示，不允许按其定位文件。生成文件名须另做平台安全检查，不安全时用中性名。
- 隐藏时彻底省略上述四项，连空值、替代 ID、版本编号和默认文件名中的原名都不保留。接收方显示「来自外部副本」。清单仍保留软件版本及依赖。确认窗明确提示正文包含工程内部标识、名称、时间、工况和配方，隐藏案例身份不保证匿名。若原文不宜外发，取消导出，不能悄悄改写后冒充原快照。
- 两种模式均禁止携带父快照、原始版本标题与备注、更早来源链、其他快照、工作副本、草稿、运行结果、撤销、绑定与授权缓存、本机路径或账号。再次导出时只考虑此刻发送方自己的案例和快照。文件名由发送方最终确认。
- 发布前预览实际披露值、携带项和最终文件名。用户手填的文件名也可能透露身份，切回隐藏模式必须重新选择目标。未经允许披露必需的正文或依赖信息时，阻断导出。无法披露直接来源时仅允许隐藏模式。没有账号服务或自动上传。

## 依赖清单

首版限内置四组分无回路合成模板。`requirements` 只含下列字段，精确值见[互操作样例](#互操作样例)。发送方须核对原案例已记录的依赖与指定版本。接收方先对照交付声明、工程实际引用和本机实测能力，再生成本机清单。不能用本机默认值替换来件后判定通过。

| 字段 | v1 规则 |
| --- | --- |
| `schemaVersion` | 整数 4。P 的类型为 `radishflow.project-file`，版本为 4 |
| `requiredCapabilities` | 按样例顺序恰好两个对象，分别声明流程计划和 PR76 稳态能力。对象仅含字符串 `id` 与整数 `version`，与 P 一致 |
| `methodId`、`methodVersion` | 字符串 `radishflow.acyclic-pr76` 和整数 1，与计划实际方法一致 |
| `packageId`、`packageVersion` | 字符串 `synthetic-quaternary-v17` 和 `2026.12.1`。模板允许 P 未写 `thermo`，仍必须声明并核查依赖。若有声明则包 ID 必须一致 |
| `payloadFingerprint` | `sha256:` 加 64 位小写十六进制。按[物性包规范化载荷](headless-cli-v17.md#四组分包的核对与失败阶段)核验，不能使用磁盘文件的原始摘要 |
| `componentIds` | 清单按 A、B、C、D 的稳定 ID 排列，匹配工程组分及流股引用。实装包按 ID 对应，允许其列举顺序不同 |

接收方须实际装载[内置包](../../apps/radishflow-studio/src/pr76_workbench/files.rs)核查身份、内容指纹、组分和适用资格。未安装、无法装载或不允许使用时不可换包或补零。V0 与后续版本都须核查计划、拓扑、字段及单位，包括热负荷 W、温度 K、压力 Pa 与摩尔流量 mol/s。超模板的字段、布局、插件和额外能力不得静默剥离。v1 无可执行附件、布局文件、物性包文件、参数数据库、许可或凭据。真实数据包及商业资产另按[数据包交付边界](../topics/property-basis-and-components.md#数据包的按需交付与复算)评审。

## 接收记录与版本区分

单版本导入创建独立本机案例。交付格式 v1、本机清单、工程 v4 和物性方法契约独立演进。现有[本机复刻 v3](../topics/case-library.md#从指定版本复刻独立案例)要求完整本机来源，不能把外部来源塞进 v3，也不能用占位 ID 表示隐藏。

| 接收端记录 | 创建与后续约束 |
| --- | --- |
| 本机 `case.json` | 离线导入使用 `radishflow.local-case` 清单 v4。沿用[案例清单](../topics/case-library.md#首版落盘与授权)的公共字段、树校验、工作副本和发布规则，必须有 `externalOrigin`，禁止同时出现 v3 的 `origin`。本机新建与本机复刻仍用既有格式 |
| 本机身份 | 新案例 ID、新 V0 快照 ID、本机导入时间。两 ID 互异，不得复用披露的来源 ID。新案创建软件与 V0 建版软件取本机构建，V0 编号 0、无父版本。工作副本以新 V0 为基线，保存代次 0，时间与创建时一致 |
| 本机内容 | `v0.sha256` 为 `projectSha256`，初始工作副本指向同一份本机不可变内容。`v0.writtenWithVersion` 和初始 `working.lastSavedWithVersion` 原样保留 `writtenWithVersion`，包括未知。`requirements` 保存已核验的来件声明 |
| `externalOrigin` | 只含 `fileSha256`、`manifestSha256`、`projectSha256`、`caseSoftwareVersion`、`snapshotSoftwareVersion`、`writtenWithVersion`、`exportedWithVersion` 和 `source`。前两项为接收时核验的 64 位小写十六进制值，其余值按 M 原样记录。重开时核对来源结构、V0 摘要和原写入版本，不依赖外部文件 |

后续保存或建版保持本机清单 v4 与接收记录不变，只推进本机工作副本和版本树。本机再次复刻只记这一代直接来源。旧宿主遇到不支持的本机清单版本保护原件，不能回写降级。首次接收不会授予原案写权限、恢复物性绑定或产生计算结果。

## 互操作样例

以[公开合成模板](../../examples/automation/pr76-v17-synthetic/acyclic.rfproj.json)的原始 UTF-8 字节为 P，**保留末尾 LF**。以下是展开的 M，示例构建号只为演示，原正文写入版本未知。物性包采用[随附清单](../../examples/automation/pr76-v17-synthetic/full-manifest.json)声明且经装载核对的指纹。

```json
{
  "projectBytes": 6234,
  "projectSha256": "6dfb133fae0f4f132465ef6c897c64da4d083d01825f13e167bdd75c15585cde",
  "caseSoftwareVersion": "26.12.2",
  "snapshotSoftwareVersion": "26.12.2",
  "writtenWithVersion": null,
  "exportedWithVersion": "26.12.4",
  "source": {
    "mode": "hidden"
  },
  "requirements": {
    "schemaVersion": 4,
    "requiredCapabilities": [
      {
        "id": "radishflow.flow-plan",
        "version": 1
      },
      {
        "id": "radishflow.pr76-steady-state",
        "version": 1
      }
    ],
    "methodId": "radishflow.acyclic-pr76",
    "methodVersion": 1,
    "packageId": "synthetic-quaternary-v17",
    "packageVersion": "2026.12.1",
    "payloadFingerprint": "sha256:6aa37f52f825cf8795b77131520070742031509e96eb3e9837ab37de35154850",
    "componentIds": [
      "comp-a",
      "comp-b",
      "comp-c",
      "comp-d"
    ]
  }
}
```

复现向量时，按所示键顺序紧凑写出 M，按[外层字段顺序](#文件与校验顺序)依次填入三个固定值、M 文本、M 摘要和 P 文本。两次写出 JSON 都不加额外空白或文件末尾换行，双引号和反斜线按 JSON 转义，LF 写成 `\n`，不转义正斜线。可用 Python 的 `json.dumps(obj, ensure_ascii=False, separators=(',', ':'))` 再编码 UTF-8。此写法让测试向量可复现，验收其他合规输入时按收到的字节校验。

| 对象 | 字节 | SHA-256 |
| --- | ---: | --- |
| P | 6,234 | `6dfb133fae0f4f132465ef6c897c64da4d083d01825f13e167bdd75c15585cde` |
| M | 680 | `fde4dc0c703f7f83896db585a3a0bd502bd182c17e77832397f1078aad7892a4` |
| 整件 | 7,993 | `3f78ccc77d5d25e40cc69c703dba72fc141a052c0e772b8206a95bdc07c06b4a` |

反例只改一个条件。删掉 P 的末尾 LF 而沿用 M，必须报告长度或摘要不符。只改 M 中的版本而沿用旧清单摘要，也必须拒绝。重新计算清单摘要后替换已预览文件，必须使原确认失效。给 `hidden` 添加 `caseName` 即使重算所有摘要也必须拒绝。
