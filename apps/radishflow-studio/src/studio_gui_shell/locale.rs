use std::borrow::Cow;

mod numeric;
mod units;
pub(super) use units::UnitSettingsText;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum StudioShellLocale {
    En,
    #[default]
    ZhCn,
}

pub(super) fn tr<'a>(locale: StudioShellLocale, zh: &'a str, en: &'a str) -> &'a str {
    if locale == StudioShellLocale::ZhCn {
        zh
    } else {
        en
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ShellText {
    NewLogicalWindow,
    NoActiveLogicalWindow,
    LogicalWindows,
    HideCommandPalette,
    CommandPalette,
    English,
    Chinese,
    File,
    Tools,
    Settings,
    ViewOptions,
    Home,
    Property,
    Flowsheet,
    OpenExample,
    NewBlankProject,
    OpenProjectFromDisk,
    InspectObject,
    ShowCommands,
    HideCommands,
    Commands,
    Language,
    DropPreview,
    Cancel,
    NoPanelsInRegion,
    PanelIsCollapsed,
    Run,
    FlowsheetRun,
    NoSolveSnapshot,
    Snapshot,
    LatestLog,
    PlatformNotice,
    Platform,
    Workspace,
    Unsaved,
    ProjectPath,
    SaveProject,
    SaveProjectAs,
    OpenProject,
    BrowseProject,
    UseCurrentPath,
    ContinueOpenProject,
    CancelOpenProject,
    ContinueNewBlankProject,
    CancelNewBlankProject,
    SaveAndCloseProject,
    DiscardAndCloseProject,
    CancelCloseProject,
    ConfirmSaveAsOverwrite,
    RetrySaveAs,
    CancelSaveAsOverwrite,
    RecentProjects,
    NoRecentProjects,
    ExampleProjects,
    Results,
    FlowsheetResults,
    ResolveFlowPlanDraft,
    CopySnapshot,
    ExportSnapshot,
    ResultInspector,
    SelectStream,
    SelectUnit,
    NoUnitResults,
    StaleUnitSelection,
    ResultUnitView,
    CompareWith,
    StreamComparison,
    NoComparison,
    BaseStream,
    ComparedStream,
    Delta,
    RelatedSolveSteps,
    RelatedDiagnostics,
    DiagnosticTargets,
    NoRelatedSteps,
    NoRelatedDiagnostics,
    StaleStreamSelection,
    ActiveInspectorTarget,
    NoActiveInspectorTarget,
    InspectorProperties,
    InspectorFieldApply,
    InspectorFieldApplyAll,
    InspectorFieldDiscard,
    InspectorFieldDiscardAll,
    InspectorNormalizeComposition,
    InspectorRemoveCompositionComponent,
    InspectorCompositionSummary,
    InspectorCompositionSum,
    InspectorNormalizedPreview,
    InspectorPorts,
    InspectorPortName,
    InspectorPortDirection,
    InspectorPortKind,
    InspectorPortStream,
    InspectorLatestResult,
    InspectorConsumedStreams,
    InspectorProducedStreams,
    LastRunFailed,
    SuggestedRecovery,
    NoStreamResults,
    NoVisibleSolveResults,
    StreamSummary,
    BubbleDewWindow,
    OverallComposition,
    PhaseResults,
    NoComposition,
    NoPhases,
    Component,
    MoleFraction,
    Phase,
    Fraction,
    Enthalpy,
    SolveSteps,
    NoSteps,
    Diagnostics,
    NoDiagnostics,
    Entitlement,
    AllowedPackages,
    CachedManifests,
    User,
    Authority,
    LastSynced,
    OfflineLeaseExpires,
    Scheduler,
    RuntimeLog,
    NoRuntimeLog,
    GuiActivity,
    NoGuiActivity,
    Menu,
    Toolbar,
    CommandPaletteTitle,
    NoMatchingCommands,
    Project,
    Palette,
    Inspector,
    Messages,
    ResultsTable,
    PropertyPackage,
    Streams,
    Units,
    Suggestions,
    FitToContent,
    FitToContentDetail,
    Focus,
    NoneValue,
    CanvasToolPrompt,
    CanvasPlacePrompt,
    CanvasEditPrompt,
    CanvasResult,
    UnitsSi,
    SolverSequentialModular,
    FlowsheetMode,
}

impl StudioShellLocale {
    pub(super) fn inspector_component_add<'a>(
        self,
        component: &'a radishflow_studio::StudioGuiWindowInspectorCompositionComponentActionModel,
    ) -> (Cow<'a, str>, Cow<'a, str>) {
        match self {
            Self::ZhCn => (
                format!("添加 {}", component.component_name).into(),
                format!(
                    "将 {} 添加到本股组成。首个组分的初始摩尔分数为 1，后续新增组分为 0。",
                    component.component_id
                )
                .into(),
            ),
            Self::En => (
                Cow::Borrowed(&component.action.label),
                Cow::Borrowed(&component.action.hover_text),
            ),
        }
    }

    pub(super) fn inspector_field_label(self, label: &str) -> &str {
        let label = label.rsplit_once(" (").map_or(label, |(name, _)| name);
        if self == Self::En {
            return label;
        }
        match label {
            "Name" => "名称",
            "Source temperature" => "源温度",
            "Source pressure" => "源压力",
            "Outlet temperature" => "出口温度",
            "Outlet pressure" => "出口压力",
            "Flash temperature" => "闪蒸温度",
            "Flash pressure" => "闪蒸压力",
            "Outlet A split fraction" => "出口 A 分流比",
            "Temperature" => "温度",
            "Pressure" => "压力",
            "Molar flow" => "总摩尔流量",
            _ => label,
        }
    }

    pub(super) fn text(self, key: ShellText) -> &'static str {
        match self {
            StudioShellLocale::En => key.en(),
            StudioShellLocale::ZhCn => key.zh_cn(),
        }
    }

    pub(super) fn runtime_label<'a>(self, label: &'a str) -> Cow<'a, str> {
        if !matches!(self, StudioShellLocale::ZhCn) {
            return Cow::Borrowed(label);
        }

        match label {
            "Check this stream’s components and mole fractions against the selected property package." => {
                Cow::Borrowed("检查该流股的组分与摩尔分数，确认组成与所选物性包一致。")
            }
            "Inspect stream composition" => Cow::Borrowed("检查流股组成"),
            "Run preparing" => Cow::Borrowed("准备运行"),
            "Already running" => Cow::Borrowed("该任务正在运行"),
            "Calculation busy" => Cow::Borrowed("计算名额被占用"),
            "Application closing" => Cow::Borrowed("正在退出"),
            "Authorization expired" => Cow::Borrowed("运行授权已过期"),
            "Authorization changed" => Cow::Borrowed("运行授权已变化"),
            "The calculation was submitted. Results will be available after it finishes." => {
                Cow::Borrowed("已提交计算，完成后才会更新结果。")
            }
            "This task is already running. View its activity or cancel that task." => {
                Cow::Borrowed("该任务已在运行，可查看进度或取消本次运行。")
            }
            "Another task is still running. This request was not queued." => {
                Cow::Borrowed("另一任务仍占用计算名额，本次请求未排队。")
            }
            "New calculations are disabled while waiting for the current task to finish." => {
                Cow::Borrowed("正在等待当前任务结束，暂不接受新计算。")
            }
            "Refresh the offline authorization before starting a calculation." => {
                Cow::Borrowed("请刷新离线运行授权后再开始计算。")
            }
            "The current authorization does not permit this calculation." => {
                Cow::Borrowed("当前授权不允许执行本次计算。")
            }
            "Active" => Cow::Borrowed("活动"),
            "Idle" => Cow::Borrowed("空闲"),
            "Flowsheet Context" => Cow::Borrowed("流程图工具栏"),
            "Property Context" => Cow::Borrowed("物性工具栏"),
            "Run Context" => Cow::Borrowed("运行工具栏"),
            "Result Context" => Cow::Borrowed("结果工具栏"),
            "Module Settings" => Cow::Borrowed("模块设置"),
            "Module Results" => Cow::Borrowed("模块结果"),
            "Results Table" => Cow::Borrowed("结果表"),
            "Status Summary" => Cow::Borrowed("状态汇总"),
            "Property" => Cow::Borrowed("物性"),
            "Flowsheet" => Cow::Borrowed("流程图"),
            "Package" => Cow::Borrowed("物性包"),
            "Components" => Cow::Borrowed("组分"),
            "Modeling" => Cow::Borrowed("建模"),
            "Control" => Cow::Borrowed("控制"),
            "Recovery" => Cow::Borrowed("恢复"),
            "Monitor" => Cow::Borrowed("监控"),
            "Focus" => Cow::Borrowed("聚焦"),
            "Case" => Cow::Borrowed("案例"),
            "Run" => Cow::Borrowed("运行"),
            "Mode" => Cow::Borrowed("模式"),
            "Pending" => Cow::Borrowed("待处理"),
            "Review" => Cow::Borrowed("审阅"),
            "Snapshot" => Cow::Borrowed("快照"),
            "Convergence" => Cow::Borrowed("收敛"),
            "Steps" => Cow::Borrowed("步骤"),
            "Equations" => Cow::Borrowed("方程"),
            "Material equations" => Cow::Borrowed("物料方程"),
            "Candidate adopted; explicit run required" => Cow::Borrowed("已采纳候选，请显式运行"),
            "Flow plan is not ready" => Cow::Borrowed("运行计划尚未就绪"),
            "Blocks" => Cow::Borrowed("依赖块"),
            "Dependency blocks" => Cow::Borrowed("依赖分块"),
            "Run plan changed" => Cow::Borrowed("运行计划已改变"),
            "Diagnostics" => Cow::Borrowed("诊断"),
            "Streams" => Cow::Borrowed("流股"),
            "Units" => Cow::Borrowed("单元"),
            "Stale Snapshot" => Cow::Borrowed("旧快照"),
            "Saved" => Cow::Borrowed("已保存"),
            "Modified" => Cow::Borrowed("已修改"),
            "Unselected" => Cow::Borrowed("未选择"),
            "Selected" => Cow::Borrowed("已选择"),
            "Ready" => Cow::Borrowed("就绪"),
            "Incomplete" => Cow::Borrowed("未完成"),
            "Parameters" => Cow::Borrowed("参数"),
            "Parameter Summary" => Cow::Borrowed("参数摘要"),
            "Fields" => Cow::Borrowed("字段"),
            "Drafts" => Cow::Borrowed("草稿"),
            "Issues" => Cow::Borrowed("问题"),
            "Notices" => Cow::Borrowed("提示"),
            "Commit ready" => Cow::Borrowed("可提交"),
            "Analysis" => Cow::Borrowed("分析"),
            "Sources" => Cow::Borrowed("来源"),
            "None" => Cow::Borrowed("无"),
            "Stale" => Cow::Borrowed("已过期"),
            "Missing file" => Cow::Borrowed("文件缺失"),
            "Sequential steps" => Cow::Borrowed("顺序步骤"),
            "N/A" => Cow::Borrowed("无"),
            "Authenticated" => Cow::Borrowed("已认证"),
            "Unauthenticated" => Cow::Borrowed("未认证"),
            "Active entitlement" => Cow::Borrowed("授权有效"),
            "Hold" => Cow::Borrowed("暂停"),
            "Runnable" => Cow::Borrowed("可运行"),
            "Dirty" => Cow::Borrowed("待更新"),
            "SnapshotMissing" => Cow::Borrowed("缺少快照"),
            "Converged" => Cow::Borrowed("已收敛"),
            "Solving" => Cow::Borrowed("求解中"),
            "Checking" => Cow::Borrowed("检查中"),
            "Under-specified" => Cow::Borrowed("欠规格"),
            "Over-specified" => Cow::Borrowed("过规格"),
            "Unconverged" => Cow::Borrowed("未收敛"),
            "Error" => Cow::Borrowed("错误"),
            "Info" => Cow::Borrowed("信息"),
            "Warning" => Cow::Borrowed("警告"),
            "Text" => Cow::Borrowed("文本"),
            "Number" => Cow::Borrowed("数值"),
            "Choice" => Cow::Borrowed("选项"),
            "Synced" => Cow::Borrowed("已同步"),
            "Draft" => Cow::Borrowed("草稿"),
            "Unnormalized" => Cow::Borrowed("未归一化"),
            "Valid" => Cow::Borrowed("有效"),
            "Invalid" => Cow::Borrowed("无效"),
            "Unit" => Cow::Borrowed("单元"),
            "Stream" => Cow::Borrowed("流股"),
            "All" => Cow::Borrowed("全部"),
            "Attention" => Cow::Borrowed("需关注"),
            "Focused" => Cow::Borrowed("已聚焦"),
            "Suggestion" => Cow::Borrowed("建议"),
            "Suggestions" => Cow::Borrowed("建议"),
            "Preview recommendation" => Cow::Borrowed("预览推荐"),
            "Ignore this revision" => Cow::Borrowed("本修订忽略"),
            "Connect stream" => Cow::Borrowed("连接流股"),
            "Create stream" => Cow::Borrowed("创建流股"),
            "Apply suggestion" => Cow::Borrowed("应用建议"),
            "Apply the focused canvas suggestion" => Cow::Borrowed("应用当前聚焦的画布建议"),
            "Run Log" => Cow::Borrowed("运行日志"),
            "Execution trace" => Cow::Borrowed("计算过程"),
            "Place unit" => Cow::Borrowed("放置单元"),
            "Place" => Cow::Borrowed("放置"),
            "Move" => Cow::Borrowed("移动"),
            "Source" => Cow::Borrowed("源"),
            "Target" => Cow::Borrowed("目标"),
            "Help" => Cow::Borrowed("帮助"),
            "Available" => Cow::Borrowed("可用"),
            "Current" => Cow::Borrowed("当前"),
            "Built-in" => Cow::Borrowed("内置"),
            "Binary Hydrocarbon Lite" => Cow::Borrowed("二元烃 Lite"),
            "No unit selected" => Cow::Borrowed("未选择单元"),
            "Unit detail unavailable" => Cow::Borrowed("单元详情不可用"),
            "No current result" => Cow::Borrowed("无当前结果"),
            "No unit result" => Cow::Borrowed("无单元结果"),
            "Blocked" => Cow::Borrowed("已阻断"),
            "accepted" => Cow::Borrowed("已接受"),
            "pending" => Cow::Borrowed("待处理"),
            "Planar" => Cow::Borrowed("平面"),
            "Auto" => Cow::Borrowed("自动"),
            "Manual" => Cow::Borrowed("手动"),
            "transient_grid" => Cow::Borrowed("临时网格"),
            "Canvas" => Cow::Borrowed("画布"),
            "Canvas tools" => Cow::Borrowed("画布工具"),
            "Canvas status" => Cow::Borrowed("画布状态"),
            "Canvas actions" => Cow::Borrowed("画布操作"),
            "Canvas legend" => Cow::Borrowed("画布图例"),
            "No warning/error badges" => Cow::Borrowed("无警告/错误标记"),
            "Ports" => Cow::Borrowed("端口"),
            "outlet" => Cow::Borrowed("出口"),
            "inlet" => Cow::Borrowed("入口"),
            "liquid" => Cow::Borrowed("液相"),
            "vapor" => Cow::Borrowed("气相"),
            "overall" => Cow::Borrowed("总体"),
            "feed" => Cow::Borrowed("进料"),
            "flash_drum" => Cow::Borrowed("闪蒸罐"),
            "heater" => Cow::Borrowed("加热器"),
            "cooler" => Cow::Borrowed("冷却器"),
            "valve" => Cow::Borrowed("阀门"),
            "mixer" => Cow::Borrowed("混合器"),
            "material line(s)" => Cow::Borrowed("物料线"),
            "no active focus target" => Cow::Borrowed("无活动聚焦目标"),
            "Place Feed" => Cow::Borrowed("放置进料"),
            "Place Flash Drum" => Cow::Borrowed("放置闪蒸罐"),
            "Place Heater" => Cow::Borrowed("放置加热器"),
            "Place Cooler" => Cow::Borrowed("放置冷却器"),
            "Place Valve" => Cow::Borrowed("放置阀门"),
            "Place Mixer" => Cow::Borrowed("放置混合器"),
            "Run workspace" => Cow::Borrowed("运行当前流程"),
            "Enter Flowsheet Modeling" => Cow::Borrowed("进入流程图建模"),
            "Resume workspace" => Cow::Borrowed("恢复运行"),
            "Hold workspace" => Cow::Borrowed("暂停运行"),
            "Activate workspace" => Cow::Borrowed("激活运行"),
            "Select Methane" => Cow::Borrowed("选择 Methane"),
            "Select Ethane" => Cow::Borrowed("选择 Ethane"),
            "Remove Methane" => Cow::Borrowed("移除 Methane"),
            "Remove Ethane" => Cow::Borrowed("移除 Ethane"),
            "Remove this component from stream compositions before removing it from the project." => {
                Cow::Borrowed("以下流股的组成仍引用此组分，无法移除")
            }
            "This component was defined in the project file." => {
                Cow::Borrowed("此组分由工程文件定义，只读。")
            }
            "Cancel canvas edit" => Cow::Borrowed("取消画布编辑"),
            "Accept suggestion (Tab)" => Cow::Borrowed("接受建议 (Tab)"),
            "Reject suggestion (Escape)" => Cow::Borrowed("拒绝建议 (Escape)"),
            "Next suggestion (Ctrl+Tab)" => Cow::Borrowed("下一条建议 (Ctrl+Tab)"),
            "Previous suggestion (Ctrl+Shift+Tab)" => Cow::Borrowed("上一条建议 (Ctrl+Shift+Tab)"),
            "Cancel pending edit" => Cow::Borrowed("取消待处理编辑"),
            "Focus selected object" => Cow::Borrowed("聚焦所选对象"),
            "Move left" => Cow::Borrowed("左移"),
            "Move right" => Cow::Borrowed("右移"),
            "Move up" => Cow::Borrowed("上移"),
            "Move down" => Cow::Borrowed("下移"),
            "Name cannot be blank; duplicate display names are allowed. Object ID and connections remain unchanged." => {
                Cow::Borrowed("名称不能为空白；允许重名。对象 ID 和连接保持不变。")
            }
            "Name cannot be blank." => Cow::Borrowed("名称不能为空白。"),
            "Delete unit" => Cow::Borrowed("删除单元"),
            "No connected ports" => Cow::Borrowed("未连接任何端口"),
            "Disconnect stream" => Cow::Borrowed("断开流股"),
            "Disconnect source" => Cow::Borrowed("断开源端"),
            "Disconnect sink" => Cow::Borrowed("断开目标端"),
            "Reconnect stream" => Cow::Borrowed("重连流股"),
            "Delete stream" => Cow::Borrowed("删除流股"),
            "Click empty canvas to move selected unit here" => {
                Cow::Borrowed("点击画布空白处将选中单元移动到此处")
            }
            "Property package and project components are selected; continue to flowsheet modeling." => {
                Cow::Borrowed("物性包和项目组分已选择，可以进入流程图建模。")
            }
            "Select a property package and at least one project component before entering flowsheet modeling." => {
                Cow::Borrowed("先选择物性包和至少一个项目组分，再进入流程图建模。")
            }
            "Temperature" => Cow::Borrowed("温度"),
            "Pressure" => Cow::Borrowed("压力"),
            "Molar flow" => Cow::Borrowed("摩尔流量"),
            "Molar enthalpy" => Cow::Borrowed("摩尔焓"),
            "Phase region" => Cow::Borrowed("相区"),
            "Bubble pressure" => Cow::Borrowed("泡点压力"),
            "Dew pressure" => Cow::Borrowed("露点压力"),
            "Bubble temperature" => Cow::Borrowed("泡点温度"),
            "Dew temperature" => Cow::Borrowed("露点温度"),
            "liquid_only" => Cow::Borrowed("纯液相"),
            "two_phase" => Cow::Borrowed("两相"),
            "vapor_only" => Cow::Borrowed("纯气相"),
            "Resume" => Cow::Borrowed("恢复"),
            "Activate" | "Active mode" => Cow::Borrowed("活动模式"),
            "Hold mode" => Cow::Borrowed("暂停模式"),
            _ => Cow::Borrowed(label),
        }
    }

    pub(super) fn count_label(self, count: usize, singular: &str, plural: &str) -> String {
        match self {
            StudioShellLocale::En => {
                let label = if count == 1 { singular } else { plural };
                format!("{count} {label}")
            }
            StudioShellLocale::ZhCn => match singular {
                "unit" => format!("{count} 个单元"),
                "stream" => format!("{count} 股流股"),
                "snapshot" => format!("{count} 个快照"),
                "diagnostic" => format!("{count} 条诊断"),
                "command" => format!("{count} 条命令"),
                "suggestion" => format!("{count} 条建议"),
                "attention" => format!("{count} 条关注"),
                _ => format!("{count} {plural}"),
            },
        }
    }

    pub(super) fn selected_target(self, kind_label: &str, target_id: &str) -> String {
        match self {
            StudioShellLocale::En => format!("{kind_label} selected: {target_id}"),
            StudioShellLocale::ZhCn => {
                format!("{}已选择: {target_id}", self.runtime_label(kind_label))
            }
        }
    }

    pub(super) fn command_count_summary(self, visible_count: usize, total_count: usize) -> String {
        match self {
            StudioShellLocale::En => format!("{visible_count} / {total_count} commands"),
            StudioShellLocale::ZhCn => format!("{visible_count} / {total_count} 条命令"),
        }
    }

    pub(super) fn workspace_counts(
        self,
        flowsheet_name: &str,
        unit_count: usize,
        stream_count: usize,
        snapshot_count: usize,
    ) -> String {
        match self {
            StudioShellLocale::En => format!(
                "{flowsheet_name} | {unit_count} unit(s) | {stream_count} stream(s) | {snapshot_count} snapshot(s)"
            ),
            StudioShellLocale::ZhCn => format!(
                "{flowsheet_name} | {unit_count} 个单元 | {stream_count} 股流股 | {snapshot_count} 个快照"
            ),
        }
    }

    pub(super) fn solve_snapshot_counts(
        self,
        stream_count: usize,
        step_count: usize,
        diagnostic_count: usize,
    ) -> String {
        match self {
            StudioShellLocale::En => format!(
                "{stream_count} stream(s), {step_count} step(s), {diagnostic_count} diagnostic(s)"
            ),
            StudioShellLocale::ZhCn => {
                format!("{stream_count} 股流股，{step_count} 个步骤，{diagnostic_count} 条诊断")
            }
        }
    }

    pub(super) fn snapshot_identity(self, snapshot_id: &str, sequence: u64) -> String {
        match self {
            StudioShellLocale::En => format!("Snapshot {snapshot_id} seq {sequence}"),
            StudioShellLocale::ZhCn => format!("快照 {snapshot_id}，序号 {sequence}"),
        }
    }

    pub(super) fn stale_solve_snapshot_title(self) -> &'static str {
        match self {
            StudioShellLocale::En => "Results are out of date",
            StudioShellLocale::ZhCn => "结果已过期",
        }
    }

    pub(super) fn stale_solve_snapshot_detail(
        self,
        snapshot_id: &str,
        snapshot_document_revision: u64,
        current_document_revision: u64,
    ) -> String {
        match self {
            StudioShellLocale::En => format!(
                "Snapshot {snapshot_id} was produced from document revision {snapshot_document_revision}; current document revision is {current_document_revision}. Run again before reviewing or exporting results."
            ),
            StudioShellLocale::ZhCn => format!(
                "快照 {snapshot_id} 来自文档修订 {snapshot_document_revision}；当前文档修订为 {current_document_revision}。请重新运行后再审阅或导出结果。"
            ),
        }
    }

    pub(super) fn solve_snapshot_primary_summary(
        self,
        unit_count: usize,
        diagnostic_count: usize,
        stream_count: usize,
    ) -> String {
        match self {
            StudioShellLocale::En => format!(
                "solved flowsheet with {unit_count} unit(s), {diagnostic_count} diagnostic entry(ies), and {stream_count} resulting stream(s)"
            ),
            StudioShellLocale::ZhCn => {
                format!(
                    "已求解：{unit_count} 个单元，{diagnostic_count} 条诊断，{stream_count} 股结果流股"
                )
            }
        }
    }
}

