//! Presentation and dispatch only. The same workspace transaction validates preview and apply.
use crate::studio_gui_shell::{ReadyAppState, StudioShellLocale};
use radishflow_studio::{
    StudioBackgroundRunAction,
    flow_actions::{
        FlowEditAccess,
        pr76_basis::{self, Pr76BasisEdit},
    },
};
use rf_property_package::Pr76PropertyPackageDescriptor;
use rf_types::{ComponentId, RfError, RfResult};
use std::{collections::BTreeSet, time::SystemTime};

fn access(app: &ReadyAppState) -> FlowEditAccess {
    if app.read_only_project.is_some() {
        FlowEditAccess::ReadOnly
    } else {
        FlowEditAccess::Editable
    }
}

pub(super) fn check(
    app: &ReadyAppState,
    descriptor: &Pr76PropertyPackageDescriptor,
    selected: &BTreeSet<ComponentId>,
) -> RfResult<()> {
    pr76_basis::check(
        app.platform_host.modeling_inputs(),
        access(app),
        descriptor,
        selected,
        SystemTime::now(),
    )
    .map_err(|error| localized(app.locale, error))
}

pub(super) fn apply(
    app: &mut ReadyAppState,
    descriptor: &Pr76PropertyPackageDescriptor,
    selected: &BTreeSet<ComponentId>,
) -> RfResult<bool> {
    let access = access(app);
    let edit = Pr76BasisEdit::prepare(
        app.platform_host.modeling_inputs(),
        access,
        descriptor,
        selected,
        SystemTime::now(),
    )
    .map_err(|error| localized(app.locale, error))?;
    app.platform_host
        .background_run_action(StudioBackgroundRunAction::EditPr76Basis {
            access,
            edit: Box::new(edit),
        })
        .map(|reply| reply.changed)
        .map_err(|error| localized(app.locale, error))
}

fn localized(locale: StudioShellLocale, error: RfError) -> RfError {
    if locale != StudioShellLocale::ZhCn {
        return error;
    }
    let context = error.context();
    let Some(code) = context.diagnostic_code() else {
        return error;
    };
    let message = match code {
        "studio.pr76.incompatible_components" => {
            let missing = context
                .related_component_ids()
                .iter()
                .map(|id| id.as_str())
                .collect::<Vec<_>>()
                .join("、");
            let mut text = format!("物性包缺少或已取消选择的组分为 {missing}。");
            if !context.related_stream_ids().is_empty() {
                let ids = context
                    .related_stream_ids()
                    .iter()
                    .map(|id| id.as_str())
                    .collect::<Vec<_>>()
                    .join("、");
                text.push_str(&format!(
                    "流股 {ids} 仍引用这些组分，请保留组分或先修改流股组成。"
                ));
            }
            text
        }
        "studio.pr76.not_editable" => "请先打开可编辑的无回路 PR76 工程。".into(),
        "studio.pr76.pending_edits" => "请先完成或取消检查器、画布和计划中的待处理编辑。".into(),
        "studio.pr76.invalid_basis" => "请重新选择合法的本机 PR76 物性包。".into(),
        "studio.pr76.expired" => "物性包已过期，请重新选择。".into(),
        "studio.pr76.stale_selection" => "工程已变化，请重新核对物性包和组分。".into(),
        _ => return error,
    };
    let mut translated = RfError::new(error.code(), message).with_diagnostic_code(code);
    for id in context.related_component_ids() {
        translated = translated.with_related_component_id(id.clone());
    }
    for id in context.related_stream_ids() {
        translated = translated.with_related_composition_stream_id(id.clone());
    }
    translated
}
