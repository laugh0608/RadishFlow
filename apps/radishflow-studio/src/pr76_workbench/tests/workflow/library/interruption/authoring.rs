//! Crash or fail on both sides of the directory and manifest renames.
//! A cold reader may quarantine files, but may never infer a new head from them.
use super::*;
use rf_ui::BuiltinUnitKind;

fn write_model(fault: &str, create: bool) {
    let base = env::current_dir().unwrap();
    assert_eq!(base, env::temp_dir().canonicalize().unwrap());
    let mut c = Client::library(PropertyPackageCacheRoot::persistent(base), "26.12.3");
    if create {
        c.ok(CreateBlankCase {
            name: "空白".into(),
        });
    } else {
        c.open_entry();
        c.add_unit(BuiltinUnitKind::Heater);
        c.ok(SaveCopy {
            save_id: c.view.controls.save_id.clone().unwrap(),
        });
    }
    if fault.starts_with("fail:after_") {
        c.finish(Outcome::Accepted);
        assert!(c.library_view().recovery.is_some());
        assert!(!c.view.controls.dirty);
        assert_eq!(active(&c).generation, if create { 0 } else { 2 });
    } else {
        assert_eq!(
            c.finish(Outcome::Rejected).unwrap().code,
            "studio.case.storage"
        );
        if create {
            assert!(c.library_view().active.is_none() && c.w.project.is_none());
        } else {
            assert_eq!(active(&c).generation, 1);
            assert!(c.view.controls.dirty);
            assert_eq!(c.view.graph.as_ref().unwrap().units.len(), 2);
        }
    }
    assert!(
        fault.starts_with("fail:"),
        "exit checkpoint was not reached"
    );
}

fn interrupt(create: bool, phases: &[&str]) {
    if let Ok(fault) = env::var("RF_CASE_FAULT") {
        return write_model(&fault, create);
    }
    for phase in phases {
        for mode in ["exit", "fail"] {
            let mut c = fresh();
            let root = c.root.clone();
            let base = root.path().canonicalize().unwrap();
            let cases = base.join("cases");
            if !create {
                c.create_blank("空白");
                c.add_unit(BuiltinUnitKind::Feed);
                c.save_managed();
            }
            drop(c);
            let before = files(&cases);
            run_writer(&base, mode, &format!("{mode}:{phase}"));
            let interrupted = files(&cases);
            let mut cold = Client::library(root, "26.12.4");
            let recovered = files(&cases);
            assert_eq!(hashes(&interrupted), hashes(&recovered));
            let committed = phase.starts_with("after_");
            if mode == "exit" {
                assert_eq!(
                    cold.library_view().recovery.is_some(),
                    !create || !committed
                );
            }
            cold.list();
            assert_eq!(files(&cases), recovered);
            if create && !committed {
                assert!(cold.library_view().entries.is_empty());
                cold.create_blank("空白");
                continue;
            }
            assert_eq!(cold.library_view().entries.len(), 1);
            cold.open_entry();
            assert!(active(&cold).authoring && cold.library_view().history.is_none());
            let expected = if create {
                0
            } else {
                1 + usize::from(committed)
            };
            assert_eq!(active(&cold).generation as usize, expected);
            assert_eq!(cold.view.graph.as_ref().unwrap().units.len(), expected);
            if !create {
                let dir = index(&cold.root, &active(&cold).case_id)
                    .parent()
                    .unwrap()
                    .canonicalize()
                    .unwrap();
                let after = files(&dir);
                let manifest = json(&dir.join("case.json"));
                let digest = manifest["working"]["sha256"].as_str().unwrap();
                let layout = json(&dir.join(format!("layout-{expected}-{digest}.json")));
                assert_eq!(layout["projectSha256"], digest);
                assert_eq!(layout["generation"], expected);
                assert_eq!(layout["positions"].as_object().unwrap().len(), expected);
                for unit in &cold.view.graph.as_ref().unwrap().units {
                    assert!(layout["positions"][&unit.id].is_object());
                }
                assert_eq!(after.len(), 4);
                assert_eq!(
                    after[&dir.join("v0.rfproj.json")],
                    before[&dir.join("v0.rfproj.json")]
                );
                if !committed {
                    assert_eq!(after, before);
                    cold.add_unit(BuiltinUnitKind::Heater);
                    cold.save_managed();
                    assert_eq!(active(&cold).generation, 2);
                }
            }
        }
    }
}

#[test]
fn blank_creation_interruptions() {
    interrupt(true, NEW_CASE);
}

#[test]
fn incomplete_model_interruptions() {
    interrupt(
        false,
        &[MANIFEST, &["layout_partial", "layout_ready"]].concat(),
    );
}
