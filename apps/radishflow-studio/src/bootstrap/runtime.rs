use crate::modeling_recommendations::{
    ModelingRecommendationSession, RecommendationError, RecommendationPreview,
    RecommendationReceipt,
};
use std::{path::Path, time::SystemTime};

use crate::remove_inspector_composition_component;
use crate::{
    EntitlementSessionEvent, EntitlementSessionEventDriverOutcome, EntitlementSessionHostDispatch,
    EntitlementSessionHostRuntime, EntitlementSessionHostTrigger, EntitlementSessionLifecycleEvent,
    EntitlementSessionPanelDriverOutcome, EntitlementSessionPolicy, EntitlementSessionRuntime,
    EntitlementSessionState, RunPanelDriverOutcome, StudioAppAuthCacheContext,
    StudioAppCommandOutcome, StudioAppMutableAuthCacheContext, WorkspaceControlActionOutcome,
    add_inspector_composition_component, apply_run_panel_recovery_action, commit_inspector_draft,
    commit_inspector_drafts, discard_inspector_draft, discard_inspector_drafts,
    dispatch_document_history, dispatch_document_lifecycle,
    dispatch_entitlement_session_event_with_control_plane,
    dispatch_run_panel_intent_with_auth_cache, dispatch_run_panel_primary_action_with_auth_cache,
    dispatch_run_panel_widget_action_with_auth_cache, focus_inspector_target,
    normalize_inspector_composition, remove_project_component, select_project_component,
    select_property_package, snapshot_entitlement_session_driver_state,
    snapshot_entitlement_session_schedule, snapshot_run_panel_driver_state, update_inspector_draft,
};
use rf_store::StoredAuthCacheIndex;
use rf_types::{RfError, RfResult};
use rf_ui::AppState;

use super::seed::{
    BOOTSTRAP_MVP_PROPERTY_PACKAGE_ID, BootstrapControlPlaneClient,
    app_state_from_untitled_blank_project, normalized_system_time_now,
    seed_bootstrap_runtime_state, seed_sample_auth_cache,
};
use super::{
    BootstrapSession, StudioBootstrapConfig, StudioBootstrapDispatch,
    StudioBootstrapEntitlementPreflight, StudioBootstrapEntitlementSessionEvent,
    StudioBootstrapReport, StudioBootstrapTrigger,
};
use crate::PropertyPackageCacheRoot;

struct BootstrapSessionResources<'a> {
    facade: &'a crate::StudioAppFacade,
    app_state: &'a mut AppState,
    cache_root: &'a Path,
    auth_cache_index: &'a mut StoredAuthCacheIndex,
    control_plane_client: &'a BootstrapControlPlaneClient,
    policy: &'a crate::EntitlementSessionPolicy,
    session_state: &'a mut crate::EntitlementSessionState,
    host_runtime: &'a mut crate::EntitlementSessionHostRuntime,
}

fn dispatch_bootstrap_entitlement_session_tick(
    mode: &StudioBootstrapEntitlementPreflight,
    session: &mut BootstrapSessionResources<'_>,
) -> RfResult<EntitlementSessionEventDriverOutcome> {
    if matches!(mode, StudioBootstrapEntitlementPreflight::Skip) {
        let now = normalized_system_time_now()?;
        let outcome = EntitlementSessionEventDriverOutcome {
            event: EntitlementSessionEvent::SessionStarted,
            outcome: crate::EntitlementSessionEventOutcome::Tick(Box::new(
                crate::EntitlementSessionTickOutcome {
                    preflight: None,
                    schedule: snapshot_entitlement_session_schedule(
                        session.app_state,
                        now,
                        session.policy,
                        session.session_state,
                    ),
                },
            )),
            state: snapshot_entitlement_session_driver_state(
                session.app_state,
                now,
                session.policy,
                session.session_state,
            ),
        };
        session.host_runtime.snapshot(
            session.app_state,
            now,
            session.policy,
            session.session_state,
        );
        return Ok(outcome);
    }

    let mut context =
        StudioAppMutableAuthCacheContext::new(session.cache_root, session.auth_cache_index);
    let now = normalized_system_time_now()?;
    let mut runtime = EntitlementSessionRuntime {
        facade: session.facade,
        app_state: session.app_state,
        context: &mut context,
        control_plane_client: session.control_plane_client,
        access_token: "bootstrap-access-token",
        now,
        policy: session.policy,
        session_state: session.session_state,
    };
    let outcome = dispatch_entitlement_session_event_with_control_plane(
        EntitlementSessionEvent::SessionStarted,
        &mut runtime,
    )?;
    session.host_runtime.snapshot(
        session.app_state,
        now,
        session.policy,
        session.session_state,
    );
    Ok(outcome)
}

