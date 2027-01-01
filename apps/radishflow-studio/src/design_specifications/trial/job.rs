//! Worker-side operations. No AppState, publication receipt or project writer
//! crosses this boundary. The owner checks live authorization after loading.
use super::{Computation, TrialFailure};
use rf_app::FlowRunId;
use rf_model::Flowsheet;
use rf_property_package::{LocalThermoContext, PropertyPackageProvider, prepare_local_context};
use rf_solver::{
    SolverServices,
    equation_oriented::{
        EquationControl, EquationOptions, EquationOrientedSolver, EquationProgress,
    },
};
use std::{
    ops::ControlFlow,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::SystemTime,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrialPhase {
    Load,
    Solve,
    VerifyPackage,
    Preview,
    Confirm,
}

/// Identifies both the attempt and its exact worker. A late load failure must
/// not settle the solver or verification worker of the same attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrialStep {
    pub(super) run: FlowRunId,
    pub(super) phase: TrialPhase,
}

impl TrialStep {
    pub fn run_id(&self) -> &FlowRunId {
        &self.run
    }
    pub fn phase(&self) -> TrialPhase {
        self.phase
    }

    fn worker_failed(self, message: String) -> TrialCompletion {
        TrialCompletion {
            step: self,
            reply: Reply::Failure(TrialFailure::Worker(message)),
        }
    }
}

pub(super) struct SolveInput {
    pub flow: Flowsheet,
    pub options: EquationOptions,
    pub context: LocalThermoContext,
}

pub(super) enum Work {
    Load(String),
    Solve(Box<SolveInput>),
}

#[must_use = "spawn or reject this job before dispatch"]
pub struct TrialJob {
    pub(super) step: TrialStep,
    pub(super) stop: Arc<AtomicBool>,
    pub(super) work: Work,
}

pub(super) enum Reply {
    Loaded(Box<LocalThermoContext>),
    Computed(Computation),
    Failure(TrialFailure),
    Cancelled,
}

#[must_use = "collect even cancelled jobs to release the active worker"]
pub struct TrialCompletion {
    pub(super) step: TrialStep,
    pub(super) reply: Reply,
}

/// A clonable step identifies a worker but cannot release its slot. The only
/// public completion paths consume an unstarted job or join its worker.
#[must_use = "join and collect the worker even after revocation"]
pub struct TrialWorker {
    step: TrialStep,
    handle: std::thread::JoinHandle<TrialCompletion>,
}

impl TrialWorker {
    pub fn is_finished(&self) -> bool {
        self.handle.is_finished()
    }

    pub fn join(self) -> TrialCompletion {
        self.handle.join().unwrap_or_else(|_| {
            self.step
                .worker_failed("studio.design_specifications.worker_panicked".into())
        })
    }
}

impl TrialJob {
    pub fn step(&self) -> &TrialStep {
        &self.step
    }

    pub fn reject(self, message: String) -> TrialCompletion {
        self.step.worker_failed(message)
    }

    /// Supply the current local provider (including a fresh index for cached
    /// packages) on each load. Solve uses exactly the approved loaded context.
    pub fn spawn(
        self,
        provider: impl PropertyPackageProvider + Send + 'static,
        progress: impl FnMut(EquationProgress) + Send + 'static,
    ) -> Result<TrialWorker, TrialCompletion> {
        let step = self.step.clone();
        match std::thread::Builder::new()
            .name("studio-design-trial".into())
            .spawn(move || self.execute(&provider, progress))
        {
            Ok(handle) => Ok(TrialWorker { step, handle }),
            Err(error) => Err(step.worker_failed(error.to_string())),
        }
    }

    pub(super) fn execute(
        self,
        provider: &impl PropertyPackageProvider,
        progress: impl FnMut(EquationProgress),
    ) -> TrialCompletion {
        let mut control = Control {
            stop: self.stop,
            progress,
        };
        let reply = if control.cancelled() {
            Reply::Cancelled
        } else {
            match self.work {
                Work::Load(id) => match provider
                    .load_package(&id, SystemTime::now())
                    .and_then(prepare_local_context)
                {
                    Ok(context) => Reply::Loaded(Box::new(context)),
                    Err(error) => Reply::Failure(TrialFailure::Package(Box::new(error))),
                },
                Work::Solve(input) => {
                    let services = SolverServices {
                        thermo: input.context.thermo(),
                        flash_solver: input.context.tp_flash(),
                    };
                    Reply::Computed(
                        EquationOrientedSolver
                            .solve_controlled(&services, &input.flow, &input.options, &mut control)
                            .map(Box::new),
                    )
                }
            }
        };
        TrialCompletion {
            step: self.step,
            reply: if control.cancelled() {
                Reply::Cancelled
            } else {
                reply
            },
        }
    }
}

struct Control<F> {
    stop: Arc<AtomicBool>,
    progress: F,
}

impl<F> Control<F> {
    fn cancelled(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }
}

impl<F: FnMut(EquationProgress)> EquationControl for Control<F> {
    fn checkpoint(&mut self, progress: EquationProgress) -> ControlFlow<()> {
        if self.cancelled() {
            return ControlFlow::Break(());
        }
        (self.progress)(progress);
        if self.cancelled() {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    }
}
