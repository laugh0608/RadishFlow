---
maintenance: living
---

# 工程会话与界面状态归属

更新时间：2026-12-24

本文供维护 Studio、`rf-ui`、无界面入口和工程生命周期的开发者使用。以双进料工程重开为主线，列出现有写入入口、读取方、唯一所有者和重置条件，给出抽离前后的对照方法。

范围不含新接口承诺、工程格式变化、求解算法验证或桌面壳选型。现行分层见 [App 架构](app-architecture.md)，实施顺序见[路线图](../radishflow-mvp-roadmap.md#宽底座实施顺序)。

[顺序 1 退出依据](#接下来的事项) · [重开回归清单](#双进料重开回归清单) · [提交与回放](#文档命令历史迁移评审)

## 现行写入路径

Studio 的 [`RadishFlowStudioApp.state`](../../apps/radishflow-studio/src/studio_gui_shell/mod.rs) 用壳内 `AppState` 区分 `Failed` 与 `Ready`。进入 Ready 后，沿 `platform_host` 到 [`StudioRuntime.session`](../../apps/radishflow-studio/src/studio_runtime.rs)，最终由 [`BootstrapSession.app_state`](../../apps/radishflow-studio/src/bootstrap/mod.rs) 持有可编辑的 **`rf_ui::AppState`**。窗口模型、命令回执、运行时快照和结果表只读投影。事务候选可以临时复制，操作成功才替换原值，不能让两个入口各自维护可写工程。

工程指一次打开会话，应用包括跨工程任务与服务，界面包括桌面壳和展示模型。`rf-app` 管理文档事务、输入校验、运行接收、结果资格、对象与变量读取及规格检查状态。Studio 与 `rf-ui` 仍管理完整会话。重开指成功替换可编辑工程，取消与失败见[打开顺序](#打开顺序与失败边界)。

## rf-ui 字段表

[现有定义与初始化](../../crates/rf-ui/src/state.rs)中，`AppState::new` 创建工作区，[装载器](../../apps/radishflow-studio/src/document_lifecycle_driver.rs)恢复工程值并标记已保存。[v4 装配](../../apps/radishflow-studio/src/document_lifecycle_driver/flow_plan.rs)另恢复对象身份、关注清单、计划及能力，预留计划引用的标识。

### AppState

| 字段 | 现有写入方 → 读取方 | 目标所有者与重开规则 |
| --- | --- | --- |
| `workspace` | 装载、命令与运行接收 → 变量、规格、保存、界面与 CLI | 工程拥有下表业务字段。重建工作区，即使文件路径和修订相同 |
| `auth_session`、`entitlement` | 登录、授权与缓存同步 → 物性包选择及运行预检 | 应用。新宿主按启动策略初始化和同步，工程文件不携带登录或租约 |
| `preferences` | 初始化及偏好应用 → 面板默认值、历史上限 | 应用持有结果保留策略，界面持有主题、语言、面板默认值和最近列表。新 AppState 从默认值起步，实际桌面偏好另由壳读取 |
| `log_feed` | 应用命令和运行事件追加 → 运行栏、日志投影 | 应用日志。现行随宿主新建，与跨重开的任务摘要分开 |

### WorkspaceState

| 字段 | 现有写入方 → 读取方 | 目标所有者与失效条件 |
| --- | --- | --- |
| `document` | 装载、正式命令、撤销重做 → 保存、查询、求解冻结输入 | 工程。`WorkspaceState` 直接持有 [rf_app::FlowsheetDocument](../../crates/rf-app/src/lib.rs)。重开恢复磁盘修订、元数据和流程，正式修改和撤销均推进修订 |
| `document_path`、`last_saved_revision` | 装载或成功保存时 `mark_saved` → 保存及离开检查 | 工程。未命名时未设，重开取新路径和磁盘修订，写入失败不前移 |
| `allocated_unit_ids`、`allocated_stream_ids` | 初始化、创建及计划保留 → 新对象分配 | 工程。删除和历史分支不释放已分配 ID，重开按新文档和计划重建 |
| `object_identities` | 显式初始化、装载及对象变更 → 引用解析、保存、设备关联 | 工程。仅在启用时维护创建身份和已存投影，重开只恢复文件提供的身份 |
| `command_history` | 正式文档命令记录前后快照，回放成功后移动游标 → 历史命令与可用性 | 工程。工作区持有历史，调用 [rf-app 回放](#文档历史回放)。保存不清历史，重开清空。与计划、设备、显示单位的历史分离 |
| `project_presentation` | [显示事务](../../crates/rf-ui/src/state/project_presentation.rs)及保存回执 → 编辑换算、显示、脏检查 | 工程持有正式单位、已存值、来源版本及显示事务。视图覆盖只在会话内，重开舍弃覆盖及历史，显示变化不推进求解修订 |
| `flow_plan` | 计划草稿、应用、撤销及保存 → 装配、重算、结果资格 | 工程。重开从已存计划或默认值初始化，丢弃旧草稿与代次。计划变更独立于文档修订 |
| `variable_watch_list` | 关注清单命令与保存 → 浏览器和离开检查 | 工程。由 v4 恢复已存引用及顺序，不恢复上次界面选择 |
| `engineering` | 设备正式事务、装载及任务接收 → 设备查询、保存与采纳 | 工程。恢复已存基础及任务，重建历史和计算资格 |
| `equipment_editor` | 设备编辑与影响确认 → 应用、放弃、离开检查 | 工程拥有待提交内容和确认依据。新工作区无旧编辑，控件焦点留在壳 |
| `drafts` | 检查器和变量编辑 → 提交、运行预检、离开检查 | 工程持有 `fields` 和 `next_numeric_generation`，界面持有 `active_target` 选择意图。切目标不能冒充提交，重开新建 |
| `material_balance` | 独立物料任务配置与接收 → 独立结果查询 | 工程。重开重建，清结果撤销对应资格，不占流程快照 |
| `flow_run_acceptance` | [工作区](../../crates/rf-ui/src/flow_run.rs)调用 [rf-app 接收判断](../../crates/rf-app/src/flow_run.rs) → 运行身份、诊断和结果守卫 | 工程。重开产生新会话身份，输入变更新建输入身份，撤销接收更新 epoch。事务克隆保留身份 |
| `solve_session` | [`rf_app::SolveSessionState<FlowSnapshotHeader>`](#流股校验与求解会话) 记录运行意图和状态，供调度及查询读取 | 工程。以装载修订初始化，不恢复旧运行或成功编号 |
| `snapshot_history`、`flow_failure` | 合格的成功或失败回执 → [当前结果查询](../../crates/rf-ui/src/result_query.rs)、诊断、复制与导出 | 工程。成功清失败并限量保留快照，失败不能借旧成功导出。清结果和重开均清除两项 |
| `run_panel` | 状态刷新及提示同步 → 运行栏按钮、修复操作 | 界面展示派生值。新建时按新求解状态生成，接收资格由工程判定 |
| `canvas_interaction`、`selection`、`panels` | 画布事件、选择和面板设置 → 绘制、检查器、命令可用性 | 界面。重开重新初始化，面板按偏好，布局与视口另读。正式编辑使画布建议失效 |

### ProjectDepartureCheckpoint

[工作区一次捕获九项状态](../../crates/rf-ui/src/state/project_departure.rs)。字段保持私有，调用者只持有和比较检查点。新请求、等待期间重验及过期后的重新确认均读同一工作区。

| 字段 | 捕获来源 → 确认时比较 | 目标所有者与失效条件 |
| --- | --- | --- |
| `inputs` | 正式输入版本和各字段的 [InputEditCheckpoint](../../crates/rf-ui/src/state/input_discard.rs) → 当前编辑 | 工程。数值比较代次和编辑身份，其他字段比较草稿内容及状态 |
| `plan`、`plan_draft` | [FlowPlanEditContext](../../crates/rf-ui/src/flow_plan.rs) 与草稿代次 → 当前计划 | 工程。会话、已应用计划代次或草稿代次变化即失效 |
| `presentation`、`watch_list` | 完整呈现状态与关注清单 → 当前值 | 工程。比较视图、历史、清单顺序、代次和各自保存基线 |
| `engineering`、`equipment_editor` | 正式设备与编辑器各自的检查点 → 当前检查点 | 工程。任一不匹配均需重新审阅 |
| `saved_revision`、`project_path` | `last_saved_revision` 与 `document_path` 的原生字符串 → 当前保存基线 | 工程。区分未命名、保存推进和另存换路径，显示相同仍要逐值比较 |

## Studio 字段表

### ReadyAppState

字段见[壳状态](../../apps/radishflow-studio/src/studio_gui_shell/mod.rs)。区分 [`open_project` 当场重置](../../apps/radishflow-studio/src/studio_gui_shell/app.rs)、下一帧校验与再次展示时校验。没有统一清零所有面板的步骤。

| 字段 | 现有写入方 → 读取方 | 目标所有者与重开动作 |
| --- | --- | --- |
| `platform_host` | 构造候选宿主、替换 → 事件派发、模型读取 | 界面拥有宿主，工程由其内部会话唯一持有。项目和布局都成功才换入 |
| `background_runs` | 安装共享所有者、提交、轮询 → 运行栏、日志和计算过程 | 应用。分离旧任务后将同一所有者挂到新宿主，保留运行编号和摘要 |
| `h3_flow_run`、`read_only_project` | [只读审阅与关闭](../../apps/radishflow-studio/src/studio_gui_shell/project_read_only.rs) → 设备复核及轮询 | 应用管理 H3 任务，界面管理审阅页。关闭时分离对应任务，保留回收路径，不把只读页当可编辑工作区 |
| `pending_run_exit` | 开始关闭、返回编辑、等待结束 → 退出等待页 | 界面持窗口和等待时间，应用控制停止提交与收尾。完成后重验离开条件，返回时恢复提交 |
| `run_log_origin`、`run_log_return_button`、`activity_log_return_focus` | 日志进入、返回 → 焦点恢复 | 界面。由导航和焦点消费，活动编号消失时重定向，不作为结果凭据 |
| `execution_trace`、`run_diagnostic_navigation`、`flow_path`、`canvas_stream_layer` | 步骤、诊断、路径与图层选择 → 绘制和返回 | 界面。替换宿主时一起清空，当前会话过滤任务历史 |
| `platform_timer_executor`、`command_palette` | 平台计时与面板操作 → 事件派发 | 界面。换宿主重建计时执行器、关闭命令面板，运行操作仍按捕获的任务身份校验 |
| `project_open` | 文件入口、确认、成功与失败处理 → 弹窗、首页、最近项目 | 界面管理交互，工程负责判定是否允许离开，详见下表 |
| `pending_unit_deletion`、`pending_input_action` | 删除、历史和修复请求 → 影响确认 | 界面保存待确认请求，工程验证目标、草稿与操作，换入成功清空 |
| `pending_result_export`、`pending_format_upgrade`、`pending_identity_initialization` | 导出、保存预览与身份初始化 → 确认和执行 | 界面持请求，工程重验快照或保存依据，换入成功清空 |
| `unit_settings` | 单位设置、应用或取消 → 设置页与离开检查 | 界面。设置打开时先拦截切换，成功后清工程、视图草稿与关闭记录，保留全局默认单位 |
| `home_workspace_return_available`、`home_selected_recent_project` | 成功打开与首页选择 → 返回入口、最近卡片 | 界面。可编辑工程打开成功启用返回。路径无法写入最近项目时选中当前工作区 |
| `home_selected_current_workspace`、`home_selected_example_project` | 首页选择和卡片校验 → 高亮与打开动作 | 界面。由首页刷新选择，不能写入工程 |
| `screen`、`active_authoring_case`、`equipment` | 导航与新建引导 → 页面呈现 | 界面。退出引导、重建设备页，默认进入工作台，有设备任务时进入设备页 |
| `result_inspector`、`modeling_problems` | 快照选择、规格检查及定位 → 对比、提示、返回 | 界面清快照选择，按新文档替换检查会话和定位。规则与检查结果归应用查询 |
| `material`、`temperature_watch` | [物料面板](../../apps/radishflow-studio/src/studio_gui_shell/material_balance.rs)与[温度停点](../../apps/radishflow-studio/src/studio_gui_shell/temperature_watch.rs) → 控件和运行请求 | 界面。渲染时按归属丢弃不匹配的物料草稿或重建温度停点，结果表另验当前性 |
| `flow_plan` | 运行页选择、预检缓存、采纳预览 → 计划面板 | 界面。非工作区正式计划，打开时不整体重置。[就绪缓存](../../apps/radishflow-studio/src/studio_gui_shell/flow_plan/readiness.rs)按输入和计划重新核对，临时选择和提示另审 |
| `variable_browser`、`reconnect_picker` | 浏览与重连选择 → 字段、候选和预览 | 界面。下一帧在 [浏览器](../../apps/radishflow-studio/src/studio_gui_shell/variable_browser/mod.rs)与[重连](../../apps/radishflow-studio/src/studio_gui_shell/stream_reconnect.rs)校验会话及只读状态，失配清除 |
| `left_sidebar_tab`、`right_sidebar_tab`、`bottom_drawer_tab`、`module_palette_filter`、`component_filter` | 切页、搜索 → 面板渲染 | 界面。打开清组分过滤，其他选择由各页保持或校正，变量会话失效可退回检查器 |
| `canvas_viewport_navigation`、`canvas_initial_viewport_fit`、`manual_canvas_viewport`、`canvas_viewport_fit_to_content_requested` | 视口操作及布局装载 → 画布定位 | 界面。重置导航和适配请求，从新布局恢复手动视口或确定初始适配 |
| `canvas_viewport_drag`、`canvas_unit_drag`、`canvas_command_result` | 画布手势与命令反馈 → 拖动预览和提示 | 界面。换入时清空 |
| `last_area_focus`、`drag_session`、`active_drop_preview`、`drop_preview_overlay_anchor`、`last_viewport_focused` | 窗口焦点与面板拖放 → 快捷键、预览、浮层 | 界面。换入时清空 |
| `project_file_picker`、`preferences_path`、`locale` | 壳初始化、语言选择 → 平台选路、偏好存取与本地化 | 界面。随壳保留，不从工程正文恢复 |

### ProjectOpenState

| 字段 | 现有写入方 → 读取方 | 目标所有者与重置条件 |
| --- | --- | --- |
| `path_input`、`notice` | 手输、选路、错误及成功处理 → 文件页与提示 | 界面。选路可改文本。无法无损表示时清空输入，避免误开同显示名文件。输入文本不改变工作区路径 |
| `recent_projects`、`recent_case_tiles` | 偏好读取、记录最近项目 → 首页与打开入口 | 界面。可编辑工程打开或保存成功后记录可表示的路径。持久化失败显示警告，保留工作区 |
| `pending_confirmation`、`pending_blank_project_confirmation`、`pending_authoring_blank_project` | 打开或新建请求 → 取消或确认 | 界面拥有互斥意图。取消解除相应请求，确认重验后取走请求，失败需重新发起 |
| `pending_save_as_overwrite`、`pending_close_window_confirmation` | 另存或关窗 → 覆盖与关闭处理 | 界面持有待办，保存侧另验目标。取消对应操作或成功换入时清除 |
| `departure_checkpoint` | [离开检查](../../apps/radishflow-studio/src/studio_gui_shell/input_departure.rs)向工作区取值 → 确认、关闭和退出等待结束 | 工程生成，界面随请求保管。新请求重新捕获，失配时更新，成功换入后清除。取消打开后即使仍存检查点也没有待执行请求 |

### BootstrapSession

| 字段 | 现有写入方 → 读取方 | 目标所有者与重置条件 |
| --- | --- | --- |
| `app_state` | [启动与调度](../../apps/radishflow-studio/src/bootstrap/runtime.rs) → 命令、查询、宿主投影 | 工程及应用字段按上表拆分。当前随候选宿主装配，失败不替换旧宿主 |
| `cache_root`、`auth_cache_index`、`control_plane_client` | 启动配置、缓存与授权事件 → 物性装载、授权同步 | 应用。宿主按配置取得资源，重开不删除磁盘缓存，不把凭据写入工程 |
| `facade` | 装配和安装后台所有者 → 命令预检、求解和派发 | 应用。[StudioAppFacade](../../apps/radishflow-studio/src/app_facade.rs) 的 `solve_service` 处理求解，`background` 连接共享任务与缓存，宿主替换后重新挂接 |
| `session_policy`、`entitlement_session_state`、`host_runtime`、`entitlement_preflight` | 启动、授权预检与事件 → 租约、计时和提示 | 应用。按新宿主策略初始化，桌面可编辑重开配置使用 Skip，平台定时器留在界面 |

[平台宿主](../../apps/radishflow-studio/src/studio_gui_platform_host/mod.rs)的 `driver` 经 GUI Host、窗口管理器和窗口会话转到 Runtime。计时调度、日志、通知、布局、位置与拖放预览随宿主构造。[AppHostStore](../../apps/radishflow-studio/src/studio_app_host/mod.rs) 由窗口快照生成，不能单独提交文档。[Runtime](../../apps/radishflow-studio/src/studio_runtime.rs) 的 `next_host_effect_id`、`pending_host_effects`、`stale_host_effect_ids`、`last_applied_host_effect_id` 属于原宿主的外部效果派发与回执，不能当成工程身份或流程任务编号。

### StudioRunOwner

| 字段 | 现有写入方 → 读取方 | 目标所有者与重置条件 |
| --- | --- | --- |
| `flow`、`equipment`、`material` | [提交、取消、分离、轮询](../../apps/radishflow-studio/src/studio_run_owner/mod.rs) → 后台占用与接收 | 应用。共享一个计算名额，分离不等于线程已退出，回收前不能把同一名额交给新运行 |
| `activity`、`history`、`next_number` | 接受任务、记录终态 → 活动日志与计算过程 | 应用。保留最近 8 条终态摘要，编号跨重开递增，旧明细移出不撤销当前快照 |
| `accepting` | 退出、恢复提交 → 接单判断 | 应用。等待退出时拒绝新任务，返回后恢复，不随工程重开重新分配 |
| `last_auto_attempt`、`waiting_for_flow_drafts` | 自动检查、草稿阻塞、分离及重新激活 → 自动运行判断 | 应用。按运行资格与待算原因去重，记录尝试解除等待，显式重新激活可再检查 |

## 草稿提交与放弃

- **编辑和提交。** [检查器](../../crates/rf-ui/src/state/stream_inspector.rs)校验目标与字段。[数值提交](../../crates/rf-ui/src/state/numeric_edit/transaction.rs)核对变量和编辑版本，解析 SI 值并验证。候选流程与原流程相同才跳过历史。继承值改为同值指定仍是变更。无效或过期时保留编辑，取消只放弃对应草稿。
- **运行和保存。** 文档、计划、显示、设备、关注清单任一脏，或检查器、设备编辑器、计划任一有待提交输入，都需离开确认。数值仅按 pending 计数。组成草稿 `1e-` 阻止新算，不替换已提交输入的快照。保存正式内容不会自动应用草稿。[计划草稿](../../apps/radishflow-studio/src/studio_gui_shell/result_export.rs)可另行阻止结果输出。
- **历史、删除与修复。** [确认操作](../../apps/radishflow-studio/src/confirmed_input_action.rs)核对输入检查点。删除还核对当前目标且只放弃该对象相关草稿，历史和修复覆盖全部检查器草稿，修复另验失败与动作。候选上先移除受影响输入再执行命令，操作失败或没有实际回放时保留原状。PR76 仅回放负荷时文档修订不变，须同时更换计划代次并移动命令游标。
- **离开工程。** 用户确认放弃只允许继续尝试打开。若检查点失配，更新提示并等待重新确认。直到候选可替换时才丢弃旧工作区。保存预览的 `ProjectDraftCheckpoint` 仅覆盖检查器、计划草稿和设备编辑器，不能取代完整的离开检查点。

## 打开顺序与失败边界

1. 桌面从文件、示例或最近项目进入 `request_open_project`。先处理未关闭的单位设置，再捕获离开检查点。取消选路、取消确认或确认过期均不切换工程。
2. 从 [`read_studio_project_for_review`](../../apps/radishflow-studio/src/document_lifecycle_driver.rs) 读取候选。版本探测失败、正文错误和整份只读分别处理。只读审阅有独立分支，普通只读视图分离后台任务，H3 流程审阅另有处理。两者都不走可编辑宿主替换。
3. 可编辑候选必须成功构造 `StudioGuiPlatformHost` 并装载手动视口。正文或布局失败只更新相应提示与日志，保留当前工程、历史、草稿、快照、后台任务与最近列表。布局文件缺失和已有文件损坏分别处理。
4. [`replace_background_host`](../../apps/radishflow-studio/src/studio_gui_shell/background_run.rs) 分离旧任务、换入宿主、清理导航、挂回共享所有者。再刷新检查与界面，更新最近项目。任务运行号、工程修订、成功快照序号分别计数。[回执接收](#哪些变化影响确认和回执)只结算一次。
5. CLI 每次请求单独装配。[同一份字节](../../apps/radishflow-studio/src/headless/project_file.rs)用于摘要、版本探测和解析。[版本化入口](../../apps/radishflow-studio/src/headless/v3/mod.rs)按协议限制工程版本、计划能力和对象身份。CLI v4 只接受对应的 Sequential 范围，桌面审阅支持更宽的计划与设备能力。共享装载不能放宽旧协议，CLI 不读取桌面偏好或布局，不提交文件。

## 双进料重开回归清单

把[公开示例](../../examples/flowsheets/feed-mixer-flash-binary-hydrocarbon.rfproj.json)的 A、B 改为纯乙烷、纯甲烷，显式补零，使用 SI 显示单位，见 [v2、r2 测试副本](../../apps/radishflow-studio/tests/fixtures/dual-feed-r2.rfproj.json)。两股均为 300 K、650000 Pa，分别为 2、3 mol/s，使用 `binary-hydrocarbon-lite-v1`。只用临时目录，保留工程 ID，按原字节计算摘要。分别验文件 v2、文档 r2 和 CLI v4。

| 场景 | 必须保持的行为 | 自动化依据 |
| --- | --- | --- |
| 取消选路、取消确认、确认后正文截断 | `1e-` 原文、已提交快照、复制与导出资格仍在，F5 不新增运行，损坏件不被改写 | [组成草稿与取消](../../apps/radishflow-studio/src/studio_gui_shell/tests/modeling_problems/dual_feed/trace_return/reopen.rs) |
| 等待确认时改为 `0.8` | 数量未变也须重新确认。旧确认不能清草稿、历史或快照。确认后成功换入才丢弃 | [同路径重开](../../apps/radishflow-studio/src/studio_gui_shell/tests/modeling_problems/dual_feed/trace_return/reopen.rs) |
| 有效工程配损坏布局，修复再选 | 失败指向布局，原工作区、偏好与最近顺序保留。重试成功恢复目标视口并置顶 | [布局与英文诊断](../../apps/radishflow-studio/src/studio_gui_shell/tests/modeling_problems/dual_feed/trace_return/reopen.rs) |
| 暂停在第一步再打开 | 取消和读取失败保留原任务。重开成功分离任务，回收为 Cancelled、Detached、未应用，共享所有者与运行号连续 | [离屏暂停与重开](../../apps/radishflow-studio/src/studio_gui_shell/tests/modeling_problems/dual_feed/trace_return/reopen.rs) |
| 成功载荷已产生但尚未接收 | 用通道控制线程退出时机。旧执行为 Succeeded，重开后接收为 DifferentSession，整个新 AppState 不变。新任务独立接收，快照从 1 开始 | [工作线程回执](../../apps/radishflow-studio/src/workspace_run_owner/tests.rs) |
| 同 ID、同修订、同号快照，原路径与异路径往返 | 重开无旧步骤、诊断、快照及可撤销或重做记录。旧复制与导出请求不能复活。将 B 改成 7 mol/s 的同修订副本，混合流量应为 5 → 9 → 5 mol/s | [跨文件重选](../../apps/radishflow-studio/src/studio_gui_shell/tests/modeling_problems/dual_feed/trace_return/reopen.rs)、[按钮按下与松开](../../apps/radishflow-studio/src/studio_gui_shell/tests/result_export/buttons.rs) |
| 草稿冲突下撤销、重做、删除或修复 | 取消、过期或操作失败保留原输入，成功只放弃已确认范围，显示历史独立 | [离开保护](../../apps/radishflow-studio/src/studio_gui_shell/tests/input_departure.rs)、[逐股修复](../../apps/radishflow-studio/src/studio_gui_shell/tests/modeling_problems/dual_feed.rs) |
| Studio 后台与 CLI v4 往返 | 同一后台管理器依次运行原件、副本、原件，每次依序执行 A、B、Mixer、Flash Drum。序号均为 1，旧回执失效。CLI 冷查、执行、再冷查为 missing、current、missing，均退出 0。对照计划和物性包指纹、5 股物流的 45 个 SI 字段与来源。混合出口和汽相 5 → 9 → 5 mol/s，液相零流。原件甲烷 0.6、乙烷 0.4 | [跨入口对照](../../apps/radishflow-studio/tests/headless_cli/shared_flow_execution/dual_feed.rs)、[逐字段检查](../../apps/radishflow-studio/tests/headless_cli/shared_flow_execution.rs) |
| 缺组分零值 | r0 两股缺零定位 A，r1 只补 A 定位 B，均退出 4、`solver.step.execution`。同路径 r2 缺 B 零值也无成功字段，恢复原件后复算成功。摘要错配退出 2 | [失败位置与原字节](../../apps/radishflow-studio/tests/headless_cli/shared_flow_execution/dual_feed.rs) |
| 磁盘边界 | 对照路径的工程字节在装载、重算和冷查后不变。CLI 每次请求前后比对整个临时目录，禁止新增、删除或改写。桌面成功打开按规则更新独立偏好，显式保存另计 | [进程与偏好隔离](../../apps/radishflow-studio/tests/headless_cli.rs)、[目录快照](../../apps/radishflow-studio/tests/headless_cli/v3.rs) |

在仓库根目录运行四组定向测试，首组覆盖库、离屏壳和集成测试。

```sh
cargo test --locked --offline -p radishflow-studio dual_feed
cargo test --locked --offline -p radishflow-studio --bin radishflow-studio input_departure
cargo test --locked --offline -p radishflow-studio --lib workspace_run_owner::tests
cargo test --locked --offline -p radishflow-studio --test headless_cli shared_flow_execution
```

离屏壳验证交互，Studio 后台和 CLI 子进程独立验证同一保存件。原生窗口和 TXT 逐项对照见 [12 月 14 日记录](../devlogs/2026-12/2026-W51.md#2026-12-14-双进料同路径重开与会话隔离)。不据此认定物性精度、跨平台原生行为或应用层已整体脱离 GUI。

## 首批迁移范围评审

**首批已迁移可编辑工程的文档构造与修订，保留原有换入时机。** 桌面和 CLI v4 已复用 `app_state_from_stored`。装载时可以先构造候选文档，宿主换入仍要等布局、任务和确认条件满足。文档 ID 随文件保留，同一路径再次打开也必须重新分配会话身份。

| 边界 | 实现与约束 |
| --- | --- |
| 文档 | [rf-app](../../crates/rf-app/src/lib.rs) 定义 `DocumentId`、`DocumentMetadata`、`FlowsheetDocument` 和 `DateTimeUtc`（`SystemTime`）。[rf-ui](../../crates/rf-ui/src/lib.rs) 直接重导出相同类型，工作区只持有一份可写文档 |
| 新建与重开 | [空白工程](../../apps/radishflow-studio/src/bootstrap/seed.rs)用 `new` 从 r0 开始，初始时间相同。可编辑 v1–v4 由 [Studio 装载器](../../apps/radishflow-studio/src/document_lifecycle_driver.rs) 将解码后的流程、全部元数据与磁盘修订一次交给 `from_revision`。文档元数据版本和工程文件版本分别保留，装载不生成命令或编辑时间 |
| 正式修改 | [工作区](../../crates/rf-ui/src/state.rs)现经 [`DocumentSessionMut`](../../crates/rf-app/src/document_session.rs)完成[提交](#文档提交边界)与[回放](#文档历史回放)。变更时推进一次修订、更新 `updated_at` 并撤销旧输入资格，保留文档身份和创建时间 |
| 依赖 | Studio 与 `rf-ui` 直接依赖 `rf-app`，后者只直接依赖 `rf-model`。文件解码在 `rf-store`，版本与能力判定、[只读查询](../../apps/radishflow-studio/src/headless/v3/query.rs)、设备及 H3 路径未迁移 |
| 首批保留 | 当时只迁文档构造与修订。后续迁移见[进展与待办](#接下来的事项)。选路、布局、最近项目、弹窗、面板和焦点仍由壳处理 |

[文档测试](../../crates/rf-app/tests/document.rs)覆盖新建、恢复、替换。[装载回归](../../apps/radishflow-studio/src/document_lifecycle_driver/presentation_tests.rs)用创建与更新时间不同的 v2 工程验证旧导出路径、已存修订、历史、脏状态及文件字节。在仓库根目录执行下列命令，再跑[重开清单](#双进料重开回归清单)和全仓检查。

```sh
cargo build --locked --offline -p rf-app
cargo tree --locked --offline -p rf-app -e normal
cargo test --locked --offline -p rf-app
cargo test --locked --offline -p radishflow-studio --lib document_lifecycle_driver
cargo test --locked --offline -p radishflow-studio --test headless_cli
```

Studio 包已支持[纯 CLI 构建](#cli-独立构建与共享会话)。现有共享范围见[顺序 1 的出口记录](#接下来的事项)，完整会话仍有宿主职责。

## 离开检查与运行回执迁移评审

**第二批已抽离运行身份、计划代次和一次性接收判断。** 重开后路径、文档 ID、修订和快照号都可能相同。离开确认核对用户审阅的输入，回执接收核对发布资格，两者都要识别会话。

### 各入口如何使用检查点

| 入口 | 必须保留的顺序和失败边界 |
| --- | --- |
| [新建与打开](../../apps/radishflow-studio/src/studio_gui_shell/app.rs) | 单位设置未处理时先阻止离开。`needs_close_confirmation()` 决定是否提示，[九项检查点](#projectdeparturecheckpoint)决定确认是否仍有效。过期只刷新检查点并提示，需再次确认。空白工程等待默认单位后也要重验 |
| [另存覆盖与能力升级](../../apps/radishflow-studio/src/studio_gui_shell/project_save.rs) | `SaveTargetReview` 另存一份检查点，写入前同时复核目标文件摘要与兼容性。不能用离开许可替代覆盖许可，也不能用只检查草稿的 `ProjectDraftCheckpoint` 替代完整检查点 |
| [保存并关闭](../../apps/radishflow-studio/src/studio_gui_shell/project_close.rs) | 保存前和实际关窗前均核对。工程已保存、布局写入失败时按新的保存基线更新检查点，重试布局时仍要保护后续编辑 |
| [后台退出等待](../../apps/radishflow-studio/src/studio_gui_shell/background_run.rs) | 最后一个窗口仍有任务时先停接单、请求取消，再捕获等待检查点。回收后重验，失效或返回工作区时恢复接单，已取消的任务不会重新运行 |
| [可编辑宿主换入](#打开顺序与失败边界) | 打开工程先构造候选宿主并读布局，成功才分离旧任务、换入并挂回同一所有者。失败或取消保留旧任务和审阅状态。普通只读与 H3 审阅保持独立分支 |

[确认与保存](#第三批实施边界)共用工作区的原生路径。确认时比较原值，保存时另行处理文件身份、摘要和兼容性。

### 哪些变化影响确认和回执

| 变化 | 旧离开确认 | 旧流程回执首次提交 |
| --- | --- | --- |
| 同路径重开，文档 ID 与修订相同 | 成功换入后清除，旧会话的检查点也不匹配 | `DifferentSession`，新会话的待接收任务不受影响 |
| 正式编辑或撤销重做 | 正式输入身份或修订变化即失效 | `InputChanged`，[同修订分支](../topics/variable-browser/stable-references.md#分块回流的同修订分支)分别核对输入身份 |
| [应用或恢复计划](../topics/variable-browser/stable-references.md#分块回流的计划代次) | 正式配置改变才换代，旧确认失效 | `PlanChanged`，优先于同时发生的接收撤销 |
| 检查器草稿、计划草稿、显示事务或关注清单变化 | 对应检查点改变时失效 | 这些变化本身不撤销正式运行资格。结果显示与导出仍有各自的草稿保护 |
| 另存改变路径或保存推进基线 | 依新基线复核 | 保持原会话和正式输入资格 |
| 仅撤销接收资格 | 其余字段相同则保留 | `AcceptanceRevoked`，保留合格快照 |
| 相同输入与计划登记更新的运行 | 其他字段相同则保留 | `Superseded`，旧回执不清新任务 |

[计划编辑上下文](../../crates/rf-ui/src/flow_plan.rs)只核对会话、文档 ID 和已应用计划代次。输入检查点另验修订。`FlowRunQualification::same_input` 比较会话、文档 ID、输入身份和修订，完整资格还验接收代次，`FlowExecutionQualification` 再验计划代次。副本沿用身份，独立打开须新建工作区。`reset_flow_run_session` 仅重置流程接收和结果。

[接收](../../crates/rf-app/src/flow_run.rs)依次核对会话与文档、输入与修订、计划代次、接收代次及待接收运行 ID。通过才清除待接收项。重投直接报 `AlreadySettled`。[同步和后台完成](../../apps/radishflow-studio/src/solver_bridge/execution.rs)在同一独占借用中检查并发布成功或失败。线程已产生成功载荷、换入后才回收时，[后台摘要](../../apps/radishflow-studio/src/workspace_run_owner/mod.rs)可同时记录执行成功、因离开而取消和未发布。

### 第二批实施边界

- **应用层。** [FlowRunAcceptance](../../crates/rf-app/src/flow_run.rs) 由工作区持有，管理会话、输入、接收代次与待接收的运行。每次 `prepare` 签发独立的 `FlowRunId` 和不可克隆的 `FlowRunTicket`。`revoke_run` 只撤销匹配的任务。身份不序列化，`rf-app` 仍只直接依赖 `rf-model`。
- **计划与结果。** [rf-ui](../../crates/rf-ui/src/lib.rs) 保留原导出。[计划状态](../../crates/rf-ui/src/flow_plan.rs)用 `FlowPlanGeneration` 区分计划与草稿代次。[FlowRunReceipt](../../crates/rf-ui/src/flow_run.rs) 独占应用层凭据。[结果来源](../../crates/rf-app/src/flow_origin.rs)由 `rf-app` 判定，查询资格不授予发布权。
- **宿主。** [离开检查点](#projectdeparturecheckpoint)仍依赖输入、显示、设备和清单类型，整体下移会反向依赖 `rf-ui`。弹窗、宿主换入、线程与退出回收、设备及物料衡算、CLI 协议和工程文件均维持原状。

[独立测试](../../crates/rf-app/tests/flow_run.rs)覆盖首个失配原因、拒绝后重复提交、旧回执与旧取消均不清新任务。另有编译失败测试约束凭据不可克隆。跨层复验包含[计划编辑](../../crates/rf-ui/src/flow_plan/tests.rs)、[执行与发布](../../apps/radishflow-studio/src/solver_bridge/execution_tests.rs)、[双进料重开](#双进料重开回归清单)和上表各入口。见[迁移前后对照](../devlogs/2026-12/2026-W51.md#2026-12-15-离开检查与运行回执迁移评审)。

## 第三批实施边界

[平台宿主](../../apps/radishflow-studio/src/studio_gui_platform_host/mod.rs)通过 `modeling_inputs()` 借用工作区。`WorkspaceState::project_departure_checkpoint()` 直接捕获[九项状态](#projectdeparturecheckpoint)，无需生成 [GUI 快照](../../apps/radishflow-studio/src/studio_gui_host/core.rs)。放弃输入、离开和[保存预览](../../apps/radishflow-studio/src/document_lifecycle_driver.rs)共用 `input_edit_checkpoint()`。Studio 继续持有待办、显示弹窗、核对文件并协调宿主和任务。检查点依赖呈现、设备和清单类型，留在 `rf-ui`，保持 `rf-app` 的依赖方向。

### 路径比较与文件操作

- **确认依据。** 两个不同的原生路径可显示成相同文本。`PathBuf` 比较又会忽略中间的 `./` 和重复分隔符。检查点以 `Option<OsString>` 保存原值，无需访问文件系统。即使目标摘要未变，当前工程路径变化也使旧覆盖确认失效。
- **保存目标。** [普通保存](../../apps/radishflow-studio/src/studio_gui_shell/project_save.rs)直接使用工作区的 `document_path`，未命名才进入选路。当前文件判断沿用 [paths_match](../../apps/radishflow-studio/src/studio_gui_shell/mod.rs)。另存覆盖与格式升级仍独立核对目标和兼容性。保存失败时保留工程、草稿和原保存基线。
- **布局读写。** [布局文件命名](../../crates/rf-store/src/studio_layout.rs)保留父目录与原生文件名，只移除末尾区分大小写的 `.rfproj.json`，再追加 `.rfstudio-layout.json`。[窗口、位置和视口](../../apps/radishflow-studio/src/studio_gui_layout_store.rs)读写以及[导出保护](../../apps/radishflow-studio/src/studio_gui_shell/file_target.rs)使用同一个布局路径。无法确认旧布局归属时不按显示名查找、迁移或删除，原生路径没有布局时沿用默认布局。
- **另存选路。** [选路器](../../apps/radishflow-studio/src/studio_gui_shell/project_picker.rs)只在原生路径末尾缺少完整后缀时追加 `.rfproj.json`。保留已有后缀和大小写规则，再进入现有覆盖与升级流程。
- **最近项目。** [偏好 v1](../../crates/rf-store/src/studio_preferences.rs)仍存字符串。[写入前](../../apps/radishflow-studio/src/studio_gui_preferences_store.rs)逐项核对 Unicode 可表示性，任一项失败就拒绝整次写入。[Studio](../../apps/radishflow-studio/src/studio_gui_shell/app.rs)在更新列表前识别这类路径，保留当前工程和原有偏好并提示。旧记录中合法的替换字符可能来自真实文件名，无法据此还原旧路径或删除记录。
- **首页与文件页。** [首页](../../apps/radishflow-studio/src/studio_gui_shell/home_dashboard.rs)从最近列表解析卡片目标，和[文件页](../../apps/radishflow-studio/src/studio_gui_shell/panels/runtime/mod.rs)一样，按工作区原生路径判断当前工程。同显示名的另一条合法记录可以独立打开。显示文本只供查看，不能无损填入打开框的路径也不提供「使用当前路径」。

[工作区测试](../../crates/rf-ui/src/state/project_departure.rs)区分撤销、会话、设备及保存基线变化。[离屏文件测试](../../apps/radishflow-studio/src/studio_gui_shell/tests/save_as.rs)覆盖同显示名关窗、另存和普通保存。[退出等待测试](../../apps/radishflow-studio/src/studio_gui_shell/tests/project_close.rs)核对回收期间出现新草稿时保留窗口。见[第三批验证](../devlogs/2026-12/2026-W51.md#2026-12-15-工程离开检查与原生保存路径)。

## 文档命令历史迁移评审

[rf-app](../../crates/rf-app/src/command_history.rs) 已接管 `CommandHistoryEntry<C>` 和 `CommandHistory<C>`，仅对命令载荷使用类型参数。[rf-ui](../../crates/rf-ui/src/commands.rs) 以原名导出绑定 `DocumentCommand` 的类型别名。命令使用 `rf-types` 的对象标识，`MoveUnit` 还携带 `CanvasPoint`。这些类型留在调用层，`rf-app` 仍只直接依赖 `rf-model`。

| 边界 | 当前实现和回归条件 |
| --- | --- |
| 历史条目与游标 | 条目保留修订、命令和可选的前后 `Flowsheet` 快照。游标指向下一条可重做命令，记录新命令先截断可重做分支。默认空历史无需 `C: Default`。预览不移游标，`step_undo` / `step_redo` 移动并借用条目。返回独立副本的 `undo` / `redo` 才要求 `C: Clone`。容器不校验或回放快照 |
| 正式命令与检查器提交 | 两条路径共用 [rf-app 文档提交](#文档提交边界)。工作区管理对象身份、草稿、画布失效与求解状态。保存不清历史，成功重开才替换工作区 |
| 撤销与重做 | [输入放弃](../../crates/rf-ui/src/state/input_discard.rs)和 [Studio 确认](../../apps/radishflow-studio/src/confirmed_input_action.rs)继续保护草稿。工作区先拦截待提交数值，`rf-app` [回放目标快照](#文档历史回放)，成功后工作区修正选中与焦点。数值待提交、缺目标快照或检查点不匹配时保持原工程。见[同代次保护](#放弃确认需要识别会话和分支) |
| 独立历史 | 显示单位、设备和字段编辑保留各自历史。普通计划单独回放，PR76 热负荷计划与文档共用操作顺序。画布临时交互、任务、工程文件、CLI 协议和保存基线均不随历史容器迁移 |

[外部调用回归](../../crates/rf-ui/tests/command_history.rs)覆盖原名构造、字段解构、空历史、只读预览、游标和分叉。缺少目标快照时，文档、保存状态和待接收运行不变，原回执仍可接收。[容器回归](../../crates/rf-app/tests/command_history.rs)覆盖不可克隆的载荷、返回副本及多次撤销后分叉。见[迁移前后验证](../devlogs/2026-12/2026-W51.md#2026-12-15-文档命令历史迁移)。

### 文档历史回放

[Studio 分派](../../apps/radishflow-studio/src/document_history_driver.rs)沿用 [`AppState::undo_document_command` 与 `redo_document_command`](../../crates/rf-ui/src/state.rs)。工作区先拦截待提交的数值输入。PR76 先核对[联合历史](../../crates/rf-ui/src/state/pr76_edit.rs)，仅改热负荷的条目只回放计划并移动命令游标。需要回放文档时才将历史、方向与时间交给 [`FlowsheetDocument::replay_command`](../../crates/rf-app/src/command_history.rs)。`rf-ui` 以原名重导出 `DocumentHistoryDirection`。

| 情形 | `rf-app` 的结果 | 工作区行为 |
| --- | --- | --- |
| 该方向无条目 | `Ok(None)` | 不改变文档、游标、草稿或待接收运行 |
| 缺目标快照 | `MissingHistorySnapshot::Before` 或 `After` 携带原条目修订 | 保留 `InvalidInput` 及原文，状态不变，原回执仍可接收 |
| 成功 | 撤销只复制 `before`，重做只复制 `after`。替换流程、推进一次修订、更新编辑时间后移动游标。会话使旧运行资格失效。返回 `ReplayedCommand`，借用历史中的命令并给出文档新修订 | 为原返回类型复制一次命令，使画布交互失效，通知求解会话，清理失去目标的选中与焦点，刷新草稿和运行面板 |

回放无需 `C: Clone`，不改历史条目和保存基线。正式提交才截断重做分支。[确认放弃输入](../../crates/rf-ui/src/state/input_discard.rs)在 `AppState` 副本上执行，事务成功且修订变化时才替换原值。见[文档回归](../../crates/rf-app/tests/document.rs)及[复制次数与跨层对照](../devlogs/2026-12/2026-W51.md#2026-12-16-无界面文档历史回放)。

### 文档提交边界

[FlowsheetDocument::commit_command](../../crates/rf-app/src/lib.rs) 接收当前文档的 `&mut CommandHistory<C>`、命令、准备好的新流程和变更时间。调用方先完成检查。每次调用都会推进一次修订并更新编辑时间。原流程移入 `before`，新流程成为文档并独立复制一次作为 `after`。命令按值移入条目，无需 `C: Clone`。记录新条目时截断可重做分支。`replay_command` 内部用 `replace_flowsheet`，共用修订更新逻辑，不追加条目。

[WorkspaceState](../../crates/rf-ui/src/state.rs) 用 [`DocumentSessionMut`](../../crates/rf-app/src/document_session.rs) 在一次操作中独占借用当前文档、命令历史和 `FlowRunAcceptance`。`commit` 记录正式命令，`commit_input` 先跳过相同输入，`replay` 按方向回放历史。仅推进文档修订的操作才更新正式输入身份、清除待接收运行。工作区随后使画布交互失效并通知求解会话。见[会话回归](../../crates/rf-app/tests/document_session.rs)。

- `commit_document_change` 先分配[对象身份](../../crates/rf-ui/src/state/object_identities.rs)并保留修改前后的单元与流股 ID。身份冲突时不提交。成功后只保留数值编辑并刷新。
- [输入事务](../../crates/rf-ui/src/state/input_commands.rs)调用 `commit_input`。候选流程未变时保留修订、重做分支与待接收运行，有变更才刷新数值编辑。[检查器](../../crates/rf-ui/src/state/stream_inspector.rs)删除已有组成项时直接记录命令并处理所属草稿。

见[文档测试](../../crates/rf-app/tests/document.rs)、[工作区提交回归](../../crates/rf-ui/tests/document_commit.rs)和[迁移前后测量](../devlogs/2026-12/2026-W51.md#2026-12-15-文档提交与历史记录)。

## 下一批应用层迁移评审

2026-12-16 已完成输入确认保护、纯 CLI 构建和[共享文档事务](#文档提交边界)。工作区仍持有唯一的可写工程，CLI 和桌面复用同一套规则。

### 放弃确认需要识别会话和分支

[不同工作区与事务副本](../devlogs/2026-12/2026-W51.md#2026-12-16-下一批应用层迁移评审)可有相同文档 ID、修订和字段代次。[rf-app](../../crates/rf-app/src/input_version.rs) 提供两种进程内版本。

- `DocumentInputVersion` 同时比较会话、文档 ID、正式输入身份和修订。[运行资格](../../crates/rf-app/src/flow_run.rs)的 `same_input` 使用同一规则。仅撤销运行接收资格不会使编辑确认失效。
- `NumericEditVersion` 保存字段代次及独立身份。开始编辑或[推进代次](../../crates/rf-ui/src/state/numeric_edit/transaction.rs)时产生新身份。未改动的副本沿用原版。两个副本分别编辑，即使文本和代次相同也须重新确认。撤销回相同文本不能恢复旧确认。控件事件仍以本地代次寻址。

[放弃确认](../../crates/rf-ui/src/state/input_discard.rs)、离开检查和保存预览使用 `WorkspaceState::input_edit_checkpoint()`。`InputEditCheckpoint::capture` 只供独立快照比较，缺少会话身份，不能匹配工作区或授权放弃。[批量流量预检](../../crates/rf-ui/src/state/numeric_edit/feed_molar_flow_batch.rs)只核对正式输入、所选变量的范围、顺序与对应编辑版本。

工作区负责解析字段、放弃范围和失败回滚。[Studio 确认](../../apps/radishflow-studio/src/confirmed_input_action.rs)另验删除目标与修复依据。[保存预览](../../apps/radishflow-studio/src/document_lifecycle_driver/object_identities.rs)在写盘前拒绝另一分支的同代次数值编辑。离开检查另验计划、设备、呈现、清单和保存基线。

### CLI 独立构建与共享会话

[包配置](../../apps/radishflow-studio/Cargo.toml)默认启用 `desktop`。[入口](../../apps/radishflow-studio/src/main.rs)在关闭该特性时只编译无界面分派。普通和 macOS 专属的 `eframe`、原生选路与窗口依赖均由该特性控制。二进制名、显式 `--headless`、版本和退出码见[构建与启动](../reference/headless-cli.md#构建与启动)。

[装载器](../../apps/radishflow-studio/src/document_lifecycle_driver.rs)共用 `app_state_from_stored`，旧协议限制和整份只读判断留在原入口。[双进料回归](../../apps/radishflow-studio/tests/headless_cli/shared_flow_execution/dual_feed.rs)在 v2 工程中修改 A 流量、撤销、重做，再从原文件重开。新会话恢复保存值和空历史，拒绝旧确认和回执。CLI v4 冷查、执行、再冷查及目录字节检查仍独立执行。

### 求解会话迁移的对照场景

迁移时沿用[双进料清单](#双进料重开回归清单)，分别检查任务是否完成、回执是否被本会话接收、结果是否仍可用。对照 [AF5a](../topics/results-review-diagnostics.md#af5a-结果资格与来源查询2026-10-24) 的只读查询，不增加协议字段。

- **成功后重开。** 在旧任务完成与回执接收之间重开同一文件。旧任务可显示成功，新会话须拒绝旧回执。只读查询仍为 `Missing`，不能根据相同修订或相同数值恢复旧结果。
- **接收后再编辑。** 在已有快照的会话中提交不同的 A 进料流量。核对 `Stale` 的失效原因和原运行来源，旧数值不得进入当前结果。连续查询不能启动计算、改变历史或覆盖原始诊断。
- **跨入口对照。** 对同一正式输入分别运行 Studio 与 CLI v4，比对实际计划与物性包指纹、结果或失败定位。运行身份各自独立，另一次 CLI 冷查仍为 `missing`。历史审阅与[持久化证据比较](../topics/engineering-basis-and-cases.md#工程变更影响与证据复核)留在各自专题。

## 流股校验与求解会话

[流股输入](../../crates/rf-app/src/stream_input.rs)分两步校验。单字段先检查名称、组分 ID 和 SI 数值。温压须为正，总摩尔流量允许为零，摩尔分数须在闭区间 [0, 1] 内。写组成前再检查替换后的整组分数。编辑中允许未归一，至少有一项为正。替换时排除该组分的旧值，失败不改变流股。

[工作区命令](../../crates/rf-ui/src/state/input_commands.rs)将检查器字段和变量写入映射到同一规则。流股预览只借用目标流股。正式写入前复核编辑版本和字段基线，再在独立候选流程上应用本次提交的全部命令。任一失败都不更新文档、历史或接收资格。检查器「应用全部」仍只提交有效项，VB2 要求整批通过。文本、单位换算、输入法和冲突提示留在界面。见[业务规则回归](../../crates/rf-app/tests/stream_input.rs)与[工作区事务回归](../../crates/rf-ui/tests/document_commit.rs)。

[求解会话](../../crates/rf-app/src/solve_session.rs)管理 Active / Hold、待运行原因、修订、状态、快照 ID 与诊断摘要。[界面适配](../../crates/rf-ui/src/run.rs)通过 `SolveSnapshotMetadata` 提供已接收结果的 ID、修订、状态及摘要。工作区保留完整快照和面板，按[流程结果资格查询](#流程结果资格查询)读取来源及摘要。应用层只直接依赖 `rf-model`。

| 事件 | 会话变化 |
| --- | --- |
| 正式输入变更或计划变更 | 转为 Dirty，撤下当前引用及摘要。工作区仍可审阅旧快照 |
| 接收结果 | 记录快照元数据。无快照失败时保留失败摘要并转 Hold |
| 仅撤销运行接收资格 | 迟到回执不得发布，保留已有结果 |
| 清空结果 | 保留模式与文档修订，回到 Idle / SnapshotMissing。工作区清空历史和失败信息，面板撤下旧诊断。清空操作本身不发起计算 |

见[状态转换回归](../../crates/rf-app/tests/solve_session.rs)。调度与取消仍由宿主负责，拒收旧回执的条件见[运行接收](#第二批实施边界)。

## 单元规格与继承值校验

[单元输入](../../crates/rf-app/src/unit_input.rs)以 `NumericInputBaseline` 区分指定值、继承流股及数值、编辑默认值和缺值。数值相同但来源不同仍是不同基线。温压先看单元指定值，再看首个物料出口绑定的流股，最后才用编辑默认值。首个物料出口未绑定时不会跳到第二个。分流比例没有继承来源，缺值时保持空白。

[内置适配](../../crates/rf-ui/src/state/unit_inputs.rs)通过 `UnitInputRules` 提供编辑默认值并调用[规格规则](../../crates/rf-unitops/src/specifications.rs)。入口压力上限采用[文档压力来源](../../crates/rf-flowsheet/src/pressure_context.rs)。[Studio](../../apps/radishflow-studio/src/studio_gui_host/core/unit_properties.rs)、变量表与参数动作共用字段清单。上游指定压力优先于模板。入口依据不全时无上限读数，局部有效不代表可求解。

预览只借用流程，提交前重新校验候选。温压写入同步所有已绑定且存在的物料出口模板。分流比例只更新参数。指定值和模板均未变化时保留历史与待接收运行。继承值或默认值转指定值时记录一次正式变更。[对象模型](../../crates/rf-model/src/lib.rs)复用既有单元和流股 ID，按声明顺序枚举物料出口。应用层仍只直接依赖 `rf-model`。

回归覆盖[无界面校验与采用](../../crates/rf-app/tests/unit_input.rs)、[同值换源与分流比例](../../crates/rf-ui/src/state/numeric_edit/tests.rs)、[出口模板及历史回放](../../crates/rf-ui/src/tests/unit_pressure_drafts.rs)和[七类内置单元写入](../../crates/rf-ui/src/tests/variable_commands.rs)。

## 流程结果资格查询

[运行来源](../../crates/rf-app/src/flow_origin.rs)从提交时的输入与计划取得身份，保留本次执行证据。[只读查询](../../crates/rf-app/src/result_query.rs)借用工作区历史和失败摘要，按[无界面资格判定](../reference/solve-snapshot-results.md#无界面资格判定)决定可以返回哪些内容。工作区仍负责检查具体求解方法，保管类型化结果及失败详情。历史审阅、设备与独立物料任务保持各自的身份边界。

## 接下来的事项

[无回路编辑第四阶段](studio-pr76-editing.md#自动计算与失效)已用合成工程核对预检、自动计算、暂停恢复、旧结果失效和错误定位。[第五阶段](../topics/studio-main-workflow.md#新建工程与-cli-v17-对照)已验新会话恢复绑定和布局、显式复算及 CLI v17 对照。仅改变计划时，工程文件摘要可在文档修订不变的情况下改变。

2026-12-20 [顺序 1 评审](../devlogs/2026-12/2026-W51.md#2026-12-20-顺序-1-收口评审与-pr76-参数校验首片)达到本阶段出口。`rf-app` 仅直接依赖 `rf-model`，纯 CLI 构建与跨入口回归通过。

- 正式输入、温压同步、求解状态及[动作守卫](../reference/solve-snapshot-results.md#结果动作重验)共用文档身份和结果资格；旧回执不得改变当前会话。
- [对象与端口枚举](../../crates/rf-app/src/flow_objects.rs)、[流股](../../crates/rf-app/src/stream_query.rs)及[单元](../../crates/rf-app/src/unit_input.rs)读取、[规格检查](../../crates/rf-app/src/specification_check.rs)和[稳定引用](../topics/variable-browser/stable-references.md#应用层与宿主的分工)已共用校验。创建身份的分配与保存留在工作区。
- [双进料重开](#双进料重开回归清单)、停供、同修订分支、计划代次及[交错撤销](../topics/variable-browser/stable-references.md#输入与计划交错撤销)已按对应离屏与 CLI 范围核对。

`FlowPlanState` 依赖求解器配置，离开检查点依赖呈现与设备状态，均暂留 `rf-ui`。结合下列桌面路径评审归属。

### 同一工程的运行职责

[软件主线第一步](../radishflow-mvp-roadmap.md#软件主线的开发顺序)已用[四组分无回路工程](../../examples/automation/pr76-v17-synthetic/acyclic.rfproj.json)完成入口审计和[无窗口对照](../devlogs/2026-12/2026-W52.md#2026-12-23-共享运行审计与工作台讨论)。CLI v17 与 Studio 只读会话已共用 PR76 执行代码。egui 在独立只读页选包和运行。

无回路编辑工作区持有正式文档和 `FlowPlanConfiguration::Pr76`，可在未选包时保存。[组分编辑](../../apps/radishflow-studio/src/flow_actions/pr76_basis.rs)将包 ID 和组分作为一次文档提交。宿主持有[本地校验任务与确认状态](../../apps/radishflow-studio/src/studio_gui_shell/pr76_basis.rs)，换工程丢弃旧任务的接收权。相同包 ID 仅换内容时，重新确认不改变文档修订。编辑不创建只读运行会话，旧执行路径拒绝用演示物性计算 PR76。宿主以设备 ID 保存进料和加热器草稿，离开前复核。正式规格由 `rf-ui` 按[统一的文档命令顺序](studio-pr76-editing.md#命令与事务)提交和回放。负荷只改计划时也更新计划代次，旧确认和回执随之失效。[自动计算](studio-pr76-editing.md#自动计算与失效)使用独立的运行接收凭据。同一确认期间复核不换绑定，解绑后即使再选同一包也换代次。取消和换工程先撤销接收权，工作线程退出前保留任务占用。

#### 入口和结果归属

| 位置 | 现行行为 | 共享运行要保留的边界 |
| --- | --- | --- |
| [CLI v17](../../apps/radishflow-studio/src/headless/v17.rs) | `load_pr76_project` 按 `FlowPlanSupport::Pr76` 读 v4。执行前核对文档 ID 和工程原始字节 SHA-256。每次按请求重读清单和数据，工程文件未固定包指纹 | 工程修订与物性包身份分开核对。CLI 保留路径解析、请求校验、退出码和 JSON，只读磁盘。不同请求不共享计算结果 |
| [工作区打开](../../apps/radishflow-studio/src/document_lifecycle_driver/pr76_edit.rs) | `open_studio_project_for_editing` 返回编辑用工程和对应原文字节摘要。与 `read_studio_project_for_editing` 一样，在原只读判断后用同一份 v4 原文检查计划、单元和往返一致性，支持无回路 Feed、Heater、Valve 与 Flash Drum | 仅可无损回写才进入编辑。重开不自动计算，回流和未知能力继续只读。保存准备另查目标方法与文件指纹 |
| [只读复算与旧入口](../../apps/radishflow-studio/src/document_lifecycle_driver.rs) | `read_studio_project_for_review` 声明 `MixedSerialRecycle`。[存储层](../../crates/rf-store/src/project_v4/mod.rs)发现不支持 `radishflow.pr76-steady-state / 1`，返回原文与只读原因 | 保留旧消费者的只读保护。即使显式允许读取 PR76，旧桌面的[计划转换](../../apps/radishflow-studio/src/flow_plan_actions.rs)仍以 `studio.flow_plan.pr76_unsupported_in_legacy_ui` 拒绝。单独提高读取能力无法运行 |
| 计划与物性 | [Studio 共享入口](../../apps/radishflow-studio/src/solver_bridge/pr76.rs)将无回路或单撕裂回流计划转换为 `Pr76FlowPlan`。用[本地上下文](../../crates/rf-property-package/src/pr76.rs)检查焓模型，调用[受控执行](../../crates/rf-solver/src/pr76_execution.rs) | 执行只用冻结输入，返回求解结果或带原始诊断的失败。宿主负责文件、进度和取消。CLI 使用 `UncontrolledSolve` |
| 原桌面接收 | [后台运行](../../apps/radishflow-studio/src/workspace_run_owner/mod.rs)检查执行资格、待运行 ID 和授权。求解桥接先接收回执再核对冻结计划与结果类型。[旧路径回归](../../apps/radishflow-studio/src/solver_bridge/execution_tests.rs)覆盖重开、重复接收与过期成功或失败 | 旧[求解桥接](../../apps/radishflow-studio/src/solver_bridge/execution.rs)仍接收 `LocalThermoContext`。只读会话不改写工作区、历史或草稿 |

#### 只读会话与结果有效期

[Pr76ReviewSession](../../apps/radishflow-studio/src/pr76_review.rs) 由桌面宿主持有。接口不启动线程、不监听文件，也不写工程或保存结果。

1. `open` 从只读对象保留的 v4 原文按 `FlowPlanSupport::Pr76` 重新解析。未知必需能力或非 PR76 计划均拒绝。会话固定文档、原文摘要和计划，打开不计算。换工程或读取新修订须新建会话。
2. `prepare` 先撤销旧任务并清除结果，再读指定清单和载荷。只接受 `LocalBundled` 和普通文件，校验失败也不恢复旧结果。宿主可将返回的任务交给工作线程，用 `run_id` 识别进度，调用 `execute` 后交回一次性回执。
3. `cancel` 仅撤销目标运行的接收资格，求解器在检查点协作停止。换包、清除选择和关闭会话也通知工作线程停止。`accept` 先用 [`rf-app`](../../crates/rf-app/src/flow_run.rs) 排除过期回执，再重读当前包并核对描述和规范化载荷指纹。只有当前运行能发布结果或失败诊断。
4. `result` 在包到期时隐藏结果，读取时不访问磁盘。宿主收到外部文件变更通知时调用 `revalidate_package`，包变化或无法验证时清除绑定和结果。相同路径、ID 和版本不能替代内容校验。

[egui 宿主](../../apps/radishflow-studio/src/studio_gui_shell/project_read_only/pr76.rs)将会话与路径输入保存在只读页。准备、接收和复核会同步读取包，数值计算在工作线程执行，进度只保留最近一次检查点。同一帧先处理取消、改路径或关闭，再接收已结束的任务。切换页面后，线程句柄留在 `ReadyAppState`，由[后台轮询](../../apps/radishflow-studio/src/studio_gui_shell/background_run.rs)回收。回收前继续判忙，原工程的自动运行保持分离。退出沿用既有等待逻辑。包文件在窗口重新获得焦点或手动复核时检查，不持续监听。工程绑定打开时的快照，查看磁盘上的新修订需要重开。

#### 同一工程的回归基线

[随附样例测试](../../apps/radishflow-studio/tests/headless_cli/v17/quaternary/examples.rs)只改临时副本。每次命令前后比较目录和文件字节。组分按 ID 对齐，工程和包的组分顺序不同。

| 输入 | 查询与执行对照 |
| --- | --- |
| 完整合成包 | 核对修订 1、方法、包 ID、版本、规范化数据指纹和 35 000 W 热负荷。核对五股物流、两相出口、逐组分与能量收支。另起查询仍为 `not_run` |
| 同路径改为修订 2、40 000 W | 旧请求在工程阶段返回 `project_conflict`，无步骤与查询。重新查询后用新文件摘要执行，包保持不变，按新热负荷独立复算收支 |
| 先成功，再原位去掉一对交互参数并重建清单 | 查询在请求阶段退出 2。执行在步骤阶段退出 4，均为 `run_start_failed` / `invalid_data`。步骤无结果，流程查询为 `not_run`。两组分 ID 只在消息中可见。原位补回后指纹和查询恢复，重新执行才收敛。[六对逐项与篡改对照](../../apps/radishflow-studio/tests/headless_cli/v17/quaternary.rs)另验未更新清单时的 `integrity_mismatch` |
| 单个组分缺理想气体焓数据 | 包可查询，保留 TP 能力，缺少焓与 PH 能力。执行在求解前返回 `property_package.pr76.missing_enthalpy_model`。步骤与流程查询都保留带包指纹的 `failed` 结果，无流股。另有[二元回流对照](../../apps/radishflow-studio/tests/headless_cli/v17.rs) |

[只读会话回归](../../apps/radishflow-studio/tests/headless_cli/v17/quaternary/review.rs)对照两档热负荷和回流的流股、相组成与设备能量衡算，验证同路径换包、取消、重开及迟到的成功和失败回执。只读页操作与待验范围见[桌面验收](../topics/studio-main-workflow.md#同一工程的桌面验收)。界面直接使用结构化结果，不解析 CLI JSON 或从错误文案推断对象，不回退演示模型。
