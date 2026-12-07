use super::*;

const WIDTH: f32 = 1280.0;
const EXAMPLE: &str =
    include_str!("../../../../../../examples/flowsheets/two-feed-single-vapor-recycle.rfproj.json");

#[test]
fn sensible_failure_links_follow_the_reported_objects_and_return_to_the_same_attempt() {
    let temp = radishflow_studio::PropertyPackageCacheRoot::temporary("sensible-diagnostic-links")
        .unwrap();
    for full_recycle in [true, false] {
        let path = temp.path().join("failure.rfproj.json");
        let mut project: serde_json::Value = serde_json::from_str(EXAMPLE).unwrap();
        if full_recycle {
            project["document"]["flowsheet"]["units"]["split"]["parameters"]["outlet_a_split_fraction"] =
                1.0.into();
        } else {
            project["simulation"]["steadyStatePlan"]["singlePhaseRecycle"]["maxIterationEvaluations"] =
                1.into();
        }
        let bytes = serde_json::to_vec_pretty(&project).unwrap();
        fs::write(&path, &bytes).unwrap();
        let mut app = ready_app_state(&StudioRuntimeConfig {
            project_path: path.clone(),
            ..synced_workspace_config()
        });
        app.enable_background_runs();
        app.locale = StudioShellLocale::ZhCn;
        app.screen = StudioShellScreen::Workbench;
        app.select_canvas_stream("inspector.focus_stream:product");
        app.dispatch_ui_command("run_panel.run_manual");
        super::super::background_run::drain(&mut app);
        app.screen = StudioShellScreen::Run;
        let before = app.platform_host.snapshot().runtime.workspace_document;
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let tree = diagnostic_frame(&mut app, &ctx, WIDTH, vec![]);
        let expected = if full_recycle {
            "单元 split"
        } else {
            "端口 recycle-mixer.inlet_b"
        };
        let other = if full_recycle {
            "端口 split.outlet_a"
        } else {
            "单元 split"
        };
        assert!(
            !tree
                .nodes
                .iter()
                .any(|(_, node)| node.label() == Some(other))
        );
        let origin = diagnostic_button(&tree, expected, false);
        activate_diagnostic_button(&mut app, &ctx, WIDTH, origin);
        assert!(app.at_run_diagnostic_target());
        assert_eq!(app.screen, StudioShellScreen::Workbench);
        let unit_id = if full_recycle {
            "split"
        } else {
            "recycle-mixer"
        };
        assert_eq!(
            app.canvas_command_result.as_ref().unwrap().target.target_id,
            unit_id
        );
        assert_eq!(
            app.current_run_diagnostic_port(unit_id),
            (!full_recycle).then_some("inlet_b")
        );
        let tree = diagnostic_frame(&mut app, &ctx, WIDTH, vec![]);
        let back = diagnostic_button(&tree, "← 返回原运行诊断", false);
        activate_diagnostic_button(&mut app, &ctx, WIDTH, back);
        let tree = diagnostic_frame(&mut app, &ctx, WIDTH, vec![]);
        assert_eq!(app.screen, StudioShellScreen::Run);
        assert_eq!(tree.focus, origin);

        let stream = diagnostic_button(&tree, "流股 recycle", false);
        activate_diagnostic_button(&mut app, &ctx, WIDTH, stream);
        assert_eq!(app.flow_path.selected(), Some(&StreamId::new("recycle")));
        assert_eq!(
            app.platform_host.snapshot().runtime.workspace_document,
            before
        );
        if full_recycle {
            super::super::flow_plan::write_fraction(&mut app, "split", 0.5);
        }
        app.dispatch_ui_command("run_panel.run_manual");
        super::super::background_run::drain(&mut app);
        let tree = diagnostic_frame(&mut app, &ctx, WIDTH, vec![]);
        let back = diagnostic_button(&tree, "← 返回原运行诊断", false);
        activate_diagnostic_button(&mut app, &ctx, WIDTH, back);
        let tree = diagnostic_frame(&mut app, &ctx, WIDTH, vec![]);
        if full_recycle {
            assert!(
                app.platform_host
                    .snapshot()
                    .window_model()
                    .runtime
                    .latest_solve_snapshot
                    .is_some()
            );
            assert!(
                !tree
                    .nodes
                    .iter()
                    .any(|(_, node)| node.label() == Some("流股 recycle"))
            );
        }
        assert!(tree.nodes.iter().any(|(id, node)| *id == tree.focus
            && node.value() == Some("运行或输入已变化，原诊断已失效。")));
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }
}
