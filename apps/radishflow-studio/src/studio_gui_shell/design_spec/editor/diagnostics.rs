use super::{Field, StudioShellLocale, tr};
use radishflow_studio::{
    design_specifications::{Detail, Issue, Reason},
    studio_modeling_run_blocked_detail_en, studio_modeling_run_blocked_detail_zh,
};

fn title(locale: StudioShellLocale, field: Field) -> &'static str {
    let (zh, en) = match field {
        Field::Workspace => ("工程", "Project"),
        Field::Plan => ("运行计划", "Run plan"),
        Field::Model => ("模型", "Model"),
        Field::Topology => ("流程连接", "Connections"),
        Field::Package => ("物性包", "Property package"),
        Field::Authorization => ("授权", "Authorization"),
        Field::ForwardResult => ("正向结果", "Forward result"),
        Field::Product => ("产品出口", "Product outlet"),
        Field::Component => ("组分", "Component"),
        Field::TargetValue => ("目标值", "Target value"),
        Field::Release => ("可调输入", "Adjustable input"),
        Field::Lower => ("下限", "Lower bound"),
        Field::Upper => ("上限", "Upper bound"),
        Field::Iterations => ("迭代上限", "Iteration limit"),
        Field::Scales => ("尺度", "Scales"),
        Field::Strategy => ("求解策略", "Solution strategy"),
    };
    tr(locale, zh, en)
}

pub(in super::super) fn issue_text(locale: StudioShellLocale, issue: &Issue) -> String {
    let (zh, en) = match issue.reason {
        Reason::ReadOnly => (
            "请在可编辑工程中试算。",
            "Open an editable project to run a trial.",
        ),
        Reason::Busy => (
            "请等待当前计算或取消操作结束。",
            "Wait for the current run or cancellation to finish.",
        ),
        Reason::PendingInputs => (
            "先提交或放弃未决输入。",
            "Apply or discard pending input edits first.",
        ),
        Reason::PendingPlan => (
            "先应用或放弃计划草稿。",
            "Apply or discard the draft plan first.",
        ),
        Reason::PendingCanvas => (
            "先完成或取消画布编辑。",
            "Finish or cancel the canvas edit first.",
        ),
        Reason::Changed => (
            "依据已变，请重新选择任务并检查。",
            "The context changed. Reopen the task and check it again.",
        ),
        Reason::UnsupportedModel => (
            "当前仅支持固定温压的双进料交叉回流。",
            "Use a fixed-T/P, two-feed cross-recycle case.",
        ),
        Reason::UnsupportedTopology => (
            "请核对双进料、分流器和交叉回流连接。",
            "Check both feeds, splitters and cross-recycle connections.",
        ),
        Reason::IncompleteInputs => (
            "补全工程输入后重检。",
            "Complete the project inputs and check again.",
        ),
        Reason::InvalidPlan => (
            "请先修正正式计划及其尺度。",
            "Correct the applied plan and its scales first.",
        ),
        Reason::ConflictingSpecification => (
            "正式计划与可调量或目标冲突，请核对计划。",
            "Check the applied plan for conflicting releases or targets.",
        ),
        Reason::MissingPackage => (
            "请先绑定可用的本地物性包。",
            "Bind an available local property package first.",
        ),
        Reason::IncompatiblePackage => (
            "请核对甲烷、乙烷及所需物性能力。",
            "Check methane, ethane and the required package capabilities.",
        ),
        Reason::Expired => (
            "有效期已过，请检查物性与授权。",
            "Expired. Check the property package and its authorization.",
        ),
        Reason::AccessDenied => (
            "请核对当前身份的物性使用权限。",
            "Check property access for the current user.",
        ),
        Reason::NoCurrentForwardResult => (
            "请先正向运行，再从最新结果带入。",
            "Run the forward model and use the latest result.",
        ),
        Reason::InvalidProducer => (
            "请核对 splitter-2.outlet_b 与终端产品 s-pb 的连接。",
            "Verify that splitter-2.outlet_b produces terminal stream s-pb.",
        ),
        Reason::UnsupportedComponent => (
            "当前只支持产品 B 的甲烷摩尔分率。",
            "Only the methane mole fraction in product B is supported.",
        ),
        Reason::MissingTarget => (
            "请单独填写目标摩尔分率。",
            "Enter the target mole fraction separately.",
        ),
        Reason::InvalidNumber => ("请输入完整的有限数值。", "Enter a complete, finite number."),
        Reason::WrongUnit => ("请选择 mol% 或 mol/mol。", "Select mol% or mol/mol."),
        Reason::OutsideFraction => (
            "比例应在 0–1 内，摩尔百分数应在 0–100 内。",
            "Use 0–1 for fractions or 0–100 for mol%.",
        ),
        Reason::UnorderedInterval => (
            "上限必须大于下限。",
            "The upper bound must exceed the lower bound.",
        ),
        Reason::InvalidIterationLimit => {
            ("请输入 1–128 的整数。", "Enter an integer from 1 to 128.")
        }
        Reason::InvalidRelease => (
            "请核对 splitter-1 的 A 出口比例。",
            "Check the outlet A fraction on splitter-1.",
        ),
        Reason::NoCompositionEffect => (
            "该输入不能改变产品 B 组成，请核对 α 和两股进料。",
            "This input cannot change product B composition. Check α and both feeds.",
        ),
        Reason::UndefinedComposition => (
            "零流量时组成无定义，请核对进料和分流上下限。",
            "Composition is undefined at zero flow. Check feeds and split bounds.",
        ),
        Reason::IncompatibleModularScales => (
            "模块耦合尺度不能直接用于反算。请核对原计划。",
            "Modular coupling scales cannot be reused here. Review the applied plan.",
        ),
        Reason::RequireAddedScales => (
            "请补充参数列和组成行尺度。",
            "Supply both parameter and composition scales.",
        ),
        Reason::UnexpectedScales => (
            "原计划不需要补充尺度。",
            "The applied plan does not need additional scales.",
        ),
        Reason::InvalidScales => (
            "两项尺度都必须为正有限值。",
            "Both scales must be positive and finite.",
        ),
        Reason::Assembly(_) => (
            "装配未通过，请检查自由度及变量绑定。",
            "Assembly failed. Check degrees of freedom and variable bindings.",
        ),
        Reason::MissingOuterSearch => (
            "序贯模块尚无外层比例搜索。",
            "Sequential modular solving has no outer split search.",
        ),
        Reason::RequiresFixedSplit => (
            "联立模块要求固定比例，无法释放该输入。",
            "Simultaneous modular solving requires a fixed split.",
        ),
        Reason::MissingMixedAssembly => (
            "混合分区尚无该组成规格的装配与验收。",
            "Mixed partitions cannot assemble and verify this specification yet.",
        ),
    };
    let mut text = format!("{} · {}", title(locale, issue.field), tr(locale, zh, en));
    match issue.detail.as_deref() {
        Some(Detail::Modeling(blocker)) => {
            let detail = match locale {
                StudioShellLocale::En => studio_modeling_run_blocked_detail_en(&blocker.task),
                StudioShellLocale::ZhCn => studio_modeling_run_blocked_detail_zh(&blocker.task),
            };
            text.push_str(&format!("\n{detail}"));
        }
        Some(Detail::Core(error)) => {
            let context = error.context();
            if let Some(code) = context.diagnostic_code() {
                text.push_str(&format!("\n{code}"));
            }
            text.push_str(&format!("\n{}", error.message()));
        }
        None => {}
    }
    text
}