fn dispatch_bootstrap_trigger(
    trigger: &StudioBootstrapTrigger,
    session: &mut BootstrapSessionResources<'_>,
) -> RfResult<StudioBootstrapDispatch> {
    match trigger {
        StudioBootstrapTrigger::ConfirmedInputAction(request) => {
            crate::confirmed_input_action::apply_confirmed_input_action(session.app_state, request)
        }
        StudioBootstrapTrigger::AppCommand(command) => {
            let context =
                StudioAppAuthCacheContext::new(session.cache_root, &*session.auth_cache_index);
            Ok(StudioBootstrapDispatch::AppCommand(
                session
                    .facade
                    .execute_with_auth_cache(session.app_state, &context, command)?,
            ))
        }
        StudioBootstrapTrigger::Intent(intent) => {
            let context =
                StudioAppAuthCacheContext::new(session.cache_root, &*session.auth_cache_index);
            command_outcome_from_workspace_control(dispatch_run_panel_intent_with_auth_cache(
                session.facade,
                session.app_state,
                &context,
                intent,
            )?)
        }
        StudioBootstrapTrigger::WidgetPrimaryAction => {
            let context =
                StudioAppAuthCacheContext::new(session.cache_root, &*session.auth_cache_index);
            match dispatch_run_panel_primary_action_with_auth_cache(
                session.facade,
                session.app_state,
                &context,
            )? {
                RunPanelDriverOutcome {
                    dispatch: crate::RunPanelWidgetDispatchOutcome::Executed(outcome),
                    ..
                } => command_outcome_from_workspace_control(*outcome),
                RunPanelDriverOutcome {
                    dispatch:
                        crate::RunPanelWidgetDispatchOutcome::IgnoredDisabled { action_id, detail },
                    ..
                } => Err(RfError::invalid_input(format!(
                    "bootstrap primary widget action `{:?}` is currently disabled: {}",
                    action_id, detail
                ))),
                RunPanelDriverOutcome {
                    dispatch: crate::RunPanelWidgetDispatchOutcome::IgnoredMissing { action_id },
                    ..
                } => Err(RfError::invalid_input(format!(
                    "bootstrap primary widget action `{:?}` is missing from current widget model",
                    action_id
                ))),
            }
        }
        StudioBootstrapTrigger::WidgetAction(action_id) => {
            let context =
                StudioAppAuthCacheContext::new(session.cache_root, &*session.auth_cache_index);
            match dispatch_run_panel_widget_action_with_auth_cache(
                session.facade,
                session.app_state,
                &context,
                *action_id,
            )? {
                RunPanelDriverOutcome {
                    dispatch: crate::RunPanelWidgetDispatchOutcome::Executed(outcome),
                    ..
                } => command_outcome_from_workspace_control(*outcome),
                RunPanelDriverOutcome {
                    dispatch:
                        crate::RunPanelWidgetDispatchOutcome::IgnoredDisabled { action_id, detail },
                    ..
                } => Err(RfError::invalid_input(format!(
                    "bootstrap widget action `{:?}` is currently disabled: {}",
                    action_id, detail
                ))),
                RunPanelDriverOutcome {
                    dispatch: crate::RunPanelWidgetDispatchOutcome::IgnoredMissing { action_id },
                    ..
                } => Err(RfError::invalid_input(format!(
                    "bootstrap widget action `{:?}` is missing from current widget model",
                    action_id
                ))),
            }
        }
        StudioBootstrapTrigger::WidgetRecoveryAction => apply_run_panel_recovery_action(
            session.app_state,
        )
        .map(StudioBootstrapDispatch::RunPanelRecovery)
        .ok_or_else(|| {
            RfError::invalid_input(
                "bootstrap run panel recovery action is unavailable in current widget model",
            )
        }),
        StudioBootstrapTrigger::Equipment(command) => {
            use crate::run_actions::{
                EquipmentCalculationTarget, StudioEquipmentDispatch, StudioRunAccess,
                StudioRunRequest,
            };
            use rf_ui::engineering::editor::{EquipmentActionContext, EquipmentEditorCommand};
            let calculation = match command {
                EquipmentEditorCommand::Calculate(task) => {
                    Some(EquipmentCalculationTarget::Sizing(task.clone()))
                }
                EquipmentEditorCommand::CalculateRating(member) => {
                    Some(EquipmentCalculationTarget::Rating(member.clone()))
                }
                _ => None,
            };
            let dispatch = if let Some(target) = calculation {
                let expected =
                    EquipmentActionContext::capture(&session.app_state.workspace.engineering);
                let context =
                    StudioAppAuthCacheContext::new(session.cache_root, session.auth_cache_index);
                StudioEquipmentDispatch::Run(session.facade.execute_run_action(
                    session.app_state,
                    &context,
                    StudioRunAccess::Allowed,
                    StudioRunRequest::Equipment { expected, target },
                ))
            } else {
                let workspace = &mut session.app_state.workspace;
                match workspace.equipment_editor.dispatch_with_receipt(
                    &mut workspace.engineering,
                    workspace.project_presentation.display_units(),
                    command.clone(),
                ) {
                    Ok(Some(receipt)) => StudioEquipmentDispatch::Action(receipt),
                    Ok(None) => StudioEquipmentDispatch::Interaction,
                    Err(error) => StudioEquipmentDispatch::Rejected(error),
                }
            };
            Ok(StudioBootstrapDispatch::Equipment(Box::new(dispatch)))
        }
        StudioBootstrapTrigger::NumericEdit(command) => {
            let (generation, committed) = if let rf_ui::NumericEditCommand::Commit {
                variable,
                generation,
            } = command
            {
                let receipt = crate::flow_actions::commit_numeric_flow_input(
                    session.app_state,
                    variable,
                    *generation,
                    normalized_system_time_now()?,
                )
                .map_err(|error| RfError::invalid_input(error.to_string()))?;
                (None, Some(receipt))
            } else {
                (
                    session
                        .app_state
                        .dispatch_numeric_edit(command.clone(), normalized_system_time_now()?)
                        .map_err(|error| RfError::invalid_input(error.to_string()))?,
                    None,
                )
            };
            Ok(StudioBootstrapDispatch::NumericEdit {
                generation,
                committed,
            })
        }
        StudioBootstrapTrigger::ApplyFeedMolarFlowBatch(checked) => {
            Ok(StudioBootstrapDispatch::FeedMolarFlowBatchApplied(
                session
                    .app_state
                    .apply_feed_molar_flow_batch(checked, normalized_system_time_now()?),
            ))
        }
        StudioBootstrapTrigger::ProjectPresentation(command) => {
            let changed = session
                .app_state
                .workspace
                .project_presentation
                .apply(command.clone());
            Ok(StudioBootstrapDispatch::ProjectPresentation { changed })
        }
        StudioBootstrapTrigger::NewProjectDisplayUnits(units) => {
            let workspace = &mut session.app_state.workspace;
            if workspace.document_path.is_some()
                || workspace.document.revision != 0
                || workspace.project_presentation.can_undo()
                || workspace.project_presentation.can_redo()
            {
                return Err(RfError::invalid_input(
                    "unit defaults only initialize a pristine new project",
                ));
            }
            workspace.project_presentation =
                rf_ui::ProjectPresentationState::for_new_project(units.clone());
            Ok(StudioBootstrapDispatch::ProjectPresentation { changed: true })
        }
        StudioBootstrapTrigger::DocumentLifecycle(command) => {
            let outcome = dispatch_document_lifecycle(session.app_state, command.clone())?;
            Ok(StudioBootstrapDispatch::DocumentLifecycle(outcome))
        }
        StudioBootstrapTrigger::VariableWatch(command) => {
            Ok(StudioBootstrapDispatch::VariableWatch(
                session
                    .app_state
                    .workspace
                    .edit_variable_watch_list(command)?,
            ))
        }
        StudioBootstrapTrigger::InspectorTarget(target) => {
            let outcome = focus_inspector_target(session.app_state, target.clone());
            if outcome.applied_target.is_none() {
                return Err(RfError::invalid_input(format!(
                    "bootstrap inspector target `{target:?}` is not available in current workspace"
                )));
            }
            Ok(StudioBootstrapDispatch::InspectorTarget(outcome))
        }
        StudioBootstrapTrigger::ClearInspectorTarget => {
            let outcome = crate::clear_inspector_target(session.app_state);
            Ok(StudioBootstrapDispatch::ClearInspectorTarget(outcome))
        }
        StudioBootstrapTrigger::InspectorDraftUpdate(command) => {
            let outcome = update_inspector_draft(session.app_state, command.clone())?;
            Ok(StudioBootstrapDispatch::InspectorDraftUpdate(outcome))
        }
        StudioBootstrapTrigger::InspectorDraftCommit(command) => {
            let outcome = commit_inspector_draft(session.app_state, command.clone())?;
            Ok(StudioBootstrapDispatch::InspectorDraftCommit(outcome))
        }
        StudioBootstrapTrigger::InspectorDraftDiscard(command) => {
            let outcome = discard_inspector_draft(session.app_state, command.clone())?;
            Ok(StudioBootstrapDispatch::InspectorDraftDiscard(outcome))
        }
        StudioBootstrapTrigger::InspectorDraftBatchCommit(command) => {
            let outcome = commit_inspector_drafts(session.app_state, command.clone())?;
            Ok(StudioBootstrapDispatch::InspectorDraftBatchCommit(outcome))
        }
        StudioBootstrapTrigger::InspectorDraftBatchDiscard(command) => {
            let outcome = discard_inspector_drafts(session.app_state, command.clone())?;
            Ok(StudioBootstrapDispatch::InspectorDraftBatchDiscard(outcome))
        }
        StudioBootstrapTrigger::InspectorCompositionNormalize(command) => {
            let outcome = normalize_inspector_composition(session.app_state, command.clone())?;
            Ok(StudioBootstrapDispatch::InspectorCompositionNormalize(
                outcome,
            ))
        }
        StudioBootstrapTrigger::InspectorCompositionComponentAdd(command) => {
            let outcome = add_inspector_composition_component(session.app_state, command.clone())?;
            Ok(StudioBootstrapDispatch::InspectorCompositionComponentAdd(
                outcome,
            ))
        }
        StudioBootstrapTrigger::InspectorCompositionComponentRemove(command) => {
            let outcome =
                remove_inspector_composition_component(session.app_state, command.clone())?;
            Ok(StudioBootstrapDispatch::InspectorCompositionComponentRemove(outcome))
        }
        StudioBootstrapTrigger::PropertyPackageSelection(command) => {
            let outcome = select_property_package(session.app_state, command.clone())?;
            Ok(StudioBootstrapDispatch::PropertyPackageSelection(outcome))
        }
        StudioBootstrapTrigger::ProjectComponentSelection(command) => {
            let outcome = select_project_component(session.app_state, command.clone())?;
            Ok(StudioBootstrapDispatch::ProjectComponentSelection(outcome))
        }
        StudioBootstrapTrigger::ProjectComponentRemoval(command) => {
            let outcome = remove_project_component(session.app_state, command.clone())?;
            Ok(StudioBootstrapDispatch::ProjectComponentRemoval(outcome))
        }
        StudioBootstrapTrigger::DocumentHistory(command) => {
            let outcome = dispatch_document_history(session.app_state, *command)?;
            Ok(StudioBootstrapDispatch::DocumentHistory(outcome))
        }
        StudioBootstrapTrigger::EntitlementWidgetPrimaryAction => {
            dispatch_bootstrap_entitlement_host_trigger(
                session,
                EntitlementSessionHostTrigger::PanelPrimaryAction,
            )
        }
        StudioBootstrapTrigger::EntitlementWidgetAction(action_id) => {
            dispatch_bootstrap_entitlement_host_trigger(
                session,
                EntitlementSessionHostTrigger::PanelAction(*action_id),
            )
        }
        StudioBootstrapTrigger::EntitlementSessionEvent(event) => {
            let trigger = match event {
                StudioBootstrapEntitlementSessionEvent::LoginCompleted => {
                    EntitlementSessionHostTrigger::LifecycleEvent(
                        EntitlementSessionLifecycleEvent::LoginCompleted,
                    )
                }
                StudioBootstrapEntitlementSessionEvent::TimerElapsed => {
                    EntitlementSessionHostTrigger::LifecycleEvent(
                        EntitlementSessionLifecycleEvent::TimerElapsed,
                    )
                }
                StudioBootstrapEntitlementSessionEvent::NetworkRestored => {
                    EntitlementSessionHostTrigger::LifecycleEvent(
                        EntitlementSessionLifecycleEvent::NetworkRestored,
                    )
                }
                StudioBootstrapEntitlementSessionEvent::WindowForegrounded => {
                    EntitlementSessionHostTrigger::LifecycleEvent(
                        EntitlementSessionLifecycleEvent::WindowForegrounded,
                    )
                }
            };
            dispatch_bootstrap_entitlement_host_trigger(session, trigger)
        }
    }
}

