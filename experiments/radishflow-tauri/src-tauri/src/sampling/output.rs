use super::{
    LIMIT, Phase, Row, State, Trace, id,
    web::{WebRow, WebTrace},
};
use serde::Serialize;
use serde_json::json;
use std::{
    collections::BTreeMap,
    fs::{File, OpenOptions},
    io::{self, BufWriter, Write},
    path::Path,
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use tauri::WebviewWindow;

impl Trace {
    pub(crate) fn configured(smoke: bool) -> Option<Self> {
        let path = std::env::var_os("RADISHFLOW_TAURI_TRACE")?;
        if smoke {
            eprintln!("workbench trace disabled during native-smoke");
            return None;
        }
        match Self::open(Path::new(&path)) {
            Ok(trace) => Some(trace),
            Err(e) => {
                eprintln!("workbench trace disabled: {e}");
                None
            }
        }
    }

    pub(super) fn open(path: &Path) -> io::Result<Self> {
        if !path.is_absolute() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "expected an absolute path",
            ));
        }
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        Ok(Self {
            file: options.open(path)?,
            origin: Instant::now(),
            rows: Vec::with_capacity(LIMIT),
            dropped: 0,
            page: 0,
            reloaded: false,
            state: State::default(),
        })
    }

    // Only after the Workbench has drained. The final invoke may be acknowledged
    // after the close reply. Never wait for the callback on the main thread.
    pub(crate) fn finish(
        self,
        window: &WebviewWindow,
        page: &AtomicU64,
        closed: bool,
    ) -> io::Result<()> {
        let mut web = None;
        let deadline = Instant::now() + Duration::from_secs(1);
        if closed && self.page != 0 {
            let mut pause = Duration::from_millis(10);
            while Instant::now() < deadline {
                let (tx, rx) = mpsc::sync_channel(1);
                // Normalize omitted optional properties before crossing WKWebView.
                let js = "JSON.parse(JSON.stringify(window.__RF_READ_TRACE__?.() ?? null))";
                if window
                    .eval_with_callback(js, move |raw| {
                        // A timed-out or superseded callback has no receiver.
                        let _ = tx.try_send(raw);
                    })
                    .is_err()
                {
                    break;
                }
                let Ok(raw) = rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
                else {
                    break;
                };
                web = WebTrace::parse(&raw, self.page);
                if !web.as_ref().is_some_and(|w| self.needs_more(w)) {
                    break;
                }
                std::thread::sleep(pause.min(deadline.saturating_duration_since(Instant::now())));
                pause = (pause * 2).min(Duration::from_millis(100));
            }
        }
        let current = page.load(Ordering::Acquire);
        self.write(closed, current, web.as_ref())
    }

    // A poll can send Closed after the last command was fully acknowledged.
    // The page cannot count that queued delivery as an outstanding invoke.
    pub(super) fn needs_more(&self, web: &WebTrace) -> bool {
        if self.reloaded
            || self.dropped != 0
            || web.dropped != 0
            || web
                .rows
                .iter()
                .any(|r| matches!(r.event.as_str(), "disconnected" | "invoke_error"))
        {
            return false;
        }
        let sent = self
            .rows
            .iter()
            .filter(|r| matches!(r, Row::Reply { sent: true, .. }))
            .count();
        web.pending != 0 || web.rows.iter().filter(|r| r.event == "arrival").count() < sent
    }

    pub(super) fn write(
        self,
        closed: bool,
        current: u64,
        web: Option<&WebTrace>,
    ) -> io::Result<()> {
        let page_changed = self.reloaded || self.page != current;
        let in_flight = !closed || self.state.phase != Some(Phase::Closed);
        let matched = web.is_some_and(|w| aligned(&self.rows, w));
        let complete = !page_changed
            && !in_flight
            && self.dropped == 0
            && matched
            && web.is_some_and(|w| w.pending == 0 && w.dropped == 0);
        let mut out = BufWriter::new(self.file);
        line(
            &mut out,
            &json!({
                "event":"start", "format":1, "pid":std::process::id(),
                "page":self.page, "host_clock":"ns", "web_clock":"us"
            }),
        )?;
        for row in &self.rows {
            line(&mut out, row)?;
        }
        if let Some(web) = web {
            for row in &web.rows {
                line(&mut out, row)?;
            }
        } else {
            eprintln!("workbench trace: missing or invalid page sample");
        }
        line(
            &mut out,
            &json!({
                "event":"end", "complete":complete, "matched":matched,
                "host_records":self.rows.len(), "host_dropped":self.dropped,
                "web_records":web.map(|w| w.rows.len()), "web_dropped":web.map(|w| w.dropped),
                "web_pending":web.map(|w| w.pending), "page_changed":page_changed,
                "in_flight":in_flight
            }),
        )?;
        out.flush()
    }
}

fn line(out: &mut BufWriter<File>, row: &impl Serialize) -> io::Result<()> {
    serde_json::to_writer(&mut *out, row)?;
    writeln!(out)
}

fn scope(row: &WebRow) -> (Option<u64>, Option<u64>, Option<u64>) {
    (
        row.view.as_deref().and_then(id),
        row.session.as_deref().and_then(id),
        row.request.as_deref().and_then(id),
    )
}

// Each channel is ordered. An invoke acknowledgement, however, may arrive
// after a subsequent request, so match it by identity rather than position.
fn aligned(rows: &[Row], web: &WebTrace) -> bool {
    let mut calls = web.rows.iter().filter(|row| row.event == "invoke");
    let mut arrivals = web.rows.iter().filter(|row| row.event == "arrival");
    let mut pending = BTreeMap::new();
    for row in &web.rows {
        match row.event.as_str() {
            "invoke" => {
                if row.request.is_none()
                    || row.bytes.is_none_or(|n| n == 0)
                    || pending
                        .insert(scope(row), (row.action.as_deref(), row.channel))
                        .is_some()
                {
                    return false;
                }
            }
            "invoke_ok" => {
                if pending.remove(&scope(row)) != Some((row.action.as_deref(), row.channel)) {
                    return false;
                }
            }
            "invoke_error" | "disconnected" => return false,
            _ => {}
        }
    }
    let mut index = 0;
    for row in rows {
        match row {
            Row::Request {
                channel,
                view,
                session,
                request,
                action,
                ..
            } => {
                let Some(call) = calls.next() else {
                    return false;
                };
                if scope(call) != (*view, *session, *request)
                    || call.action.as_deref() != Some(*action)
                    || call.channel != channel.map(u64::from)
                {
                    return false;
                }
            }
            Row::Reply {
                view,
                session,
                request,
                seq,
                sent,
                channel,
                payload,
                ..
            } => {
                let Some(arrival) = arrivals.next() else {
                    return false;
                };
                if !sent
                    || channel.is_none()
                    || payload.is_none_or(|p| p.index != index)
                    || arrival.channel != channel.map(u64::from)
                    || arrival.seq != Some(*seq)
                    || scope(arrival) != (*view, *session, *request)
                {
                    return false;
                }
                index += 1;
            }
            _ => {}
        }
    }
    index > 0 && pending.is_empty() && calls.next().is_none() && arrivals.next().is_none()
}
