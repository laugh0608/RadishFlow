//! A package confirmation is only one of four independent qualifications.
//! Do not infer project membership from the order of a payload or stream.
use super::*;
use rf_property_package::{Pr76PropertyPackageDescriptor, ThermoCapability};
use rf_thermo::pr76::{PrEquationVariant, PrMixingRule};

fn membership(flow: &Flowsheet) -> PreflightStatus {
    if flow.components.is_empty() {
        Missing
    } else if flow.components.len() == files::COMPONENT_IDS.len()
        && flow.components.iter().all(|(id, component)| {
            id == &component.id && files::COMPONENT_IDS.contains(&id.as_str())
        })
    {
        Ready
    } else {
        Unsupported
    }
}

fn supports_method(descriptor: &Pr76PropertyPackageDescriptor) -> bool {
    use ThermoCapability::*;
    descriptor.equation_variant == PrEquationVariant::Pr1976
        && descriptor.mixing_rule == PrMixingRule::ClassicVanDerWaals
        && [Pr76Eos, CompositionDependentTpFlash, Pr76EnthalpyAndPh]
            .iter()
            .all(|cap| descriptor.implemented_capabilities.contains(cap))
}

// Pr76Eos::new already validates all binary pairs (including explicit zero
// assumptions). Require the approved payload and every pure/Cp entry as well.
fn covers_parameters(descriptor: &Pr76PropertyPackageDescriptor) -> bool {
    descriptor.components.len() == files::COMPONENT_IDS.len()
        && files::COMPONENT_IDS.iter().all(|id| {
            descriptor.components.iter().any(|c| {
                c.id.as_str() == *id
                    && c.has_ideal_gas_enthalpy
                    && c.ideal_gas_temperature_domain_k
                        .is_some_and(|(lo, hi)| lo.is_finite() && hi.is_finite() && lo < hi)
            })
        })
}

impl Preflight {
    pub(super) fn qualify(p: &Project, flow: &Flowsheet) -> Self {
        let mut issues = vec![];
        let components = membership(flow);
        if components != Ready {
            let message = if components == Missing {
                "请声明工程组分"
            } else {
                "组分子集可编辑、保存。当前计算仅支持内置合成包的完整四组分，增加组分后请逐项填写组成。"
            };
            issues.push(CheckIssue::new(components, "components", message).field("basis"));
        }
        let mut binding = Missing;
        let mut method = Missing;
        let mut parameters = Missing;
        if let Some(bound) = &p.binding {
            let package = bound.package();
            let desc = package.descriptor();
            let id = package.identity();
            binding = if !bound.expired()
                && bound.matches_flow(flow)
                && p.basis
                    .bundle
                    .as_ref()
                    .is_some_and(|b| b.owns(package.files()))
            {
                Ready
            } else {
                Conflict
            };
            method = if supports_method(desc) {
                Ready
            } else {
                Unsupported
            };
            parameters = if id.package_id() == files::PACKAGE_ID
                && id.version() == files::PACKAGE_VERSION
                && id.fingerprint() == files::PAYLOAD_FINGERPRINT
                && covers_parameters(desc)
            {
                Ready
            } else {
                Conflict
            };
            if parameters != Ready {
                issues.push(
                    CheckIssue::new(
                        parameters,
                        "parameters",
                        "请核对合成包版本、参数指纹、纯组分及焓数据",
                    )
                    .field("basis"),
                );
            }
        }
        if !matches!(
            p.app.workspace.flow_plan.current(),
            FlowPlanConfiguration::Pr76 { .. }
        ) {
            method = Unsupported;
        }
        if method == Unsupported {
            issues.push(
                CheckIssue::new(method, "method", "需要无回路 PR76 计划及 TP、焓和 PH 能力")
                    .field("basis"),
            );
        }
        if binding != Ready {
            issues.push(
                CheckIssue::new(
                    binding,
                    "binding",
                    "请确认本次会话使用的内置物性包，核对方法与参数",
                )
                .field("basis"),
            );
        }
        Self {
            status: Ready,
            components,
            method,
            parameters,
            binding,
            issues,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_membership_uses_the_complete_set_not_length_or_package_order() {
        let mut flow = Flowsheet::new("membership");
        assert_eq!(membership(&flow), Missing);
        for id in ["comp-d", "comp-c", "comp-a"] {
            flow.insert_component(rf_model::Component::new(id, id))
                .unwrap();
        }
        assert_eq!(membership(&flow), Unsupported);
        flow.insert_component(rf_model::Component::new("other", "other"))
            .unwrap();
        assert_eq!(membership(&flow), Unsupported);
        flow.components.remove(&"other".into());
        flow.insert_component(rf_model::Component::new("comp-b", "B"))
            .unwrap();
        assert_eq!(membership(&flow), Ready);
    }

    #[test]
    fn method_capability_and_component_data_are_not_interchangeable() {
        #[cfg(unix)]
        let (_lease, package) = files::Bundle::load(None).unwrap();
        #[cfg(not(unix))]
        let package = files::fixture_package().unwrap();
        let mut descriptor = package.descriptor().clone();
        descriptor.components.reverse();
        assert!(supports_method(&descriptor) && covers_parameters(&descriptor));
        for missing in [
            ThermoCapability::Pr76Eos,
            ThermoCapability::CompositionDependentTpFlash,
            ThermoCapability::Pr76EnthalpyAndPh,
        ] {
            let mut limited = descriptor.clone();
            limited
                .implemented_capabilities
                .retain(|cap| *cap != missing);
            assert!(!supports_method(&limited) && covers_parameters(&limited));
        }
        descriptor.components[0].ideal_gas_temperature_domain_k = None;
        assert!(supports_method(&descriptor) && !covers_parameters(&descriptor));
        descriptor.components[0] = descriptor.components[1].clone();
        assert!(!covers_parameters(&descriptor));
    }
}
