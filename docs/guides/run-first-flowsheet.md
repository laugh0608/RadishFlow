---
maintenance: living
---

# Run First Flowsheet

更新时间：2026-12-24

## 目的

本文带首次使用 Studio 的读者打开内置工程、运行、核对结果并另存重开。示例用于演示和回归，数值适用范围见[模型与样例边界](../thermo/mvp-model.md)。

## 0. 前提

按[开发态启动步骤](studio-quick-start.md#启动方式)打开 Studio。无需先手工建模或配置 PME。

## 1. 打开示例项目

在首页「示例项目」双击 [Feed → Heater → Flash Drum](../../examples/flowsheets/feed-heater-flash-binary-hydrocarbon.rfproj.json)，或从「文件 → 打开项目…」选择 `feed-heater-flash-binary-hydrocarbon.rfproj.json`。已有工程出现未保存提示时，先核对影响，取消可返回编辑。

## 2. 确认项目内容

「物性」应显示「二元烃 Lite」，对应文件中的 `binary-hydrocarbon-lite-v1`。若显示「未选择」，先核对是否打开了正确的文件。再从画布和检查器按下表核对连接。

| 流股 | 来源 | 去向 |
| --- | --- | --- |
| `stream-feed` | `Feed.outlet` | `Heater.inlet` |
| `stream-heated` | `Heater.outlet` | `Flash Drum.inlet` |
| `stream-liquid`、`stream-vapor` | `Flash Drum.liquid`、`Flash Drum.vapor` | 两个最终出口 |

## 3. 触发运行

在「流程图」或「流程运行」点击「运行当前流程」或按 F5。若按钮不可用，先看悬停提示、底部「当前问题」和[常见阻塞点](#8-常见阻塞点)。在「计算过程」确认本次运行编号。首次直接等到完成即可。

若要逐个检查无回路稳态流程，在 `流程运行` 选择「运行并在首步前暂停」。活动栏出现「已暂停」后可看到已完成数和下一单元。选「单步（一个单元）」执行该单元，或选「继续本次运行」算到结束。在普通运行中点「暂停」会等到下一个单元入口。结果表始终标出结果所属的运行。暂停时可查看输入或编辑草稿，正式应用新输入后需重新运行。

若只想在某个出口过热时停下，在「流程运行」选已连接的物料出口，填入 K 或 °C 阈值，点「按此条件运行」。建模工程尚无快照时也能选择出口。以双进料 Mixer 为例，填入 38.85 °C，只有本步实际出口温度超过 312 K 才会在 Flash 前暂停。末步命中会直接完成。打开「计算过程」可按运行编号查看冻结阈值、实测值和判断。出现「监视值不可用」时，点「检查条件」回到出口选择器，也可用 F5 单独发起普通运行。

## 4. 查看结果

在「计算过程」确认本次运行已产生当前结果，点「查看结果」进入结果表。也可从顶部「流程结果」开始，按[结果审阅指南](review-solve-results.md#先看哪四处)交叉核对同一次运行。

在这个示例中，`stream-feed` 从 300 K、120000 Pa 经加热得到 345 K、95000 Pa 的 `stream-heated`。总摩尔流量保持 5 mol/s，甲烷和乙烷摩尔分数为 0.35 和 0.65。Flash 进口应为 `stream-heated`，此工况为单气相。`stream-vapor` 为 5 mol/s，`stream-liquid` 为零，空出口可无相行、焓值和窗口。[单相与两相读数](review-solve-results.md#4-最后看-flash-outlet)

### 离线核对 Antoine 包与 TP Flash 结果

若本机已缓存构建依赖，可在仓库根目录用以下命令重算公开的 Feed–Heater–Flash 示例。请求指定随库提供的二元烃包和本地示例索引。索引中的账户是夹具标识，运行只读取本地文件。 [请求](../../examples/automation/bundled-tp-flash.request.json) · [示例索引](../../examples/automation/bundled-tp-flash.index.json)

```sh
cargo build --locked --offline -p radishflow-studio
target/debug/radishflow-studio --headless execute examples/automation/bundled-tp-flash.request.json
```

本例在 345 K、95000 Pa 下闪蒸 5 mol/s 进料。Antoine 关系为 `ln(P_sat / kPa) = A − B / (T[K] + C)`，A 对应该单位约定下的自然对数，B、C 以 K 计。将饱和压换算为 Pa 后，用 `K_i = P_sat,i / P` 求理想相平衡。两相时求使 `Σ z_i(K_i−1)/(1+β(K_i−1)) = 0` 的气相分率 β，得到 `x_i = z_i/(1+β(K_i−1))`、`y_i = K_i x_i`。单相时按相区端点取值。公开演示包在此工况给出气相出口 5 mol/s、液相出口 0 mol/s。此处的超临界纯组分饱和压外推仅供演示。 [模型和适用范围](../thermo/mvp-model.md#已实现公式与输入约定)

在 `queries[0].value` 核对 `status = current`。其中 `origin.execution.package` 给出实际 ID、版本、来源类型、规范化 payload 指纹和热力学／闪蒸实现。出口读数在 `fields[].variable`，按流股 ID 和字段查找。对任何包都应先核对来源，再比较数值和各组分进出衡算。工程按包 ID 选包，历史重放还需同一工程字节、实现和相同版本的内容指纹。

如果这份请求运行失败，可按回执确认所需资源。

| CLI v3 回执 | 如何恢复 |
| --- | --- |
| 退出码 3，`error.details.reason = cached_package_missing` | 显式选择的 ID 在索引中缺席。核对工程所需包，恢复匹配版本的本地记录和文件。 |
| 退出码 4，`steps[0].diagnostic.message` 含 `has expired` | 包已登记，但资源已到期。取得有效且匹配的包。复现历史结果时还需核对上次回执里的版本与内容指纹。 |
| 同为退出码 4，正文含 `requires remote evaluation` | 所选包要求远端求值。运行这个离线示例需使用支持本地装配的包。 |
| 退出码 4，`error.details.reason = local_cache_unavailable`，正文指出摘要或长度不符 | 核对索引、清单和参数文件是否来自同一份包，再恢复匹配的一套。即使旧清单留空，索引声明的值仍须匹配。长度和 SHA-256 都按规范化的 payload JSON 计算。 |

包到期或要求远端求值时，查看 `queries[0].value.origin.execution`。其中 `solver_implementation` 为 `not-invoked`，`package` 为 `null`。若同步缓存完整性检查失败，步骤为 `start_failed`，整个 `origin.execution` 为 `null`。这三种失败均可读取诊断。恢复资源后重新执行同一条命令，核对求解器名、包指纹和出口流量。 [CLI 结果资格与来源](../reference/headless-cli.md#新版-v3查询)

## 5. 保存并重新打开

1. 选择「文件 → 另存为…」，为示例副本指定新的 `*.rfproj.json` 路径，保留仓库原件。
2. 从「文件 → 打开项目…」选中刚保存的副本。仅返回已有工作区不会重新读取文件。
3. 核对物性包、连接和输入，再按 F5，重新检查上面的出口流量。工程保存输入，重开后须取得新的运行结果。

未命名工程首次点击 `保存` 会进入与 `另存为...` 相同的保存选择器。选择已有工程后，在 Studio 中核对目标路径再确认覆盖。若还需升级工程格式或能力，请一并核对升级提示。

在 macOS 上按 `Cmd+Q` 并选「保存并关闭」时，选择已有工程会先出现系统替换提示，再由 Studio 显示要覆盖的路径。默认焦点在「取消另存为」。按 Escape 可回到关闭确认，重新选择文件。核对路径后可按 Tab 选中「覆盖保存」，再按 Enter 保存。若仍有未提交的字段，窗口会列出草稿，选择「取消关闭」即可返回编辑。

等待确认时，如果工程输入变化，或目标文件被外部改写、删除，原覆盖确认会失效。看到「保存目标已失效」时，可重新选择路径。显热回流工程若提示另存为失败，可检查目标后点击「重试另存为」。Studio 会按当前工程和目标文件重新准备保存。目标已存在时，还需再次确认覆盖。 [保存验收](../topics/project-lifecycle-storage.md#验收标准)

`*.rfproj.json` 保存流程、参数、连接和工程元信息。画布位置与视口偏移存放在同目录的 `*.rfstudio-layout.json`。拖动单元、平移和「适应内容」只更新布局。

在未命名工程中平移画布或点击「适应内容」，首次保存后再打开，画布会回到上次手动调整的位置。用「另存为」创建副本也会带上这个位置。如果一直使用自动居中，副本重开时会按窗口大小居中。

点击「适应内容」后，画布会显示新偏移和保存结果。如果提示布局保存失败，调整后的位置仍保留在画布上。修复提示中的布局文件后，可再次保存工程，或点击「适应内容」重新计算并保存偏移。

使用「保存并关闭」时，如果窗口提示「画布布局尚未保存」，工程正文已写入。修复提示中的布局文件后，点击「重试保存布局并关闭」即可补写画布布局。也可以选择「放弃布局更改并关闭」，或点击「取消关闭」返回工程。

## 6. 从空白项目建模

首页「新建项目」会先进入「物性」页。从[建模输入前置项](author-small-cases.md#建模输入前置项)开始，选择物性包与组分后再放置单元。

使用 PR76 时请选择[新建空白 PR76 工程](studio-quick-start.md#从空白-pr76-工程开始)，直接进入流程图。无回路工程可先保存，补齐并应用后自动计算。重开先查阅，需要时点「恢复自动」。复算回流或独立核对已保存的文件时，使用「文件 → PR76 只读复算…」。

## 7. MVP β 小案例作者路径

要使用带任务清单的入口，选择 [Mixer-Flash](author-small-cases.md#mixer-flash-小案例) 或 [Heater-Flash](author-small-cases.md#heater-flash-小案例)。手工练习与内置示例使用不同工况，按各自的输入核对。

## 8. 常见阻塞点

先看「流程运行」「当前问题」和「计算过程」。定位操作保留原输入，修复模型前须核对对象及将被放弃的草稿。

- 若提示「本次未运行」，检查单元和流股的待提交输入。仅获焦的数值框不算草稿。已改动的值即使合法也要先应用或取消。点「返回编辑」或从清单返回字段，核对输入单位。草稿阻止本次 F5 时，运行号不变，原来仍有效的失败诊断可以继续定位。
- 先检查组成是否为空、引用是否已选入项目以及分数和是否为 1。若已归一仍在 Feed 失败，核对实际物性包要求的组分 ID。二元烃包下的纯甲烷还需要显式填写乙烷 0。只有工程也缺乙烷时才需先去物性页。详见[进料组成检查](../topics/property/component-catalog-and-selection.md#求解前核对进料组成)。
- 检查已选包、端口绑定和[必填输入](../reference/units-and-conventions.md#studio-运行前必填输入)。本例要求 Feed 温压和总摩尔流量均为有限正值，Heater 与 Flash Drum 已提交温压。`solver.step.parameter` 可见于加热器出口压力高于入口的工程。[参数和连接修复](author-small-cases.md#修复参数和连接)
- `solver.step.stream_input` 指向求解时无法使用的流股输入，如缺少组成。若提供「检查流股组成」，按 F8 定位到流股和端口，补齐后按 F5。切到旧失败只改变审阅对象。[双进料示例](../topics/unitops/mixer.md#双进料跨运行返回)
- `missing_upstream_source`、`unbound_outlet_port`、回路或自环等问题可按画布标记查找端口。流股已不存在时应定位到仍引用它的单元与端口。
- 使用 `Create outlet stream` 修复未绑定出口时，若有受影响草稿，先核对确认框列出的字段。取消保留草稿和原连接。确认后可执行一次工程撤销恢复原绑定，已放弃的草稿不恢复。新建的出口还需检查流量和组成。[恢复步骤](../topics/unitops/feed-source.md#修复未绑定出口与工程撤销)

## 9. 下一步建议

在副本中修改一个进料字段，应用后重新运行，核对[结果来源与资格](review-solve-results.md#查看计算来源与结果资格)。若要保存读数，参照[复制与导出](review-solve-results.md#当前快照复制--导出)。