fn dispatch_bootstrap_entitlement_host_trigger(
    session: &mut BootstrapSessionResources<'_>,
    trigger: EntitlementSessionHostTrigger,
) -> RfResult<StudioBootstrapDispatch> {
    let mut context =
        StudioAppMutableAuthCacheContext::new(session.cache_root, session.auth_cache_index);
    let mut runtime = EntitlementSessionRuntime {
        facade: session.facade,
        app_state: session.app_state,
        context: &mut context,
        control_plane_client: session.control_plane_client,
        access_token: "bootstrap-access-token",
        now: normalized_system_time_now()?,
        policy: session.policy,
        session_state: session.session_state,
    };
    let outcome = session
        .host_runtime
        .dispatch_trigger_with_control_plane(trigger, &mut runtime)?;
    match outcome.dispatch {
        EntitlementSessionHostDispatch::Event(outcome) => {
            Ok(StudioBootstrapDispatch::EntitlementSessionEvent(outcome))
        }
        EntitlementSessionHostDispatch::Panel(EntitlementSessionPanelDriverOutcome {
            dispatch: crate::EntitlementPanelWidgetDispatchOutcome::Executed(outcome),
            ..
        }) => Ok(StudioBootstrapDispatch::AppCommand(outcome)),
        EntitlementSessionHostDispatch::Panel(EntitlementSessionPanelDriverOutcome {
            dispatch:
                crate::EntitlementPanelWidgetDispatchOutcome::IgnoredDisabled { action_id, detail },
            ..
        }) => Err(RfError::invalid_input(format!(
            "bootstrap entitlement action `{:?}` is currently disabled: {}",
            action_id, detail
        ))),
        EntitlementSessionHostDispatch::Panel(EntitlementSessionPanelDriverOutcome {
            dispatch: crate::EntitlementPanelWidgetDispatchOutcome::IgnoredMissing { action_id },
            ..
        }) => Err(RfError::invalid_input(format!(
            "bootstrap entitlement action `{:?}` is missing from current widget model",
            action_id
        ))),
    }
}

