use super::*;
use crate::studio_gui_driver::layout_scope_window_id;

impl StudioGuiPlatformHost {
    /// Keep the existing runtime command and canvas refresh. Only the shared
    /// session can turn a reviewed draft into a checked specification.
    pub fn apply_pr76_draft(
        &mut self,
        session: &mut crate::pr76_edit_session::EditSession,
        access: crate::flow_actions::FlowEditAccess,
        binding: Option<&crate::pr76_edit_session::binding::Binding>,
        request: crate::pr76_edit_session::specs::Submission,
    ) -> RfResult<bool> {
        let (unit, expected, spec) = session.drafts.checked_submission(
            &self.modeling_inputs().workspace,
            access,
            binding,
            request,
        )?;
        let reply =
            self.background_run_action(crate::StudioBackgroundRunAction::EditPr76Specification {
                access,
                expected: Box::new(expected),
                unit: unit.clone(),
                spec: Box::new(spec),
            })?;
        Ok(session.finish_submission(&unit, reply.changed))
    }

    pub fn dispatch_event(&mut self, event: StudioGuiEvent) -> RfResult<StudioGuiPlatformDispatch> {
        let dispatch = self.driver.dispatch_event(event)?;
        let native_timer_request = self.plan_native_timer_request();
        let dispatch = self.enrich_driver_dispatch(dispatch, native_timer_request);
        self.record_dispatch_activity(
            &dispatch.outcome,
            dispatch.native_timer_request.as_ref(),
            dispatch.snapshot.runtime.log_entries.last(),
        );
        Ok(dispatch)
    }

    pub fn dispatch_event_and_execute_platform_timer(
        &mut self,
        event: StudioGuiEvent,
        executor: &mut impl StudioGuiPlatformTimerExecutor,
    ) -> RfResult<StudioGuiPlatformExecutedDispatch> {
        let outcome = self.driver.dispatch_event_outcome(&event)?;
        let native_timer_request = self.plan_native_timer_request();
        let snapshot = self.driver.snapshot();
        self.record_dispatch_activity(
            &outcome,
            native_timer_request.as_ref(),
            snapshot.runtime.log_entries.last(),
        );
        let timer_execution =
            self.execute_platform_timer_request(native_timer_request.as_ref(), executor)?;
        self.record_timer_execution_activity(&timer_execution);
        // Timer acknowledgements update platform presentation only. Project the window once,
        // with the final timer status and activity, from this dispatch's workspace snapshot.
        let snapshot = self.enrich_snapshot(snapshot);
        let window = snapshot.window_model_for_window(layout_scope_window_id(&outcome));
        let (ui_commands, canvas) = self.driver.commands_and_canvas(&outcome, &snapshot);
        Ok(StudioGuiPlatformExecutedDispatch {
            dispatch: StudioGuiPlatformDispatch {
                event,
                outcome: *outcome,
                state: snapshot.app_host_state.clone(),
                command_registry: snapshot.command_registry.clone(),
                snapshot,
                window,
                ui_commands,
                canvas,
                native_timer_request,
            },
            timer_execution,
        })
    }

    pub fn dispatch_native_timer_elapsed(
        &mut self,
        window_id: Option<StudioWindowHostId>,
        handle_id: crate::StudioWindowNativeTimerHandleId,
    ) -> RfResult<StudioGuiPlatformDispatch> {
        self.dispatch_event(StudioGuiEvent::NativeTimerElapsed {
            window_id,
            handle_id,
        })
    }

    pub fn dispatch_due_native_timer_events(
        &mut self,
        now: SystemTime,
    ) -> RfResult<Vec<StudioGuiPlatformDispatch>> {
        Ok(self.dispatch_due_native_timer_events_batch(now)?.dispatches)
    }

    pub fn dispatch_due_native_timer_events_batch(
        &mut self,
        now: SystemTime,
    ) -> RfResult<StudioGuiPlatformDueTimerDrain> {
        let due_dispatches = self.driver.drain_due_native_timer_events(now)?;
        let mut platform_dispatches = Vec::with_capacity(due_dispatches.len());
        for dispatch in due_dispatches {
            let native_timer_request = self.plan_native_timer_request();
            platform_dispatches.push(self.enrich_driver_dispatch(dispatch, native_timer_request));
        }
        Ok(StudioGuiPlatformDueTimerDrain {
            now,
            dispatches: platform_dispatches,
            snapshot: self.snapshot(),
            next_native_timer_schedule: self.current_schedule.clone(),
        })
    }

    pub fn dispatch_due_native_timer_events_and_execute_platform_timers(
        &mut self,
        now: SystemTime,
        executor: &mut impl StudioGuiPlatformTimerExecutor,
    ) -> RfResult<Vec<StudioGuiPlatformExecutedDispatch>> {
        Ok(self
            .drain_due_native_timer_events_and_execute_platform_timers(now, executor)?
            .dispatches)
    }

