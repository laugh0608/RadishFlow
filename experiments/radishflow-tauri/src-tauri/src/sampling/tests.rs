use super::{web::WebTrace, *};
use radishflow_studio::{
    PropertyPackageCacheRoot,
    pr76_workbench::{
        CloseChoice, FieldKey, PROTOCOL_VERSION, Request, TopologyEdit, TopologyPort, Workbench,
    },
};
use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicU32, AtomicUsize, Ordering},
    },
};
use tauri::ipc::InvokeResponseBody;

#[test]
fn per_message_utf8_boundary_never_consumes_or_reuses_a_payload() {
    for bytes in [8191, 8192, 8193] {
        let data = format!(r#""中文{}""#, "x".repeat(bytes - 8));
        let body = InvokeResponseBody::Json(data);
        let (_, observed) = wire::measure(12, || {
            assert!(!observe_body(12, 9, &body));
            assert!(!observe_body(
                45,
                10,
                &InvokeResponseBody::Json("other".into())
            ));
        });
        let p = observed.unwrap();
        assert_eq!((p.index, p.bytes, p.direct), (9, bytes, bytes < 8192));
    }
    assert!(wire::measure(12, || {}).1.is_none());
    assert!(
        wire::measure(12, || observe_body(
            12,
            10,
            &InvokeResponseBody::Raw(vec![0])
        ))
        .1
        .is_none()
    );
}

// Exercise Tauri's serializer and mirror the synchronous interceptor without
// creating a WebView. Preserve the actual serialized length before delivery.
fn target() -> Channel<Reply> {
    let id = Arc::new(AtomicU32::new(0));
    let captured = id.clone();
    let next = AtomicUsize::new(0);
    let tx = Channel::new(move |body| {
        assert!(!observe_body(
            captured.load(Ordering::Relaxed),
            next.fetch_add(1, Ordering::Relaxed),
            &body
        ));
        Ok(())
    });
    id.store(tx.id(), Ordering::Relaxed);
    tx
}

fn request(req: &str, view: &str, session: &str, action: Command) -> Request {
    Request {
        protocol_version: PROTOCOL_VERSION,
        request_id: req.into(),
        view_id: view.into(),
        session_id: session.into(),
        action,
    }
}

fn fixture(path: &Path) -> (Trace, WebTrace) {
    let mut trace = Trace::open(path).unwrap();
    let mut w = Workbench::new(path.parent().unwrap().into());
    let tx = target();
    let channel = tx.id();
    trace.received(&Message::Loading);
    trace.received(&Message::Attach(7, tx.clone(), Some(Instant::now())));
    let first = w.dispatch(request("1", "", "", Command::AttachWorkbench));
    let session = first.session_id.clone();
    let view = first.view_id.clone();
    let mut rows = vec![json!({"us":1,"event":"invoke","action":"attach_workbench",
        "request":"1","channel":channel,"bytes":37})];
    let deliver = |t: &mut Trace, r: Reply| {
        let len = serde_json::to_vec(&r).unwrap().len();
        let web = json!({"us":2,"event":"arrival","seq":r.sequence,"request":r.request_id,
                         "channel":channel,"view":view,"session":session});
        t.publish(Source::Immediate, Some(&tx), r).unwrap();
        let Some(Row::Reply {
            payload: Some(p),
            sent: true,
            ..
        }) = t.rows.last()
        else {
            panic!("not measured")
        };
        assert_eq!(p.bytes, len);
        web
    };
    rows.push(deliver(&mut trace, first));
    trace.received(&Message::Close);
    let close = w.request_close().unwrap();
    let Some(Update::Changes(changes)) = &close.data else {
        panic!("expected close delta")
    };
    let close_id = changes
        .iter()
        .find_map(|change| match change {
            Change::Close(Some(c)) => Some(c.close_id.clone()),
            _ => None,
        })
        .unwrap();
    rows.push(deliver(&mut trace, close));
    let resolve = request(
        "2",
        &view,
        &session,
        Command::ResolveClose {
            close_id,
            choice: CloseChoice::Discard,
        },
    );
    rows.push(
        json!({"us":2,"event":"invoke","action":"resolve_close","view":view,
        "session":session,"request":"2","bytes":145}),
    );
    trace.received(&Message::Request(resolve.clone(), Some(Instant::now())));
    rows.push(deliver(&mut trace, w.dispatch(resolve)));
    assert!(w.is_closed());
    rows.push(
        json!({"us":3,"event":"invoke_ok","action":"resolve_close","view":view,
        "session":session,"request":"2"}),
    );
    rows.push(json!({"us":4,"event":"invoke_ok","action":"attach_workbench","request":"1","channel":channel}));
    let web = json!({"page":"7","rows":rows,"dropped":0,"pending":0});
    (trace, WebTrace::parse(&web.to_string(), 7).unwrap())
}

#[test]
fn complete_only_after_drain_and_matching_arrivals_even_with_late_acks() {
    let tmp = PropertyPackageCacheRoot::temporary("trace-output").unwrap();
    for case in [
        "ok",
        "no_page",
        "reloaded",
        "missing",
        "scope",
        "channel",
        "wrong_ack_channel",
        "absent_ack_channel",
        "sequence",
        "pending",
        "overflow",
        "truncated",
        "disconnected",
        "unsent",
        "unfinished",
        "missing_ack",
    ] {
        let path = tmp.path().join(case);
        let (mut t, mut web) = fixture(&path);
        match case {
            "reloaded" => t.received(&Message::Loading),
            "missing" => {
                web.rows.remove(2);
            }
            "scope" => web.rows[2].view = Some("0".into()),
            "channel" => web.rows[2].channel = None,
            "wrong_ack_channel" => web.rows.last_mut().unwrap().channel = Some(u64::MAX >> 12),
            "absent_ack_channel" => web.rows.last_mut().unwrap().channel = None,
            "sequence" => web.rows[2].seq = Some(0),
            "pending" => web.pending = 1,
            "overflow" => web.dropped = 1,
            "truncated" => {
                for _ in 0..LIMIT {
                    t.push(Row::Close { ns: t.now() })
                }
            }
            "disconnected" => web.rows[1].event = "disconnected".into(),
            "unsent" => match &mut t.rows[2] {
                Row::Reply { sent, .. } => *sent = false,
                _ => panic!("missing first reply"),
            },
            "missing_ack" => {
                web.rows.pop();
            }
            "ok" | "no_page" | "unfinished" => {}
            _ => unreachable!(),
        }
        let records = t.rows.len();
        t.write(case != "unfinished", 7, (case != "no_page").then_some(&web))
            .unwrap();
        let output = fs::read_to_string(path).unwrap();
        let lines = output
            .lines()
            .map(|l| serde_json::from_str::<Value>(l).unwrap())
            .collect::<Vec<_>>();
        let end = lines.last().unwrap();
        assert_eq!(end["event"], "end");
        assert_eq!(end["complete"], case == "ok", "{case}");
        assert_eq!(end["host_records"], records);
        assert_eq!(
            lines.len(),
            records + 2 + if case == "no_page" { 0 } else { web.rows.len() }
        );
        if case == "truncated" {
            assert_eq!(records, LIMIT);
            assert!(end["host_dropped"].as_u64().unwrap() > 0);
        }
    }
}

#[test]
fn poll_delivery_can_lag_an_acknowledged_close() {
    let tmp = PropertyPackageCacheRoot::temporary("trace-late").unwrap();
    let (mut trace, mut web) = fixture(&tmp.path().join("sample"));
    let Some(Row::Reply {
        request, source, ..
    }) = trace.rows.last_mut()
    else {
        panic!("expected terminal reply")
    };
    *request = None;
    *source = Source::Poll;
    let mut last = web.rows.remove(4);
    assert_eq!(last.event, "arrival");
    assert_eq!(web.pending, 0);
    assert!(trace.needs_more(&web));
    last.request = None;
    last.us = 5;
    web.rows.push(last);
    assert!(!trace.needs_more(&web));
    web.pending = 1;
    assert!(trace.needs_more(&web));
    web.dropped = 1;
    assert!(!trace.needs_more(&web));
}

#[test]
fn cancellation_keeps_only_the_diagnostic_link_until_reaped() {
    let tmp = PropertyPackageCacheRoot::temporary("trace-reap").unwrap();
    let mut trace = Trace::open(&tmp.path().join("sample")).unwrap();
    let mut workbench = Workbench::new(tmp.path().into());
    let first = workbench.dispatch(request("1", "", "", Command::AttachWorkbench));
    let Some(Update::Snapshot(s)) = &first.data else {
        panic!("no snapshot")
    };
    let mut controls = s.controls.clone();
    let tx = target();
    for (seq, phase, run, previous, associated) in [
        (2, Phase::Solving, Some("20"), None, Some(20)),
        (3, Phase::Draining, None, Some(20), Some(20)),
        (4, Phase::Idle, None, Some(20), None),
        (5, Phase::Solving, Some("24"), None, Some(24)),
    ] {
        controls.phase = phase;
        controls.run_id = run.map(str::to_owned);
        controls.can_resume = phase == Phase::Idle;
        let reply = Reply {
            protocol_version: PROTOCOL_VERSION,
            sequence: seq,
            view_id: first.view_id.clone(),
            session_id: first.session_id.clone(),
            request_id: None,
            outcome: if controls.can_resume {
                Outcome::Cancelled
            } else {
                Outcome::Accepted
            },
            diagnostic: None,
            data: Some(Update::Changes(vec![Change::Controls(controls.clone())])),
        };
        trace.publish(Source::Poll, Some(&tx), reply).unwrap();
        let Some(Row::Reply {
            previous_run,
            state: Some(state),
            ..
        }) = trace.rows.last()
        else {
            panic!("no state")
        };
        assert_eq!((*previous_run, state.run), (previous, associated));
        assert_eq!(state.can_resume, phase == Phase::Idle);
        assert_eq!(state.phase, Some(phase));
    }
}

#[test]
#[cfg(unix)]
fn saved_picker_trace_records_the_action_without_the_selected_path() {
    let base = PropertyPackageCacheRoot::temporary("trace-picker").unwrap();
    let mut workbench =
        Workbench::with_library(base.path().canonicalize().unwrap(), "0.1.0-dev").unwrap();
    let first = workbench.dispatch(request("1", "", "", Command::AttachWorkbench));
    let open = request(
        "2",
        &first.view_id,
        &first.session_id,
        Command::OpenSavedCopy,
    );
    let path = base.path().join("trace");
    let mut trace = Trace::open(&path).unwrap();
    trace.received(&Message::Request(open.clone(), Some(Instant::now())));
    assert_eq!(workbench.dispatch(open).outcome, Outcome::Accepted);
    let ticket = workbench.take_picker().unwrap();
    assert!(ticket.is_saved_copy());
    let selected = base.path().join("sample-785/acyclic.rfproj.json");
    trace.received(&Message::SavedPicked(ticket, Ok(Some(selected))));
    trace.write(false, 0, None).unwrap();
    let out = fs::read_to_string(path).unwrap();
    assert!(out.contains("open_saved_copy") && out.contains("picked"));
    assert!(!out.contains("sample-785") && !out.contains("acyclic.rfproj.json"));
    let raw = r#"{"page":"7","rows":[{"us":1,"event":"invoke","action":"open_saved_copy"}],"pending":0,"dropped":0}"#;
    assert!(WebTrace::parse(raw, 7).is_some());
}

#[test]
fn library_trace_accepts_action_labels_and_omits_names_and_identifiers() {
    let temp = PropertyPackageCacheRoot::temporary("library-trace").unwrap();
    let path = temp.path().join("trace");
    let mut trace = Trace::open(&path).unwrap();
    for (command, label) in [
        (Command::ListCases, "list_cases"),
        (
            Command::PreviewTopology {
                edit_id: "private-review".into(),
                edit: TopologyEdit::Bind {
                    stream_id: "private-stream".into(),
                    source: TopologyPort {
                        unit_id: "private-id".into(),
                        port: "private-port".into(),
                    },
                    sink: None,
                },
            },
            "preview_topology",
        ),
        (
            Command::ConfirmTopology {
                preview_id: "private-preview".into(),
            },
            "confirm_topology",
        ),
        (
            Command::CancelTopology {
                preview_id: "private-preview".into(),
            },
            "cancel_topology",
        ),
        (
            Command::ConfirmFeedReview {
                review_id: "private-feed-review".into(),
            },
            "confirm_feed_review",
        ),
        (
            Command::ResolveUpgrade {
                upgrade_id: "private-upgrade".into(),
                confirm: true,
            },
            "resolve_upgrade",
        ),
        (
            Command::Redo {
                redo_id: "private-redo".into(),
            },
            "redo",
        ),
        (
            Command::PlaceUnit {
                place_id: "private-review".into(),
                kind: radishflow_studio::pr76_workbench::PlacementKind::Valve,
                x: 1827.125,
                y: -1.,
            },
            "place_unit",
        ),
        (
            Command::MoveUnit {
                edit_id: "private-review".into(),
                unit_id: "private-id".into(),
                x: 1827.125,
                y: 0.,
            },
            "move_unit",
        ),
        (
            Command::SetViewport {
                edit_id: "private-review".into(),
                viewport: Some(radishflow_studio::pr76_workbench::CanvasViewport {
                    x: 1827.125,
                    y: 2.,
                    zoom: 1.,
                }),
            },
            "set_viewport",
        ),
        (
            Command::CreateBlankCase {
                name: "私人案例".into(),
            },
            "create_blank_case",
        ),
        (
            Command::CreateCase {
                name: "私人案例".into(),
            },
            "create_case",
        ),
        (
            Command::OpenCase {
                case_id: "private-id".into(),
                preview_id: "private-review".into(),
            },
            "open_case",
        ),
        (
            Command::PreviewFork {
                case_id: "private-id".into(),
                preview_id: "private-review".into(),
            },
            "preview_fork",
        ),
        (
            Command::ForkCase {
                fork_id: "private-fork".into(),
                snapshot_id: "private-snapshot".into(),
                name: "私人复刻".into(),
            },
            "fork_case",
        ),
        (
            Command::PreviewExport {
                case_id: "private-id".into(),
                preview_id: "private-review".into(),
            },
            "preview_export",
        ),
        (
            Command::ChooseExport {
                export_id: "private-review".into(),
                snapshot_id: "private-snapshot".into(),
                disclose: true,
            },
            "choose_export",
        ),
        (
            Command::ConfirmExport {
                confirmation_id: "private-review".into(),
            },
            "confirm_export",
        ),
        (Command::InspectDelivery, "inspect_delivery"),
        (Command::InspectImport, "inspect_import"),
        (
            Command::PrepareImport {
                inspection_id: "private-review".into(),
                name: "私人案例".into(),
                another: true,
            },
            "prepare_import",
        ),
        (
            Command::ConfirmImport {
                confirmation_id: "private-review".into(),
            },
            "confirm_import",
        ),
        (Command::DismissDelivery, "dismiss_delivery"),
        (Command::CloseCase, "close_case"),
        (
            Command::CompareModelVersions {
                left_id: "private-snapshot".into(),
                right_id: "current".into(),
            },
            "compare_model_versions",
        ),
        (
            Command::FreezeModelVersion {
                version_id: "private-id".into(),
                name: "私人版本".into(),
                note: "私人说明".into(),
                confirm_upgrade: true,
            },
            "freeze_model_version",
        ),
        (
            Command::ContinueModelVersion {
                version_id: "private-id".into(),
                snapshot_id: "private-snapshot".into(),
                choice: radishflow_studio::pr76_workbench::BranchChoice::Keep,
                confirm_upgrade: true,
            },
            "continue_model_version",
        ),
        (
            Command::SaveVersion {
                save_id: "1".into(),
                name: "私人版本".into(),
                note: "私人说明".into(),
            },
            "save_version",
        ),
        (
            Command::ContinueVersion {
                save_id: "2".into(),
                snapshot_id: "private-snapshot".into(),
                choice: radishflow_studio::pr76_workbench::BranchChoice::Keep,
            },
            "continue_version",
        ),
    ] {
        let req = request("2", "1", "3", command);
        trace.received(&Message::Request(req, Some(Instant::now())));
        assert!(matches!(trace.rows.last(), Some(Row::Request { action, .. }) if *action == label));
        let mut web = json!({"page":"1","rows":[{"us":1,"event":"invoke","action":label}],"pending":0,"dropped":0});
        assert!(WebTrace::parse(&web.to_string(), 1).is_some());
        web["rows"][0]["caseId"] = json!("private-id");
        assert!(WebTrace::parse(&web.to_string(), 1).is_none());
    }
    trace.write(false, 0, None).unwrap();
    let output = fs::read_to_string(path).unwrap();
    for secret in [
        "私人案例",
        "1827.125",
        "private-id",
        "private-review",
        "private-stream",
        "private-port",
        "private-preview",
        "private-redo",
        "private-feed-review",
        "private-upgrade",
        "私人版本",
        "私人说明",
        "private-snapshot",
        "private-fork",
        "私人复刻",
    ] {
        assert!(!output.contains(secret));
    }
}

#[test]
fn abnormal_exit_never_finishes_or_overwrites_and_metadata_omits_input() {
    let tmp = PropertyPackageCacheRoot::temporary("trace-file").unwrap();
    let path = tmp.path().join("sample");
    assert!(Trace::open(Path::new("relative.jsonl")).is_err());
    drop(Trace::open(&path).unwrap());
    assert_eq!(fs::metadata(&path).unwrap().len(), 0);
    fs::write(&path, b"original").unwrap();
    assert_eq!(
        Trace::open(&path).err().unwrap().kind(),
        std::io::ErrorKind::AlreadyExists
    );
    assert_eq!(fs::read(path).unwrap(), b"original");
    let path = tmp.path().join("private");
    let mut t = Trace::open(&path).unwrap();
    let input = request(
        "not-a-token",
        "/private/example",
        "secret",
        Command::UpdateDraft {
            draft_id: "draft-secret".into(),
            field: FieldKey::HeaterDuty,
            text: "秘密文本".into(),
        },
    );
    t.received(&Message::Request(input, Some(Instant::now())));
    t.write(false, 0, None).unwrap();
    let out = fs::read_to_string(path).unwrap();
    assert!(out.contains("update_draft"));
    for value in ["secret", "秘密文本", "/private/", "not-a-token"] {
        assert!(!out.contains(value));
    }
}