fn command_outcome_from_workspace_control(
    outcome: WorkspaceControlActionOutcome,
) -> RfResult<StudioBootstrapDispatch> {
    Ok(StudioBootstrapDispatch::AppCommand(
        StudioAppCommandOutcome {
            boundary: outcome.boundary,
            dispatch: outcome.dispatch,
        },
    ))
}

impl BootstrapSession {
    fn start_controlled_flow(
        &mut self,
        expected: crate::flow_actions::FlowEditContext,
        access: crate::run_actions::StudioRunAccess,
        condition: Option<crate::outlet_temperature::TemperatureCondition>,
    ) -> RfResult<crate::StudioBackgroundRunReply> {
        if condition
            .as_ref()
            .is_some_and(|condition| !condition.is_current(&self.app_state.workspace))
        {
            return Err(RfError::invalid_input(
                "请重新选择当前流程的物料出口 / Reselect a connected material outlet for the current inputs",
            ));
        }
        let Some(background) = self.facade.background.as_ref() else {
            return Ok(crate::StudioBackgroundRunReply {
                unit_control: Some(crate::UnitControlReply::Unsupported),
                ..Default::default()
            });
        };
        if self.app_state.workspace.flow_plan.current()
            != &rf_ui::flow_plan::FlowPlanConfiguration::Acyclic
        {
            return Ok(crate::StudioBackgroundRunReply {
                unit_control: Some(crate::UnitControlReply::Unsupported),
                ..Default::default()
            });
        }
        let context =
            StudioAppAuthCacheContext::new(self.cache_root.path(), &self.auth_cache_index);
        let submission = self.facade.execute_run_action(
            &mut self.app_state,
            &context,
            access,
            crate::run_actions::StudioRunRequest::Flow {
                expected,
                command: crate::WorkspaceRunCommand::new(
                    crate::WorkspaceSolveTrigger::Manual,
                    crate::WorkspaceRunPackageSelection::Preferred,
                ),
            },
        );
        // Only this UI thread can grant Ready. Arm the new run before returning
        // to the event loop; duplicate submissions never change the active run.
        let unit_control = if let crate::run_actions::StudioRunReply::Accepted(id) = &submission {
            if let Some(condition) = condition {
                background
                    .owner
                    .borrow()
                    .arm_new_temperature_condition(id, condition);
                Some(crate::UnitControlReply::Accepted)
            } else {
                Some(background.owner.borrow_mut().control_units(
                    &mut self.app_state,
                    id,
                    crate::UnitRunCommand::Pause { last_released: 0 },
                    SystemTime::now(),
                ))
            }
        } else {
            None
        };
        Ok(crate::StudioBackgroundRunReply {
            changed: true,
            submission: Some(submission),
            unit_control,
            ..Default::default()
        })
    }
    pub(crate) fn background_run_action(
        &mut self,
        action: crate::StudioBackgroundRunAction,
    ) -> RfResult<crate::StudioBackgroundRunReply> {
        use crate::StudioBackgroundRunAction;
        match action {
            StudioBackgroundRunAction::StartAtFirstUnit { expected, access } => {
                return self.start_controlled_flow(expected, access, None);
            }
            StudioBackgroundRunAction::StartWithTemperatureCondition {
                expected,
                access,
                condition,
            } => {
                return self.start_controlled_flow(expected, access, Some(condition));
            }
            StudioBackgroundRunAction::AdoptEquationCandidate { access, preview } => {
                let busy = self
                    .facade
                    .background
                    .as_ref()
                    .is_some_and(|b| !b.owner.borrow().is_idle());
                let receipt = crate::equation_actions::adopt_equation_candidate(
                    &mut self.app_state,
                    access,
                    busy,
                    &preview,
                    SystemTime::now(),
                )?;
                return Ok(crate::StudioBackgroundRunReply {
                    changed: receipt.invalidates_flow_results(),
                    ..Default::default()
                });
            }
            StudioBackgroundRunAction::ConfigureFlowPlan {
                expected,
                access,
                command,
            } => {
                let discard_draft = matches!(
                    command,
                    rf_ui::flow_plan::FlowPlanCommand::Apply(_)
                        | rf_ui::flow_plan::FlowPlanCommand::RestoreSaved
                );
                let had_draft = self.app_state.workspace.flow_plan.draft().is_some();
                let receipt = crate::flow_plan_actions::execute_flow_plan_action(
                    &mut self.app_state,
                    access,
                    &expected,
                    command,
                )?;
                if receipt.changed || discard_draft {
                    self.app_state.workspace.flow_plan.discard_draft();
                }
                return Ok(crate::StudioBackgroundRunReply {
                    changed: receipt.changed || (discard_draft && had_draft),
                    ..Default::default()
                });
            }
            StudioBackgroundRunAction::FlowPlanDraft { access, draft } => {
                if access != crate::flow_actions::FlowEditAccess::Editable {
                    return Err(RfError::invalid_input("project is read-only"));
                }
                if let Some(draft) = draft {
                    if !draft.context().is_current(&self.app_state.workspace) {
                        return Err(RfError::invalid_input("plan draft context changed"));
                    }
                    self.app_state.workspace.flow_plan.set_draft(draft);
                } else {
                    self.app_state.workspace.flow_plan.discard_draft();
                }
                return Ok(crate::StudioBackgroundRunReply {
                    changed: true,
                    ..Default::default()
                });
            }
            StudioBackgroundRunAction::EditFlow { access, request } => {
                let receipt = self.execute_flow_edit(access, &request)?;
                return Ok(crate::StudioBackgroundRunReply {
                    changed: receipt.invalidates_flow_results(),
                    ..Default::default()
                });
            }
            StudioBackgroundRunAction::EditPr76Specification {
                access,
                expected,
                unit,
                spec,
            } => {
                if access != crate::flow_actions::FlowEditAccess::Editable {
                    return Err(rf_types::RfError::invalid_input(
                        "Cannot change a read-only project",
                    )
                    .with_diagnostic_code("studio.pr76.not_editable"));
                }
                let changed = self.app_state.apply_pr76_specification(
                    &expected,
                    &unit,
                    *spec,
                    SystemTime::now(),
                )?;
                if changed {
                    self.refresh_local_canvas_suggestions();
                }
                return Ok(crate::StudioBackgroundRunReply {
                    changed,
                    ..Default::default()
                });
            }
            StudioBackgroundRunAction::EditPr76Basis { access, edit } => {
                let changed = edit.commit(&mut self.app_state, access, SystemTime::now())?;
                if changed {
                    self.refresh_local_canvas_suggestions();
                }
                return Ok(crate::StudioBackgroundRunReply {
                    changed,
                    ..Default::default()
                });
            }
            StudioBackgroundRunAction::ConfigureMaterial {
                expected,
                access,
                plan,
            } => {
                let changed = self
                    .facade
                    .configure_material_balance(&mut self.app_state, access, &expected, *plan)
                    .map_err(|e| e.diagnostic())?;
                return Ok(crate::StudioBackgroundRunReply {
                    changed,
                    ..Default::default()
                });
            }
            StudioBackgroundRunAction::RunMaterial { expected, access } => {
                let submission = self
                    .facade
                    .execute_material_balance(&mut self.app_state, access, &expected)
                    .map_err(|e| e.diagnostic())?;
                return Ok(crate::StudioBackgroundRunReply {
                    changed: true,
                    submission: Some(submission),
                    ..Default::default()
                });
            }
            _ => {}
        }
        if let StudioBackgroundRunAction::Install(owner) = action {
            if let Some(existing) = &self.facade.background
                && !std::rc::Rc::ptr_eq(&existing.owner, &owner)
                && !existing.owner.borrow().is_idle()
            {
                return Err(RfError::invalid_input(
                    "drain the existing run owner before replacing it",
                ));
            }
            self.facade.background = Some(crate::studio_run_owner::BackgroundRunSession {
                owner,
                root: self.cache_root.clone(),
            });
            return Ok(crate::StudioBackgroundRunReply::default());
        }
        let Some(background) = &self.facade.background else {
            return Ok(crate::StudioBackgroundRunReply {
                unit_control: matches!(action, StudioBackgroundRunAction::ControlUnits { .. })
                    .then_some(crate::UnitControlReply::UnknownRun),
                cancellation: matches!(action, StudioBackgroundRunAction::Cancel(_))
                    .then_some(crate::WorkspaceRunCancelReply::UnknownRun),
                ..Default::default()
            });
        };
        let mut owner = background.owner.borrow_mut();
        let mut reply = crate::StudioBackgroundRunReply::default();
        let changed = match action {
            StudioBackgroundRunAction::ControlUnits { id, command } => {
                let result =
                    owner.control_units(&mut self.app_state, &id, command, SystemTime::now());
                reply.unit_control = Some(result);
                matches!(
                    result,
                    crate::UnitControlReply::Accepted | crate::UnitControlReply::Cancelling
                )
            }
            StudioBackgroundRunAction::Poll { attached } => {
                let changed = owner.poll(
                    if attached {
                        Some(&mut self.app_state)
                    } else {
                        None
                    },
                    SystemTime::now(),
                );
                if attached && owner.should_attempt_automatic(&self.app_state) {
                    drop(owner);
                    let context = StudioAppAuthCacheContext::new(
                        self.cache_root.path(),
                        &self.auth_cache_index,
                    );
                    let expected =
                        crate::flow_actions::FlowEditContext::capture(&self.app_state.workspace);
                    reply.submission = Some(self.facade.execute_run_action(
                        &mut self.app_state,
                        &context,
                        crate::run_actions::StudioRunAccess::Allowed,
                        crate::run_actions::StudioRunRequest::Flow {
                            expected,
                            command: crate::WorkspaceRunCommand::automatic_preferred(),
                        },
                    ));
                    reply.changed = true;
                    return Ok(reply);
                } else {
                    changed
                }
            }
            StudioBackgroundRunAction::Cancel(id) => {
                let cancellation = owner.cancel(&mut self.app_state, &id);
                reply.cancellation = Some(cancellation);
                matches!(
                    cancellation,
                    crate::WorkspaceRunCancelReply::Requested
                        | crate::WorkspaceRunCancelReply::AlreadyRequested
                )
            }
            StudioBackgroundRunAction::Detach => {
                owner.detach(&mut self.app_state);
                true
            }
            StudioBackgroundRunAction::BeginShutdown => {
                owner.begin_shutdown(&mut self.app_state);
                true
            }
            StudioBackgroundRunAction::ResumeSubmissions => {
                owner.resume_submissions();
                false
            }
            StudioBackgroundRunAction::AdoptEquationCandidate { .. }
            | StudioBackgroundRunAction::StartWithTemperatureCondition { .. }
            | StudioBackgroundRunAction::StartAtFirstUnit { .. }
            | StudioBackgroundRunAction::ConfigureFlowPlan { .. }
            | StudioBackgroundRunAction::FlowPlanDraft { .. }
            | StudioBackgroundRunAction::EditFlow { .. }
            | StudioBackgroundRunAction::EditPr76Specification { .. }
            | StudioBackgroundRunAction::EditPr76Basis { .. }
            | StudioBackgroundRunAction::Install(_)
            | StudioBackgroundRunAction::ConfigureMaterial { .. }
            | StudioBackgroundRunAction::RunMaterial { .. } => unreachable!(),
        };
        reply.changed = changed;
        Ok(reply)
    }

