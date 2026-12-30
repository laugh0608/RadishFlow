//! The receiver owns the only mutable Workbench. WebView replacement drops
//! just the subscription. No UI event waits for a picker, solver or writer.
use crate::host::{self, Host, Message};
use crate::sampling::{Source, Trace};
use radishflow_studio::{
    PropertyPackageCacheRoot,
    pr76_workbench::{Command, Diagnostic, Outcome, PROTOCOL_VERSION, Reply, Request, Workbench},
};
use std::{
    sync::{
        atomic::Ordering,
        mpsc::{Receiver, RecvTimeoutError},
    },
    time::Duration,
};
use tauri::{Manager, WebviewWindow, ipc::Channel};

struct Subscription {
    id: String,
    channel: Channel<Reply>,
}

fn detach(workbench: &mut Workbench, view: &mut Option<Subscription>) {
    if let Some(old) = view.take() {
        workbench.disconnect(&old.id);
    }
}

fn publish(
    workbench: &mut Workbench,
    view: &mut Option<Subscription>,
    reply: Reply,
    trace: &mut Option<Trace>,
    source: Source,
) {
    let channel = view
        .as_ref()
        .filter(|s| s.id == reply.view_id)
        .map(|s| &s.channel);
    let result = match (trace, channel) {
        (Some(trace), target) => trace.publish(source, target, reply),
        (None, Some(target)) => target.send(reply),
        (None, None) => return,
    };
    if let Err(error) = result {
        eprintln!("workbench channel disconnected: {error}");
        detach(workbench, view);
    }
}

fn attach(workbench: &mut Workbench) -> Reply {
    workbench.dispatch(Request {
        protocol_version: PROTOCOL_VERSION,
        request_id: "1".into(),
        session_id: String::new(),
        view_id: String::new(),
        action: Command::AttachWorkbench,
    })
}

pub fn run(
    window: WebviewWindow,
    rx: Receiver<Message>,
    copy: PropertyPackageCacheRoot,
    mut trace: Option<Trace>,
) {
    let host = window.state::<Host>();
    let mut workbench = if host.smoke {
        Workbench::new(copy.path().to_owned())
    } else {
        Workbench::with_saved_copies(copy.path().to_owned())
    };
    let mut view = None;
    #[cfg(all(feature = "native-smoke", debug_assertions))]
    let mut probe = host.smoke.then(crate::smoke::Cancellation::default);
    while !workbench.is_closed() {
        let message = rx.recv_timeout(Duration::from_millis(10));
        if let (Some(trace), Ok(message)) = (&mut trace, &message) {
            trace.received(message);
        }
        let reply = match message {
            Ok(Message::Loading) => {
                detach(&mut workbench, &mut view);
                None
            }
            Ok(Message::Attach(page, channel, _)) => {
                if view.is_some() || page != host.page.load(Ordering::Acquire) {
                    continue;
                }
                let reply = attach(&mut workbench);
                view = Some(Subscription {
                    id: reply.view_id.clone(),
                    channel,
                });
                Some(reply)
            }
            Ok(Message::Request(request, _)) => Some(workbench.dispatch(request)),
            Ok(Message::SavedPicked(ticket, selection)) => {
                workbench.finish_saved_picker(ticket, selection)
            }
            Ok(Message::Picked(ticket, selection)) => {
                let invalid = selection.as_ref().err().copied();
                let mut reply = workbench.finish_picker(ticket, selection.ok().flatten());
                if let (Some(message), Some(r)) = (invalid, &mut reply)
                    && r.request_id.is_some()
                    && r.outcome == Outcome::Cancelled
                {
                    r.outcome = Outcome::Rejected;
                    r.diagnostic = Some(Diagnostic {
                        code: "studio.pr76.sample_access".into(),
                        message: message.into(),
                        unit_ids: vec![],
                        stream_ids: vec![],
                        component_ids: vec![],
                    });
                }
                reply
            }
            #[cfg(all(feature = "native-smoke", debug_assertions))]
            Ok(Message::StopSmoke) => break,
            Ok(Message::Close) => workbench.request_close(),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        if let Some(reply) = reply {
            #[cfg(all(feature = "native-smoke", debug_assertions))]
            if let Some(probe) = &mut probe {
                probe.observe(&reply);
            }
            if host.smoke {
                eprintln!(
                    "[native-smoke] view={} seq={} request={:?} {:?}",
                    reply.view_id, reply.sequence, reply.request_id, reply.outcome
                );
            }
            publish(
                &mut workbench,
                &mut view,
                reply,
                &mut trace,
                Source::Immediate,
            );
        }
        if let Some(ticket) = workbench.take_picker() {
            if ticket.is_saved_copy() {
                host::choose_saved(&window, copy.path(), ticket);
            } else {
                host::preview_bundled(&window, workbench.package_directory(), ticket);
            }
        }
        #[cfg(all(feature = "native-smoke", debug_assertions))]
        if probe.as_ref().is_some_and(|p| p.hold_poll()) {
            continue;
        }
        if let Some(reply) = workbench.poll() {
            #[cfg(all(feature = "native-smoke", debug_assertions))]
            if let Some(probe) = &mut probe {
                probe.observe(&reply);
            }
            publish(&mut workbench, &mut view, reply, &mut trace, Source::Poll);
        }
    }
    let closed = workbench.is_closed();
    drop(workbench);
    drop(copy);
    if let Some(trace) = trace
        && let Err(error) = trace.finish(&window, &host.page, closed)
    {
        eprintln!("workbench trace write failed: {error}");
    }
    host.drained.store(true, Ordering::Release);
    if host.smoke {
        eprintln!("[native-smoke] drained");
    }
    window.app_handle().exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample;

    #[test]
    fn old_view_cannot_act_after_a_reload() {
        let copy = sample::prepare(None).unwrap();
        let mut w = Workbench::new(copy.path().into());
        let first = attach(&mut w);
        assert!(w.disconnect(&first.view_id));
        let second = attach(&mut w);
        assert_ne!(first.view_id, second.view_id);
        assert_eq!(first.session_id, second.session_id);
        let request = Request {
            protocol_version: PROTOCOL_VERSION,
            request_id: "2".into(),
            session_id: first.session_id,
            view_id: first.view_id,
            action: Command::OpenSampleCopy,
        };
        assert_eq!(w.dispatch(request).outcome, Outcome::Rejected);
    }

    #[test]
    fn paths_are_not_workbench_arguments() {
        let request = serde_json::json!({
            "protocolVersion": 1, "requestId": "2", "sessionId": "1", "viewId": "2",
            "action": { "command": "open_sample_copy" }, "path": "other"
        });
        assert!(serde_json::from_value::<Request>(request).is_err());
        let saved = serde_json::json!({
            "protocolVersion": 1, "requestId": "2", "sessionId": "1", "viewId": "2",
            "action": { "command": "open_saved_copy" }
        });
        let request: Request = serde_json::from_value(saved.clone()).unwrap();
        assert!(matches!(request.action, Command::OpenSavedCopy));
        for field in ["path", "payload"] {
            let mut injected = saved.clone();
            injected["action"][field] = serde_json::json!({"path": "other"});
            assert!(serde_json::from_value::<Request>(injected).is_err());
        }
    }
}