    pub fn drain_due_native_timer_events_and_execute_platform_timers(
        &mut self,
        now: SystemTime,
        executor: &mut impl StudioGuiPlatformTimerExecutor,
    ) -> RfResult<StudioGuiPlatformExecutedDueTimerDrain> {
        let due_dispatches = self.dispatch_due_native_timer_events(now)?;
        let mut executed_dispatches = Vec::with_capacity(due_dispatches.len());
        for dispatch in due_dispatches {
            executed_dispatches.push(self.execute_platform_dispatch(dispatch, executor)?);
        }
        Ok(StudioGuiPlatformExecutedDueTimerDrain {
            now,
            dispatches: executed_dispatches,
            snapshot: self.snapshot(),
            next_native_timer_schedule: self.current_schedule.clone(),
        })
    }

    fn plan_native_timer_request(&mut self) -> Option<StudioGuiPlatformTimerRequest> {
        let next_schedule = self.driver.native_timer_runtime().next_schedule();
        let previous_schedule =
            std::mem::replace(&mut self.current_schedule, next_schedule.clone());
        plan_platform_timer_request(previous_schedule, next_schedule)
    }

    fn enrich_driver_dispatch(
        &self,
        dispatch: StudioGuiDriverDispatch,
        native_timer_request: Option<StudioGuiPlatformTimerRequest>,
    ) -> StudioGuiPlatformDispatch {
        StudioGuiPlatformDispatch {
            event: dispatch.event,
            outcome: dispatch.outcome,
            snapshot: self.enrich_snapshot(dispatch.snapshot),
            window: self.enrich_window(dispatch.window),
            state: dispatch.state,
            ui_commands: dispatch.ui_commands,
            command_registry: dispatch.command_registry,
            canvas: dispatch.canvas,
            native_timer_request,
        }
    }

    fn record_dispatch_activity(
        &mut self,
        outcome: &StudioGuiDriverOutcome,
        native_timer_request: Option<&StudioGuiPlatformTimerRequest>,
        latest_app_log: Option<&AppLogEntry>,
    ) {
        if matches!(
            outcome,
            StudioGuiDriverOutcome::HostCommand(
                crate::StudioGuiHostCommandOutcome::UiCommandDispatched(
                    crate::StudioGuiHostUiCommandDispatchResult::IgnoredDisabled { .. }
                )
            )
        ) {
            return;
        }
        self.push_activity_line(format_platform_dispatch_activity(
            outcome,
            native_timer_request,
        ));
        let Some(entry) = self.platform_log_entries.last().or(latest_app_log) else {
            return;
        };
        if self.last_console_app_log.as_ref() == Some(entry) {
            return;
        }
        let line = format!(
            "app log {}: {}",
            format_app_log_level(entry.level),
            entry.message
        );
        self.last_console_app_log = Some(entry.clone());
        self.push_activity_line(line);
    }
}

fn format_app_log_level(level: AppLogLevel) -> &'static str {
    match level {
        AppLogLevel::Info => "info",
        AppLogLevel::Warning => "warn",
        AppLogLevel::Error => "error",
    }
}