    pub(crate) fn new(config: &StudioBootstrapConfig) -> RfResult<Self> {
        let app_state = match config.untitled_blank_project.as_ref() {
            Some(untitled) => app_state_from_untitled_blank_project(
                &untitled.document_id,
                &untitled.title,
                untitled.created_at,
            ),
            None => crate::load_project_app_state(&config.project_path)?,
        };
        Self::from_app_state(config, app_state)
    }

    pub(crate) fn from_app_state(
        config: &StudioBootstrapConfig,
        mut app_state: rf_ui::AppState,
    ) -> RfResult<Self> {
        let cache_root = PropertyPackageCacheRoot::temporary("studio-bootstrap")?;
        // The shell's demonstration credentials have no component mapping to a PR76 project.
        let empty;
        let seed_flow = if matches!(
            app_state.workspace.flow_plan.current(),
            rf_ui::flow_plan::FlowPlanConfiguration::Pr76 { .. }
        ) {
            empty = rf_model::Flowsheet::new("Bootstrap");
            &empty
        } else {
            &app_state.workspace.document.flowsheet
        };
        let seeded_auth_cache = seed_sample_auth_cache(
            cache_root.path(),
            seed_flow,
            BOOTSTRAP_MVP_PROPERTY_PACKAGE_ID,
            config.entitlement_seed,
        )?;
        seed_bootstrap_runtime_state(&mut app_state, &seeded_auth_cache);
        let control_plane_client = BootstrapControlPlaneClient::from_seed(&seeded_auth_cache);
        let mut session = Self {
            app_state,
            cache_root,
            auth_cache_index: seeded_auth_cache.auth_cache_index,
            control_plane_client,
            facade: crate::StudioAppFacade::new(),
            session_policy: EntitlementSessionPolicy::default(),
            entitlement_session_state: EntitlementSessionState::default(),
            host_runtime: EntitlementSessionHostRuntime::default(),
            entitlement_preflight: None,
        };
        session.run_initial_preflight(&config.entitlement_preflight)?;
        Ok(session)
    }

