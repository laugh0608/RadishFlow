//! Opt-in, per-window observations. Never retain input text, document data or
//! the capability to accept a result. Timestamps share one monotonic origin.
use super::*;
use rf_app::FlowRunId;
use serde::Serialize;
use std::{
    fs::File,
    io::{self, BufWriter, Write},
    path::Path,
    time::Instant,
};

const LIMIT: usize = 32_768;

#[derive(Serialize)]
struct Record {
    ns: u128,
    batch: u64,
    pass: usize,
    run: Option<u64>,
    #[serde(flatten)]
    event: Event,
}

#[derive(Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
enum Event {
    Input {
        native_hook: bool,
        enter: bool,
        text: bool,
        pointer: bool,
    },
    Applied,
    Dispatch {
        phase: Phase,
    },
    Joined {
        phase: Phase,
        start_ns: u128,
        end_ns: u128,
    },
    SpawnFailed,
    Panicked,
    CancelRequested,
    Revoked,
    Rejected,
    Failed,
    Accepted,
    Invalidated,
    Resumed,
    Output {
        outlets: Outlets,
        primary: Option<PrimaryButton>,
    },
}

#[derive(Clone, Copy, Serialize)]
struct PrimaryButton {
    cancelling: bool,
    resume_enabled: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum Phase {
    Solve,
    Verify,
}

fn phase(verifying: bool) -> Phase {
    if verifying {
        Phase::Verify
    } else {
        Phase::Solve
    }
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
enum Outlets {
    Unobserved,
    Placeholders,
    Readings,
}

pub(in crate::studio_gui_shell) struct Trace {
    file: File,
    origin: Instant,
    rows: Vec<Record>,
    dropped: usize,
    input_at: Option<Instant>,
    batch: u64,
    pass: usize,
    run: u64,
    attempt: Option<FlowRunId>,
    revoked: bool,
    accepted: Option<ResultId>,
    outlets: Outlets,
    drawn_run: Option<u64>,
    primary: Option<PrimaryButton>,
}

impl Trace {
    pub(in crate::studio_gui_shell) fn open(path: &Path) -> io::Result<Box<Self>> {
        if !path.is_absolute() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "expected an absolute path",
            ));
        }
        let file = File::create_new(path)?;
        Ok(Box::new(Self {
            file,
            origin: Instant::now(),
            rows: Vec::with_capacity(LIMIT),
            dropped: 0,
            input_at: None,
            batch: 0,
            pass: 0,
            run: 0,
            attempt: None,
            revoked: false,
            accepted: None,
            outlets: Outlets::Unobserved,
            drawn_run: None,
            primary: None,
        }))
    }

    fn record(&mut self, at: Instant, run: Option<u64>, event: Event) {
        if self.rows.len() == LIMIT {
            self.dropped += 1;
            return;
        }
        self.rows.push(Record {
            ns: at.duration_since(self.origin).as_nanos(),
            batch: self.batch,
            pass: self.pass,
            run,
            event,
        });
    }

    fn mark(&mut self, event: Event) {
        self.record(Instant::now(), Some(self.run), event);
    }

    pub(in crate::studio_gui_shell) fn raw_input(&mut self) {
        self.input_at = Some(Instant::now());
    }

    pub(super) fn begin_pass(&mut self, ctx: &egui::Context, editing: bool) {
        self.outlets = Outlets::Unobserved;
        self.drawn_run = None;
        self.primary = None;
        self.pass = ctx.output(|o| o.num_completed_passes) + 1;
        if self.pass != 1 {
            // An end-pass callback can request another pass after App::update.
            // Keep its input and lifecycle events but replace the discarded UI.
            if self
                .rows
                .last()
                .is_some_and(|r| r.batch == self.batch && matches!(r.event, Event::Output { .. }))
            {
                self.rows.pop();
            }
            return;
        }
        self.batch += 1;
        let hook = self.input_at.take();
        if !editing {
            return;
        }
        let at = hook.unwrap_or_else(Instant::now);
        ctx.input(|input| {
            use egui::Event::*;
            let events = &input.raw.events;
            if !events.is_empty() {
                self.record(
                    at,
                    None,
                    Event::Input {
                        native_hook: hook.is_some(),
                        enter: events.iter().any(|e| {
                            matches!(
                                e,
                                Key {
                                    key: egui::Key::Enter,
                                    pressed: true,
                                    repeat: false,
                                    ..
                                }
                            )
                        }),
                        text: events
                            .iter()
                            .any(|e| matches!(e, Text(_) | Paste(_) | Ime(_))),
                        pointer: events.iter().any(|e| matches!(e, PointerButton { .. })),
                    },
                );
            }
        });
    }

    pub(in crate::studio_gui_shell) fn applied(&mut self) {
        self.record(Instant::now(), None, Event::Applied);
    }

    pub(super) fn dispatch(&mut self, job: &Job) {
        if self.attempt.as_ref() != Some(job.run_id()) {
            self.run += 1;
            self.attempt = Some(job.run_id().clone());
            self.revoked = false;
        }
        self.mark(Event::Dispatch {
            phase: phase(job.verifying()),
        });
    }

    pub(super) fn joined(&mut self, verifying: bool, (start, end): (Instant, Instant)) {
        self.mark(Event::Joined {
            phase: phase(verifying),
            start_ns: start.duration_since(self.origin).as_nanos(),
            end_ns: end.duration_since(self.origin).as_nanos(),
        });
    }

    pub(super) fn observe(&mut self, session: &EditSession) {
        if self.attempt.is_some() && !self.revoked && self.attempt.as_ref() != session.pending() {
            self.revoked = true;
            self.mark(Event::Revoked);
        }
        if self.accepted.is_some() && self.accepted != session.state().result_id {
            self.accepted = None;
            self.mark(Event::Invalidated);
        }
    }

    pub(super) fn collected(
        &mut self,
        session: &EditSession,
        attempt: &Attempt,
        load_failed: bool,
    ) {
        self.attempt = None;
        if self.revoked || attempt.is_cancelled() {
            self.mark(Event::Rejected);
        } else if load_failed || session.state().failure.is_some() {
            self.mark(Event::Failed);
        } else if let Some(result) = session.state().result_id {
            self.accepted = Some(result);
            self.mark(Event::Accepted);
        } else {
            self.mark(Event::Rejected);
        }
    }

    pub(super) fn worker_failed(&mut self, spawned: bool) {
        self.attempt = None;
        self.mark(if spawned {
            Event::Panicked
        } else {
            Event::SpawnFailed
        });
    }

    pub(super) fn cancel_requested(&mut self) {
        self.mark(Event::CancelRequested);
    }

    pub(super) fn resumed(&mut self) {
        self.record(Instant::now(), None, Event::Resumed);
    }

    // Only the paired, unclipped summary labels qualify. Take their identity
    // during layout, before the end-of-pass poll can accept a newer result.
    pub(super) fn summary(&mut self, result: Option<ResultId>) {
        self.outlets = match result {
            Some(id) if self.accepted == Some(id) => Outlets::Readings,
            None => Outlets::Placeholders,
            _ => Outlets::Unobserved,
        };
        self.drawn_run = matches!(self.outlets, Outlets::Readings).then_some(self.run);
    }

    pub(super) fn controls(&mut self, cancelling: bool, resume_enabled: bool) {
        self.primary = Some(PrimaryButton {
            cancelling,
            resume_enabled,
        });
    }

    pub(super) fn output(&mut self) {
        self.record(
            Instant::now(),
            self.drawn_run,
            Event::Output {
                outlets: self.outlets,
                primary: self.primary,
            },
        );
    }

    // Only a normal on_exit writes a footer. A GUI panic drops the empty file.
    pub(super) fn finish(self) -> io::Result<()> {
        let mut out = BufWriter::new(self.file);
        for row in &self.rows {
            serde_json::to_writer(&mut out, row)?;
            writeln!(out)?;
        }
        let end = serde_json::json!({
            "event": "end", "records": self.rows.len(), "dropped": self.dropped,
            "in_flight": self.attempt.is_some()
        });
        serde_json::to_writer(&mut out, &end)?;
        writeln!(out)?;
        out.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abnormal_drop_and_truncation_cannot_look_like_a_complete_sample() {
        let root = radishflow_studio::PropertyPackageCacheRoot::temporary("pr76-trace").unwrap();
        let dir = root.path().canonicalize().unwrap();
        let aborted = dir.join("aborted.jsonl");
        drop(Trace::open(&aborted).unwrap());
        assert_eq!(std::fs::metadata(aborted).unwrap().len(), 0);
        let path = dir.join("full.jsonl");
        let mut trace = Trace::open(&path).unwrap();
        for _ in 0..LIMIT + 2 {
            trace.applied();
        }
        assert_eq!(trace.rows.len(), LIMIT);
        trace.finish().unwrap();
        let data = std::fs::read_to_string(path).unwrap();
        assert_eq!(data.lines().count(), LIMIT + 1);
        let end: serde_json::Value = serde_json::from_str(data.lines().last().unwrap()).unwrap();
        assert_eq!(end["records"], LIMIT);
        assert_eq!(end["dropped"], 2);
    }
}