fn format_platform_dispatch_activity(
    outcome: &StudioGuiDriverOutcome,
    native_timer_request: Option<&StudioGuiPlatformTimerRequest>,
) -> String {
    let summary = match outcome {
        StudioGuiDriverOutcome::HostCommand(crate::StudioGuiHostCommandOutcome::WindowOpened(
            opened,
        )) => format!(
            "window opened #{}/{}-{}",
            opened.registration.window_id,
            match opened.registration.role {
                crate::StudioWindowHostRole::EntitlementTimerOwner => "owner",
                crate::StudioWindowHostRole::Observer => "observer",
            },
            opened.registration.layout_slot
        ),
        StudioGuiDriverOutcome::HostCommand(
            crate::StudioGuiHostCommandOutcome::WindowDispatched(dispatch),
        ) => format!("window dispatch #{}", dispatch.target_window_id),
        StudioGuiDriverOutcome::HostCommand(
            crate::StudioGuiHostCommandOutcome::LifecycleDispatched(lifecycle),
        ) => format!("lifecycle {:?}", lifecycle.event),
        StudioGuiDriverOutcome::HostCommand(
            crate::StudioGuiHostCommandOutcome::UiCommandDispatched(result),
        ) => match result {
            crate::StudioGuiHostUiCommandDispatchResult::Executed(dispatch) => {
                format!("command dispatch #{}", dispatch.target_window_id)
            }
            crate::StudioGuiHostUiCommandDispatchResult::ExecutedCanvasInteraction {
                command_id,
                target_window_id,
                ..
            }
            | crate::StudioGuiHostUiCommandDispatchResult::ExecutedCanvasUnitLayoutMove {
                command_id,
                target_window_id,
                ..
            } => match target_window_id {
                Some(window_id) => format!("command {command_id} -> #{window_id}"),
                None => format!("command {command_id}"),
            },
            crate::StudioGuiHostUiCommandDispatchResult::IgnoredDisabled {
                command_id,
                detail,
                ..
            } => format!("command disabled {command_id}: {detail}"),
            crate::StudioGuiHostUiCommandDispatchResult::IgnoredMissing { command_id, .. } => {
                format!("command missing {command_id}")
            }
        },
        StudioGuiDriverOutcome::HostCommand(
            crate::StudioGuiHostCommandOutcome::InspectorDraftUpdated(dispatch),
        ) => format!("inspector draft update #{}", dispatch.target_window_id),
        StudioGuiDriverOutcome::HostCommand(
            crate::StudioGuiHostCommandOutcome::InspectorDraftCommitted(dispatch),
        ) => format!("inspector draft commit #{}", dispatch.target_window_id),
        StudioGuiDriverOutcome::HostCommand(
            crate::StudioGuiHostCommandOutcome::InspectorDraftDiscarded(dispatch),
        ) => format!("inspector draft discard #{}", dispatch.target_window_id),
        StudioGuiDriverOutcome::HostCommand(
            crate::StudioGuiHostCommandOutcome::InspectorDraftBatchCommitted(dispatch),
        ) => format!(
            "inspector draft batch commit #{}",
            dispatch.target_window_id
        ),
        StudioGuiDriverOutcome::HostCommand(
            crate::StudioGuiHostCommandOutcome::InspectorDraftBatchDiscarded(dispatch),
        ) => format!(
            "inspector draft batch discard #{}",
            dispatch.target_window_id
        ),
        StudioGuiDriverOutcome::HostCommand(
            crate::StudioGuiHostCommandOutcome::InspectorCompositionNormalized(dispatch),
        ) => format!(
            "inspector composition normalize #{}",
            dispatch.target_window_id
        ),
        StudioGuiDriverOutcome::HostCommand(
            crate::StudioGuiHostCommandOutcome::InspectorCompositionComponentAdded(dispatch),
        ) => format!(
            "inspector composition component add #{}",
            dispatch.target_window_id
        ),
        StudioGuiDriverOutcome::HostCommand(
            crate::StudioGuiHostCommandOutcome::InspectorCompositionComponentRemoved(dispatch),
        ) => format!(
            "inspector composition component remove #{}",
            dispatch.target_window_id
        ),
        StudioGuiDriverOutcome::HostCommand(
            crate::StudioGuiHostCommandOutcome::WindowDropTargetQueried(result),
        ) => format!("drop query {:?}", result.query),
        StudioGuiDriverOutcome::HostCommand(
            crate::StudioGuiHostCommandOutcome::WindowDropTargetApplied(result),
        ) => format!("drop apply {:?}", result.query),
        StudioGuiDriverOutcome::HostCommand(
            crate::StudioGuiHostCommandOutcome::CanvasInteracted(result),
        ) => format!("canvas {}", format!("{:?}", result.action).to_lowercase()),
        StudioGuiDriverOutcome::HostCommand(
            crate::StudioGuiHostCommandOutcome::CanvasUnitLayoutMoved(result),
        ) => format!(
            "canvas layout move {} -> ({:.1}, {:.1})",
            result.unit_id.as_str(),
            result.position.x,
            result.position.y
        ),
        StudioGuiDriverOutcome::HostCommand(crate::StudioGuiHostCommandOutcome::WindowClosed(
            result,
        )) => match result.close.as_ref() {
            Some(close) => format!("window closed #{}", close.window_id),
            None => "window close ignored".to_string(),
        },
        StudioGuiDriverOutcome::HostCommand(
            crate::StudioGuiHostCommandOutcome::WindowDropTargetPreviewUpdated(_),
        )
        | StudioGuiDriverOutcome::HostCommand(
            crate::StudioGuiHostCommandOutcome::WindowDropTargetPreviewCleared(_),
        ) => "drop preview".to_string(),
        StudioGuiDriverOutcome::CanvasInteraction(result) => {
            format!("canvas {}", format!("{:?}", result.action).to_lowercase())
        }
        StudioGuiDriverOutcome::WindowLayoutUpdated(result) => {
            format!("layout {:?}", result.mutation)
        }
        StudioGuiDriverOutcome::IgnoredNativeTimerElapsed { handle_id, .. } => {
            format!("timer ignored handle={handle_id}")
        }
        StudioGuiDriverOutcome::IgnoredShortcut { shortcut, reason } => {
            format!("shortcut ignored {:?} {:?}", shortcut, reason)
        }
    };

    match native_timer_request {
        Some(request) => format!(
            "{summary} | request {}",
            format_platform_timer_request(request)
        ),
        None => summary,
    }
}