    fn run_initial_preflight(
        &mut self,
        mode: &StudioBootstrapEntitlementPreflight,
    ) -> RfResult<()> {
        let entitlement_session_tick = {
            let mut session_resources = self.resources();
            dispatch_bootstrap_entitlement_session_tick(mode, &mut session_resources)?
        };
        self.entitlement_preflight = match entitlement_session_tick.outcome {
            crate::EntitlementSessionEventOutcome::Tick(tick) => tick.preflight,
            crate::EntitlementSessionEventOutcome::RecordedCommand { .. } => None,
        };
        Ok(())
    }

    pub(crate) fn run_trigger(
        &mut self,
        trigger: &StudioBootstrapTrigger,
    ) -> RfResult<StudioBootstrapReport> {
        let dispatch = {
            let mut session_resources = self.resources();
            dispatch_bootstrap_trigger(trigger, &mut session_resources)?
        };
        if matches!(dispatch, StudioBootstrapDispatch::ObjectDeletion { .. }) {
            self.refresh_local_canvas_suggestions();
            if let Err(error) = self.dispatch_automatic_run_after_canvas_write_if_needed() {
                self.app_state.log_feed.push(
                    rf_ui::AppLogLevel::Error,
                    format!("Object deletion committed, but automatic run failed: {error}"),
                );
            }
        }
        self.build_report(dispatch)
    }

    fn build_report(
        &mut self,
        dispatch: StudioBootstrapDispatch,
    ) -> RfResult<StudioBootstrapReport> {
        let schedule_now = normalized_system_time_now()?;
        let driver_state = snapshot_run_panel_driver_state(&self.app_state);
        let entitlement_host = match self.host_runtime.last_output() {
            Some(output) => output,
            None => self.host_runtime.snapshot(
                &self.app_state,
                schedule_now,
                &self.session_policy,
                &self.entitlement_session_state,
            ),
        };

        Ok(StudioBootstrapReport {
            entitlement_preflight: self.entitlement_preflight.clone(),
            entitlement_host,
            dispatch,
            control_state: driver_state.control_state,
            run_panel: driver_state.widget,
            log_entries: self.app_state.log_feed.entries.iter().cloned().collect(),
        })
    }

