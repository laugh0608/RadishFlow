use super::*;
use radishflow_studio::design_specifications::forward::ProductBalance;
use rf_solver::equation_oriented::{MaterialPort, PortBinding};

fn narrow_frame(render: impl Fn(&mut egui::Ui)) -> String {
    let ctx = egui::Context::default();
    let output = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.scope(|ui| {
                ui.set_max_width(300.0);
                render(ui);
                assert!(ui.min_rect().width() <= 300.0, "{:?}", ui.min_rect());
            });
        });
    });
    output
        .shapes
        .iter()
        .filter_map(|shape| {
            let egui::Shape::Text(text) = &shape.shape else {
                return None;
            };
            Some(text.galley.text())
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn one_ulp_edit_keeps_distinct_values_in_both_locales() {
    let original = 0.6_f64;
    let proposed = original.next_up();
    for locale in [StudioShellLocale::ZhCn, StudioShellLocale::En] {
        let text = narrow_frame(|ui| split_change(ui, locale, original, proposed, (0.0, 0.95)));
        assert!(text.contains("α = 0.6 ·"), "{text}");
        assert!(text.contains(&format!("α = {proposed}")), "{text}");
        assert!(text.contains("Δα = 1.11022e-16"), "{text}");
    }
}

#[test]
fn rounded_match_must_not_hide_a_missed_target() {
    let comparison = TargetComparison {
        target: ProductMoleFractionTarget {
            source: PortBinding {
                unit: "splitter-2".into(),
                port: MaterialPort::OutletB,
                stream: "product-b".into(),
            },
            component: "methane".into(),
            value_mol_mol: 0.35,
        },
        actual_mol_mol: 0.350000001,
        residual_mol_mol: 1e-9,
        residual_mol_s: 1e-9,
        scaled_residual: 2e-10,
        balance: ProductBalance {
            product_a_mol_s: 4.0,
            product_b_mol_s: 1.0,
            product_a_methane_mol_s: 1.849999999,
            product_b_methane_mol_s: 0.350000001,
            total_residual_mol_s: 0.0,
            methane_residual_mol_s: 0.0,
            conserved: true,
        },
    };
    assert_eq!(
        percent(comparison.actual_mol_mol),
        percent(comparison.target.value_mol_mol)
    );
    for (locale, converged, missed) in [
        (StudioShellLocale::ZhCn, "正向复算已收敛", "目标未达标"),
        (
            StudioShellLocale::En,
            "Forward run converged",
            "Target not met",
        ),
    ] {
        let text = narrow_frame(|ui| confirmed_result(ui, locale, &comparison));
        assert!(text.contains(converged) && text.contains(missed), "{text}");
        assert!(text.contains("+1.000e-9 mol/mol"), "{text}");
    }
}
