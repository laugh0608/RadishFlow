//! Keep one of every local manifest generation in the same library. Use real
//! native commands to publish them, then cold-open every entry in turn.
use super::*;

#[test]
fn local_v1_through_v5_coexist_without_migration() {
    let mut c = fresh();
    let blank = c.create_blank("V5");
    c.ok(CloseCase);
    c.create("V1");
    c.ok(CloseCase);
    c.create("V2");
    c.heat("42");
    c.ok(SaveVersion {
        save_id: c.view.controls.save_id.clone().unwrap(),
        name: "修改".into(),
        note: String::new(),
    });
    c.finish(Outcome::Accepted);
    c.ok(CloseCase);
    c.list();
    let source = c
        .library_view()
        .entries
        .iter()
        .find(|e| e.name == "V2")
        .unwrap();
    c.ok(PreviewFork {
        case_id: source.case_id.clone(),
        preview_id: source.preview_id.clone().unwrap(),
    });
    c.finish(Outcome::Accepted);
    let fork = c.library_view().fork.as_ref().unwrap();
    c.ok(ForkCase {
        fork_id: fork.fork_id.clone(),
        snapshot_id: fork.history.versions[1].snapshot_id.clone(),
        name: "V3".into(),
    });
    c.finish(Outcome::Accepted);
    c.ok(CloseCase);

    let outside = PropertyPackageCacheRoot::temporary("mixed-delivery").unwrap();
    let path = outside
        .path()
        .canonicalize()
        .unwrap()
        .join(delivery::OUTPUT);
    let mut sender = fresh();
    sender.create("发送");
    sender.heat("48");
    sender.ok(SaveVersion {
        save_id: sender.view.controls.save_id.clone().unwrap(),
        name: "交付".into(),
        note: String::new(),
    });
    sender.finish(Outcome::Accepted);
    delivery::export(&mut sender, &path, 1, false);
    let command = delivery::import::confirmation(&mut c, &path, "V4");
    c.ok(command);
    c.finish(Outcome::Accepted);
    c.ok(CloseCase);
    c.list();
    let entries = c.library_view().entries.clone();
    assert_eq!(entries.len(), 5);
    let root = c.root.clone();
    drop(c);
    let mut c = Client::library(root, "26.12.5");
    assert!(c.library_view().recovery.is_none());
    for original in entries {
        let path = index(&c.root, &original.case_id);
        let raw = fs::read(&path).unwrap();
        let schema = json(&path)["schemaVersion"].as_u64().unwrap();
        assert_eq!(original.name, format!("V{schema}"));
        assert_eq!(original.authoring, path == blank);
        c.ok(open(&original));
        c.finish(Outcome::Accepted);
        assert!(c.view.controls.reviewing_saved);
        assert_eq!(c.library_view().history.is_some(), schema != 5);
        assert_eq!(c.view.controls.can_select_package, schema != 5);
        if let Some(history) = &c.library_view().history {
            let kw = match schema {
                1 => 35.,
                2 | 3 => 42.,
                4 => 48.,
                _ => unreachable!(),
            };
            assert_eq!(history.saved.heater_duty_w, kw * 1000.);
            assert!(history.versions[0].can_export_v1);
        }
        c.ok(CloseCase);
        c.list();
        assert_eq!(fs::read(path).unwrap(), raw);
    }
}