    fn resources(&mut self) -> BootstrapSessionResources<'_> {
        BootstrapSessionResources {
            facade: &self.facade,
            app_state: &mut self.app_state,
            cache_root: self.cache_root.path(),
            auth_cache_index: &mut self.auth_cache_index,
            control_plane_client: &self.control_plane_client,
            policy: &self.session_policy,
            session_state: &mut self.entitlement_session_state,
            host_runtime: &mut self.host_runtime,
        }
    }

    pub(crate) fn entitlement_preflight(&self) -> Option<&crate::EntitlementPreflightOutcome> {
        self.entitlement_preflight.as_ref()
    }

    pub(crate) fn host_runtime(&self) -> &EntitlementSessionHostRuntime {
        &self.host_runtime
    }

    pub(crate) fn close_presentation_view(&mut self, view: rf_ui::DisplayUnitViewId) {
        self.app_state
            .workspace
            .project_presentation
            .close_view(view);
    }

    pub(crate) fn app_state(&self) -> &AppState {
        &self.app_state
    }

    pub(crate) fn refresh_local_canvas_suggestions(&mut self) {
        let mut suggestions: Vec<_> = self
            .app_state
            .workspace
            .canvas_interaction
            .suggestions
            .iter()
            .filter(|suggestion| suggestion.source != rf_ui::SuggestionSource::LocalRules)
            .cloned()
            .collect();
        suggestions
            .extend(crate::studio_local_rules::generate_local_canvas_suggestions(&self.app_state));
        self.app_state.replace_canvas_suggestions(suggestions);
    }

    pub(crate) fn replace_canvas_suggestions(&mut self, suggestions: Vec<rf_ui::CanvasSuggestion>) {
        self.app_state.replace_canvas_suggestions(suggestions);
    }

    pub(crate) fn begin_canvas_place_unit(
        &mut self,
        unit_kind: impl Into<String>,
    ) -> rf_ui::CanvasEditIntent {
        self.app_state.begin_canvas_place_unit(unit_kind)
    }

    pub(crate) fn cancel_canvas_pending_edit(&mut self) -> Option<rf_ui::CanvasEditIntent> {
        self.app_state.cancel_canvas_pending_edit()
    }

    pub(crate) fn commit_canvas_pending_edit_at(
        &mut self,
        position: rf_ui::CanvasPoint,
    ) -> RfResult<Option<rf_ui::CanvasEditCommitResult>> {
        use crate::flow_actions::{
            FlowAction, FlowActionEffect, FlowActionRequest, FlowEditAccess, FlowEditContext,
            execute_flow_action,
        };
        let Some(intent) = self
            .app_state
            .workspace
            .canvas_interaction
            .pending_edit
            .clone()
        else {
            return Ok(None);
        };
        let kind = intent.builtin_unit_kind()?;
        // This adapter owns the pending placement. Clear only that intent in the
        // staged copy; all other draft and input guards remain in the formal action.
        let mut next = self.app_state.clone();
        next.cancel_canvas_pending_edit();
        let request = FlowActionRequest {
            expected: FlowEditContext::capture(&next.workspace),
            action: FlowAction::CreateUnit(kind),
        };
        let receipt = execute_flow_action(
            &mut next,
            FlowEditAccess::Editable,
            &request,
            SystemTime::now(),
        )
        .map_err(|e| RfError::invalid_input(e.to_string()))?;
        let FlowActionEffect::Created(unit_id) = receipt.effect else {
            unreachable!("creation action")
        };
        let result = next.finish_canvas_unit_placement(
            intent,
            rf_ui::UnitCreateResult {
                unit_id,
                command: receipt.command.expect("created command"),
                revision: receipt.after.revision(),
            },
            position,
        );
        self.app_state = next;
        self.refresh_local_canvas_suggestions();
        Ok(Some(result))
    }

    pub(crate) fn accept_modeling_recommendation(
        &mut self,
        session: &mut ModelingRecommendationSession,
        preview: &RecommendationPreview,
    ) -> Result<RecommendationReceipt, RecommendationError> {
        let receipt = session.accept(&mut self.app_state, preview, SystemTime::now())?;
        self.refresh_local_canvas_suggestions();
        Ok(receipt)
    }

    pub(crate) fn accept_focused_canvas_suggestion_by_tab(
        &mut self,
    ) -> RfResult<Option<rf_ui::CanvasSuggestion>> {
        let accepted = self.app_state.accept_focused_canvas_suggestion_by_tab()?;
        if accepted.is_none() {
            return Ok(None);
        }

        self.refresh_local_canvas_suggestions();
        self.dispatch_automatic_run_after_canvas_write_if_needed()?;

        Ok(accepted)
    }

    pub(crate) fn accept_canvas_suggestion(
        &mut self,
        suggestion_id: &rf_ui::CanvasSuggestionId,
    ) -> RfResult<Option<rf_ui::CanvasSuggestion>> {
        let accepted = self.app_state.accept_canvas_suggestion(suggestion_id)?;
        if accepted.is_none() {
            return Ok(None);
        }

        self.refresh_local_canvas_suggestions();
        self.dispatch_automatic_run_after_canvas_write_if_needed()?;

        Ok(accepted)
    }

    pub(crate) fn reject_focused_canvas_suggestion(&mut self) -> Option<rf_ui::CanvasSuggestion> {
        self.app_state.reject_focused_canvas_suggestion()
    }

    pub(crate) fn focus_next_canvas_suggestion(&mut self) -> Option<rf_ui::CanvasSuggestion> {
        self.app_state.focus_next_canvas_suggestion()
    }

    pub(crate) fn focus_previous_canvas_suggestion(&mut self) -> Option<rf_ui::CanvasSuggestion> {
        self.app_state.focus_previous_canvas_suggestion()
    }

    pub(crate) fn disconnect_selected_stream_connections(
        &mut self,
    ) -> RfResult<Option<rf_ui::StreamConnectionEditResult>> {
        self.disconnect_selected_stream(None)
    }

    pub(crate) fn disconnect_selected_stream_source_connection(
        &mut self,
    ) -> RfResult<Option<rf_ui::StreamConnectionEditResult>> {
        self.disconnect_selected_stream_endpoint_connection(rf_types::PortDirection::Outlet)
    }

    pub(crate) fn disconnect_selected_stream_sink_connection(
        &mut self,
    ) -> RfResult<Option<rf_ui::StreamConnectionEditResult>> {
        self.disconnect_selected_stream_endpoint_connection(rf_types::PortDirection::Inlet)
    }

    fn disconnect_selected_stream_endpoint_connection(
        &mut self,
        direction: rf_types::PortDirection,
    ) -> RfResult<Option<rf_ui::StreamConnectionEditResult>> {
        self.disconnect_selected_stream(Some(direction))
    }

    fn disconnect_selected_stream(
        &mut self,
        direction: Option<rf_types::PortDirection>,
    ) -> RfResult<Option<rf_ui::StreamConnectionEditResult>> {
        use crate::flow_actions::{
            FlowAction, FlowActionEffect, FlowActionRequest, FlowEditAccess, FlowEditContext,
            execute_flow_action,
        };
        let Some(rf_ui::InspectorTarget::Stream(stream_id)) =
            self.app_state.workspace.drafts.active_target.clone()
        else {
            return Ok(None);
        };
        let request = FlowActionRequest {
            expected: FlowEditContext::capture(&self.app_state.workspace),
            action: FlowAction::DisconnectStream {
                stream: stream_id.clone(),
                direction,
            },
        };
        let receipt = execute_flow_action(
            &mut self.app_state,
            FlowEditAccess::Editable,
            &request,
            SystemTime::now(),
        )
        .map_err(|e| RfError::invalid_input(e.to_string()))?;
        let Some(command) = receipt.command else {
            return Ok(None);
        };
        let FlowActionEffect::StreamDisconnected { ports, .. } = receipt.effect else {
            unreachable!("stream disconnect action")
        };
        let result = rf_ui::StreamConnectionEditResult {
            stream_id,
            disconnected_ports: ports,
            command,
            revision: receipt.after.revision(),
        };
        self.refresh_local_canvas_suggestions();
        self.dispatch_automatic_run_after_canvas_write_if_needed()?;
        Ok(Some(result))
    }

    fn execute_flow_edit(
        &mut self,
        access: crate::flow_actions::FlowEditAccess,
        request: &crate::flow_actions::FlowActionRequest,
    ) -> RfResult<crate::flow_actions::FlowActionReceipt> {
        let receipt = crate::flow_actions::execute_flow_action(
            &mut self.app_state,
            access,
            request,
            SystemTime::now(),
        )
        .map_err(|e| RfError::invalid_input(e.to_string()))?;
        if receipt.invalidates_flow_results()
            && matches!(
                receipt.effect,
                crate::flow_actions::FlowActionEffect::Connected(_)
            )
        {
            self.refresh_local_canvas_suggestions();
            if matches!(
                request.action,
                crate::flow_actions::FlowAction::Reconnect { .. }
            ) && let Err(error) = self.dispatch_automatic_run_after_canvas_write_if_needed()
            {
                self.app_state.push_log(
                    rf_ui::AppLogLevel::Error,
                    format!("Automatic run after stream reconnection failed: {error}"),
                );
            }
        }
        Ok(receipt)
    }

    pub(crate) fn reconnect_selected_stream_to_unique_available_endpoint(
        &mut self,
    ) -> RfResult<Option<rf_ui::StreamReconnectEditResult>> {
        let Some(rf_ui::InspectorTarget::Stream(stream_id)) =
            self.app_state.workspace.drafts.active_target.clone()
        else {
            return Ok(None);
        };
        use crate::flow_actions::{
            FlowAction, FlowActionEffect, FlowActionRequest, FlowEditAccess, FlowEditContext,
        };
        let workspace = &self.app_state.workspace;
        let rf_ui::StreamReconnect::Open(options) =
            rf_ui::stream_reconnect_options(&workspace.document.flowsheet, &stream_id)
        else {
            return Ok(None);
        };
        let [chosen] = options.candidates.as_slice() else {
            return Ok(None);
        };
        let receipt = self.execute_flow_edit(
            FlowEditAccess::Editable,
            &FlowActionRequest {
                expected: FlowEditContext::capture(workspace),
                action: FlowAction::Reconnect {
                    stream: stream_id.clone(),
                    fixed: options.fixed,
                    missing: options.missing,
                    chosen: chosen.clone(),
                },
            },
        )?;
        let (
            FlowActionEffect::Connected(crate::modeling_actions::MaterialConnectionTarget {
                source,
                sink: Some(sink),
                ..
            }),
            Some(command),
        ) = (receipt.effect, receipt.command)
        else {
            unreachable!("completed stream reconnection")
        };
        Ok(Some(rf_ui::StreamReconnectEditResult {
            stream_id,
            source_port: source,
            sink_port: sink,
            command,
            revision: receipt.after.revision(),
        }))
    }

    pub(crate) fn delete_selected_unit(&mut self) -> RfResult<Option<u64>> {
        let Some(rf_ui::InspectorTarget::Unit(unit_id)) =
            self.app_state.workspace.drafts.active_target.clone()
        else {
            return Ok(None);
        };
        let revision = self
            .app_state
            .delete_unit_with_plan(&unit_id, SystemTime::now())?;
        self.refresh_local_canvas_suggestions();
        self.dispatch_automatic_run_after_canvas_write_if_needed()?;
        Ok(Some(revision))
    }

    pub(crate) fn delete_selected_stream_and_connections(
        &mut self,
    ) -> RfResult<Option<rf_ui::StreamConnectionEditResult>> {
        let Some(rf_ui::InspectorTarget::Stream(stream_id)) =
            self.app_state.workspace.drafts.active_target.clone()
        else {
            return Ok(None);
        };
        let result = self
            .app_state
            .delete_stream_and_connections(&stream_id, SystemTime::now())?;
        if result.is_some() {
            self.refresh_local_canvas_suggestions();
            self.dispatch_automatic_run_after_canvas_write_if_needed()?;
        }
        Ok(result)
    }

    fn dispatch_automatic_run_after_canvas_write_if_needed(&mut self) -> RfResult<()> {
        let run_panel = &self.app_state.workspace.run_panel;
        if run_panel.pending_reason != Some(rf_ui::SolvePendingReason::DocumentRevisionAdvanced)
            || crate::WorkspaceSolveService::new()
                .skip_reason(&self.app_state, crate::WorkspaceSolveTrigger::Automatic)
                .is_some()
        {
            return Ok(());
        }

        let _ = self.run_trigger(&StudioBootstrapTrigger::AppCommand(
            crate::StudioAppCommand::run_workspace(
                crate::WorkspaceRunCommand::automatic_preferred(),
            ),
        ))?;

        Ok(())
    }
}