impl ShellText {
    fn en(self) -> &'static str {
        match self {
            ShellText::NewLogicalWindow => "New logical window",
            ShellText::NoActiveLogicalWindow => "no active logical window",
            ShellText::LogicalWindows => "Logical windows",
            ShellText::HideCommandPalette => "Hide command palette",
            ShellText::CommandPalette => "Command palette (Ctrl+K)",
            ShellText::English => "English",
            ShellText::Chinese => "中文",
            ShellText::File => "File",
            ShellText::Tools => "Tools",
            ShellText::Settings => "Settings",
            ShellText::ViewOptions => "View",
            ShellText::Home => "Home",
            ShellText::Property => "Property",
            ShellText::Flowsheet => "Flowsheet",
            ShellText::OpenExample => "Open example",
            ShellText::NewBlankProject => "New blank",
            ShellText::OpenProjectFromDisk => "Open project...",
            ShellText::InspectObject => "Inspect",
            ShellText::ShowCommands => "Show commands",
            ShellText::HideCommands => "Hide commands",
            ShellText::Commands => "Commands",
            ShellText::Language => "Language",
            ShellText::DropPreview => "Drop preview",
            ShellText::Cancel => "Cancel",
            ShellText::NoPanelsInRegion => "No panels in this region.",
            ShellText::PanelIsCollapsed => "Panel is collapsed.",
            ShellText::Run => "Run",
            ShellText::FlowsheetRun => "Flowsheet run",
            ShellText::NoSolveSnapshot => "No solve snapshot yet.",
            ShellText::Snapshot => "Snapshot",
            ShellText::LatestLog => "Latest log",
            ShellText::PlatformNotice => "Platform notice",
            ShellText::Platform => "Platform",
            ShellText::Workspace => "Workspace",
            ShellText::Unsaved => "unsaved",
            ShellText::ProjectPath => "Project path",
            ShellText::SaveProject => "Save",
            ShellText::SaveProjectAs => "Save As...",
            ShellText::OpenProject => "Open project",
            ShellText::BrowseProject => "Browse...",
            ShellText::UseCurrentPath => "Use current path",
            ShellText::ContinueOpenProject => "Open anyway",
            ShellText::CancelOpenProject => "Cancel open",
            ShellText::ContinueNewBlankProject => "Create anyway",
            ShellText::CancelNewBlankProject => "Cancel create",
            ShellText::SaveAndCloseProject => "Save and close",
            ShellText::DiscardAndCloseProject => "Discard and close",
            ShellText::CancelCloseProject => "Cancel close",
            ShellText::ConfirmSaveAsOverwrite => "Overwrite",
            ShellText::RetrySaveAs => "Retry Save As",
            ShellText::CancelSaveAsOverwrite => "Cancel Save As",
            ShellText::RecentProjects => "Recent projects",
            ShellText::NoRecentProjects => "No recent projects yet.",
            ShellText::ExampleProjects => "Example projects",
            ShellText::Results => "Results",
            ShellText::FlowsheetResults => "Flowsheet results",
            ShellText::ResolveFlowPlanDraft => {
                "Apply or discard the steady-state plan draft in Flowsheet run."
            }
            ShellText::CopySnapshot => "Copy current results",
            ShellText::ExportSnapshot => "Export current results...",
            ShellText::ResultInspector => "Result inspector",
            ShellText::SelectStream => "Select stream",
            ShellText::SelectUnit => "Select unit",
            ShellText::NoUnitResults => "This snapshot has no unit results.",
            ShellText::StaleUnitSelection => "Selected unit is not in the latest snapshot.",
            ShellText::ResultUnitView => "Unit results",
            ShellText::CompareWith => "Compare with",
            ShellText::StreamComparison => "Stream comparison",
            ShellText::NoComparison => "Select another stream to compare results.",
            ShellText::BaseStream => "Base",
            ShellText::ComparedStream => "Compared",
            ShellText::Delta => "Delta",
            ShellText::RelatedSolveSteps => "Related solve steps",
            ShellText::RelatedDiagnostics => "Related diagnostics",
            ShellText::DiagnosticTargets => "Diagnostic targets",
            ShellText::NoRelatedSteps => "No solve step consumes or produces this stream.",
            ShellText::NoRelatedDiagnostics => "No diagnostics directly reference this stream.",
            ShellText::StaleStreamSelection => {
                "Selected stream was not present in the latest snapshot."
            }
            ShellText::ActiveInspectorTarget => "Inspector target",
            ShellText::NoActiveInspectorTarget => {
                "Select a stream or unit from Project or the canvas."
            }
            ShellText::InspectorProperties => "Properties",
            ShellText::InspectorFieldApply => "Apply",
            ShellText::InspectorFieldApplyAll => "Apply all",
            ShellText::InspectorFieldDiscard => "Discard",
            ShellText::InspectorFieldDiscardAll => "Discard all",
            ShellText::InspectorNormalizeComposition => "Normalize composition",
            ShellText::InspectorRemoveCompositionComponent => "Remove",
            ShellText::InspectorCompositionSummary => "Composition",
            ShellText::InspectorCompositionSum => "Sum",
            ShellText::InspectorNormalizedPreview => "Normalized preview",
            ShellText::InspectorPorts => "Ports",
            ShellText::InspectorPortName => "Name",
            ShellText::InspectorPortDirection => "Direction",
            ShellText::InspectorPortKind => "Kind",
            ShellText::InspectorPortStream => "Stream",
            ShellText::InspectorLatestResult => "Latest result",
            ShellText::InspectorConsumedStreams => "Consumed streams",
            ShellText::InspectorProducedStreams => "Produced streams",
            ShellText::LastRunFailed => "Last run failed",
            ShellText::SuggestedRecovery => "Suggested recovery",
            ShellText::NoStreamResults => "This snapshot has no stream results.",
            ShellText::NoVisibleSolveResults => "No solve results to display yet.",
            ShellText::StreamSummary => "Summary",
            ShellText::BubbleDewWindow => "Bubble/dew window",
            ShellText::OverallComposition => "Overall composition",
            ShellText::PhaseResults => "Phases",
            ShellText::NoComposition => "No composition entries.",
            ShellText::NoPhases => "No phase results.",
            ShellText::Component => "Component",
            ShellText::MoleFraction => "Mole fraction",
            ShellText::Phase => "Phase",
            ShellText::Fraction => "Fraction",
            ShellText::Enthalpy => "Enthalpy",
            ShellText::SolveSteps => "Solve steps",
            ShellText::NoSteps => "This snapshot has no solve steps.",
            ShellText::Diagnostics => "Diagnostics",
            ShellText::NoDiagnostics => "This snapshot has no diagnostics.",
            ShellText::Entitlement => "Entitlement",
            ShellText::AllowedPackages => "Allowed packages",
            ShellText::CachedManifests => "Cached manifests",
            ShellText::User => "User",
            ShellText::Authority => "Authority",
            ShellText::LastSynced => "Last synced",
            ShellText::OfflineLeaseExpires => "Offline lease expires",
            ShellText::Scheduler => "Scheduler",
            ShellText::RuntimeLog => "Runtime log",
            ShellText::NoRuntimeLog => "No runtime log entries.",
            ShellText::GuiActivity => "GUI activity",
            ShellText::NoGuiActivity => "No GUI host events.",
            ShellText::Menu => "Menu",
            ShellText::Toolbar => "Toolbar",
            ShellText::CommandPaletteTitle => "Command Palette",
            ShellText::NoMatchingCommands => "No matching commands.",
            ShellText::Project => "Project",
            ShellText::Palette => "Modules",
            ShellText::Inspector => "Inspector",
            ShellText::Messages => "Messages",
            ShellText::ResultsTable => "Results Table",
            ShellText::PropertyPackage => "Property Package",
            ShellText::Streams => "Streams",
            ShellText::Units => "Units",
            ShellText::Suggestions => "Suggestions",
            ShellText::FitToContent => "Fit to content",
            ShellText::FitToContentDetail => "Center the visible canvas content in this viewport",
            ShellText::Focus => "Focus",
            ShellText::NoneValue => "none",
            ShellText::CanvasToolPrompt => "Select a canvas tool",
            ShellText::CanvasPlacePrompt => "Click to place the pending unit",
            ShellText::CanvasEditPrompt => "Use a Place Unit action to start a canvas edit",
            ShellText::CanvasResult => "Canvas result",
            ShellText::UnitsSi => "Units: SI",
            ShellText::SolverSequentialModular => "Solver: Sequential Modular",
            ShellText::FlowsheetMode => "Flowsheet Mode",
        }
    }

    fn zh_cn(self) -> &'static str {
        match self {
            ShellText::NewLogicalWindow => "新建逻辑窗口",
            ShellText::NoActiveLogicalWindow => "没有活动逻辑窗口",
            ShellText::LogicalWindows => "逻辑窗口",
            ShellText::HideCommandPalette => "隐藏命令面板",
            ShellText::CommandPalette => "命令面板 (Ctrl+K)",
            ShellText::English => "English",
            ShellText::Chinese => "中文",
            ShellText::File => "文件",
            ShellText::Tools => "工具",
            ShellText::Settings => "设置",
            ShellText::ViewOptions => "视图",
            ShellText::Home => "主页",
            ShellText::Property => "物性",
            ShellText::Flowsheet => "流程图",
            ShellText::OpenExample => "打开示例",
            ShellText::NewBlankProject => "新建空白",
            ShellText::OpenProjectFromDisk => "打开项目...",
            ShellText::InspectObject => "检查",
            ShellText::ShowCommands => "显示命令",
            ShellText::HideCommands => "隐藏命令",
            ShellText::Commands => "命令",
            ShellText::Language => "语言",
            ShellText::DropPreview => "拖放预览",
            ShellText::Cancel => "取消",
            ShellText::NoPanelsInRegion => "此区域没有面板。",
            ShellText::PanelIsCollapsed => "面板已折叠。",
            ShellText::Run => "运行",
            ShellText::FlowsheetRun => "流程运行",
            ShellText::NoSolveSnapshot => "还没有求解快照。",
            ShellText::Snapshot => "快照",
            ShellText::LatestLog => "最新日志",
            ShellText::PlatformNotice => "平台提示",
            ShellText::Platform => "平台",
            ShellText::Workspace => "工作区",
            ShellText::Unsaved => "未保存",
            ShellText::ProjectPath => "项目路径",
            ShellText::SaveProject => "保存",
            ShellText::SaveProjectAs => "另存为...",
            ShellText::OpenProject => "打开项目",
            ShellText::BrowseProject => "浏览...",
            ShellText::UseCurrentPath => "使用当前路径",
            ShellText::ContinueOpenProject => "仍然打开",
            ShellText::CancelOpenProject => "取消打开",
            ShellText::ContinueNewBlankProject => "仍然新建",
            ShellText::CancelNewBlankProject => "取消新建",
            ShellText::SaveAndCloseProject => "保存并关闭",
            ShellText::DiscardAndCloseProject => "舍弃并关闭",
            ShellText::CancelCloseProject => "取消关闭",
            ShellText::ConfirmSaveAsOverwrite => "覆盖保存",
            ShellText::RetrySaveAs => "重试另存为",
            ShellText::CancelSaveAsOverwrite => "取消另存为",
            ShellText::RecentProjects => "最近项目",
            ShellText::NoRecentProjects => "还没有最近项目。",
            ShellText::ExampleProjects => "示例项目",
            ShellText::Results => "结果",
            ShellText::FlowsheetResults => "流程结果",
            ShellText::ResolveFlowPlanDraft => "请到「流程运行」应用或放弃稳态运行计划草稿。",
            ShellText::CopySnapshot => "复制当前结果",
            ShellText::ExportSnapshot => "导出当前结果...",
            ShellText::ResultInspector => "结果检查器",
            ShellText::SelectStream => "选择流股",
            ShellText::SelectUnit => "选择单元",
            ShellText::NoUnitResults => "当前快照没有单元结果。",
            ShellText::StaleUnitSelection => "已选单元不在最新快照中。",
            ShellText::ResultUnitView => "单元结果",
            ShellText::CompareWith => "对比流股",
            ShellText::StreamComparison => "流股对比",
            ShellText::NoComparison => "选择另一股流股以对比结果。",
            ShellText::BaseStream => "基准",
            ShellText::ComparedStream => "对比",
            ShellText::Delta => "差值",
            ShellText::RelatedSolveSteps => "关联求解步骤",
            ShellText::RelatedDiagnostics => "关联诊断",
            ShellText::DiagnosticTargets => "诊断目标",
            ShellText::NoRelatedSteps => "没有消费或产出这股流股的求解步骤。",
            ShellText::NoRelatedDiagnostics => "没有直接关联这股流股的诊断。",
            ShellText::StaleStreamSelection => "已选流股不在最新快照中。",
            ShellText::ActiveInspectorTarget => "检查器目标",
            ShellText::NoActiveInspectorTarget => "请从左侧项目树或画布选择流股/单元。",
            ShellText::InspectorProperties => "属性",
            ShellText::InspectorFieldApply => "应用",
            ShellText::InspectorFieldApplyAll => "全部应用",
            ShellText::InspectorFieldDiscard => "丢弃",
            ShellText::InspectorFieldDiscardAll => "全部丢弃",
            ShellText::InspectorNormalizeComposition => "归一化组成",
            ShellText::InspectorRemoveCompositionComponent => "删除",
            ShellText::InspectorCompositionSummary => "组成",
            ShellText::InspectorCompositionSum => "总和",
            ShellText::InspectorNormalizedPreview => "归一化预览",
            ShellText::InspectorPorts => "端口",
            ShellText::InspectorPortName => "名称",
            ShellText::InspectorPortDirection => "方向",
            ShellText::InspectorPortKind => "类型",
            ShellText::InspectorPortStream => "流股",
            ShellText::InspectorLatestResult => "最新结果",
            ShellText::InspectorConsumedStreams => "消费流股",
            ShellText::InspectorProducedStreams => "产出流股",
            ShellText::LastRunFailed => "最近一次运行失败",
            ShellText::SuggestedRecovery => "建议修复",
            ShellText::NoStreamResults => "当前快照没有流股结果。",
            ShellText::NoVisibleSolveResults => "还没有可显示的求解结果。",
            ShellText::StreamSummary => "摘要",
            ShellText::BubbleDewWindow => "泡点/露点窗口",
            ShellText::OverallComposition => "总体组成",
            ShellText::PhaseResults => "相态结果",
            ShellText::NoComposition => "没有组成条目。",
            ShellText::NoPhases => "没有相态结果。",
            ShellText::Component => "组分",
            ShellText::MoleFraction => "摩尔分率",
            ShellText::Phase => "相",
            ShellText::Fraction => "分率",
            ShellText::Enthalpy => "焓",
            ShellText::SolveSteps => "求解步骤",
            ShellText::NoSteps => "当前快照没有逐步执行记录。",
            ShellText::Diagnostics => "诊断",
            ShellText::NoDiagnostics => "当前快照没有诊断记录。",
            ShellText::Entitlement => "授权",
            ShellText::AllowedPackages => "允许的物性包",
            ShellText::CachedManifests => "已缓存清单",
            ShellText::User => "用户",
            ShellText::Authority => "授权端点",
            ShellText::LastSynced => "上次同步",
            ShellText::OfflineLeaseExpires => "离线租约过期",
            ShellText::Scheduler => "调度器",
            ShellText::RuntimeLog => "运行日志",
            ShellText::NoRuntimeLog => "暂无运行日志。",
            ShellText::GuiActivity => "GUI 活动",
            ShellText::NoGuiActivity => "暂无 GUI 宿主事件。",
            ShellText::Menu => "菜单",
            ShellText::Toolbar => "工具栏",
            ShellText::CommandPaletteTitle => "命令面板",
            ShellText::NoMatchingCommands => "没有匹配的命令。",
            ShellText::Project => "项目",
            ShellText::Palette => "模块",
            ShellText::Inspector => "检查器",
            ShellText::Messages => "消息",
            ShellText::ResultsTable => "结果表",
            ShellText::PropertyPackage => "物性包",
            ShellText::Streams => "流股",
            ShellText::Units => "单元",
            ShellText::Suggestions => "建议",
            ShellText::FitToContent => "适应内容",
            ShellText::FitToContentDetail => "将当前画布内容居中到此视口",
            ShellText::Focus => "聚焦",
            ShellText::NoneValue => "无",
            ShellText::CanvasToolPrompt => "选择画布工具",
            ShellText::CanvasPlacePrompt => "点击以放置待放置单元",
            ShellText::CanvasEditPrompt => "使用放置单元操作开始画布编辑",
            ShellText::CanvasResult => "画布操作结果",
            ShellText::UnitsSi => "单位: SI",
            ShellText::SolverSequentialModular => "求解器: 顺序模块法",
            ShellText::FlowsheetMode => "流程图模式",
        }
    }
}

impl StudioShellLocale {
    pub(super) fn flow_snapshot_counts(
        self,
        snapshot: &radishflow_studio::StudioGuiWindowSolveSnapshotModel,
    ) -> String {
        if let Some(eo) = &snapshot.equation_oriented {
            if self == Self::ZhCn {
                format!(
                    "{} 条流股 · {} 个单元复核 · {} 条诊断",
                    snapshot.stream_count,
                    eo.units.len(),
                    snapshot.diagnostic_count
                )
            } else {
                format!(
                    "{} streams · {} unit verifications · {} diagnostics",
                    snapshot.stream_count,
                    eo.units.len(),
                    snapshot.diagnostic_count
                )
            }
        } else if let Some(block_count) = snapshot.block_count() {
            if self == Self::ZhCn {
                format!(
                    "{} 条流股 · {} 个依赖块 · {} 条诊断",
                    snapshot.stream_count, block_count, snapshot.diagnostic_count
                )
            } else {
                format!(
                    "{} streams · {} dependency blocks · {} diagnostics",
                    snapshot.stream_count, block_count, snapshot.diagnostic_count
                )
            }
        } else {
            self.solve_snapshot_counts(
                snapshot.stream_count,
                snapshot.step_count,
                snapshot.diagnostic_count,
            )
        }
    }
}
