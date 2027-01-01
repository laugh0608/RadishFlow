//! Desktop orchestration. All writes stay on the owning app thread, through
//! typed Studio actions. Cache access and numerical work run off that thread.
mod dispatch;
mod source;

use super::{
    Capability, CheckedDesign, DesignBasis, DesignTask, Issue,
    forward::{ForwardCheck, ForwardError, Restoration, TargetComparison},
    trial::{
        AdoptionDiff, AdoptionError, AdoptionPreview, AdoptionWorker, TrialCompletion, TrialPhase,
        TrialReport, TrialSession, TrialWorker,
    },
};
use crate::{FlowResultReview, WorkspaceRunSummary, flow_actions::FlowEditAccess};
use rf_solver::equation_oriented::EquationProgress;
use rf_types::RfError;
use rf_ui::{AppState, FlowExecutionQualification, flow_plan::FlowPlanGeneration};
use source::{BindingWorker, Source};
use std::{
    cell::RefCell,
    fmt,
    rc::Rc,
    sync::{Arc, Mutex},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    FromResult,
    Check,
    Start,
    Preview,
    Confirm,
    Cancel,
    Restore,
    RunForward,
    Poll,
}

#[derive(Debug)]
pub enum Problem {
    Input(Issue),
    Source(RfError),
    Adoption(AdoptionError),
    Forward(ForwardError),
    Outdated,
}

impl From<Issue> for Problem {
    fn from(issue: Issue) -> Self {
        Self::Input(issue)
    }
}

impl From<AdoptionError> for Problem {
    fn from(error: AdoptionError) -> Self {
        match error {
            AdoptionError::Ineligible(issue) => Self::Input(issue),
            _ => Self::Adoption(error),
        }
    }
}

impl From<ForwardError> for Problem {
    fn from(error: ForwardError) -> Self {
        match error {
            ForwardError::Ineligible(issue) => Self::Input(issue),
            _ => Self::Forward(error),
        }
    }
}

pub type SharedSession = Rc<RefCell<Session>>;

/// No app reference or callback crosses the shell / runtime boundary.
#[derive(Clone)]
pub struct Request {
    session: SharedSession,
    command: Command,
    access: FlowEditAccess,
    other_busy: bool,
    preview: Option<rf_app::FlowRunId>,
}

impl fmt::Debug for Request {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Design").field(&self.command).finish()
    }
}

impl Request {
    pub fn new(
        session: &SharedSession,
        command: Command,
        access: FlowEditAccess,
        other_busy: bool,
    ) -> Self {
        Self {
            session: session.clone(),
            command,
            access,
            other_busy,
            preview: session.borrow().preview().map(|p| p.id().clone()),
        }
    }
}

struct Loading {
    worker: BindingWorker,
    import: bool,
    qualification: FlowExecutionQualification,
    draft: FlowPlanGeneration,
    result: FlowResultReview,
}

enum Worker {
    Binding(Box<Loading>),
    Trial(Result<TrialWorker, TrialCompletion>),
    Adoption(AdoptionWorker),
}

impl Worker {
    fn finished(&self) -> bool {
        match self {
            Self::Binding(job) => job.worker.is_finished(),
            Self::Trial(Ok(worker)) => worker.is_finished(),
            Self::Trial(Err(_)) => true,
            Self::Adoption(worker) => worker.is_finished(),
        }
    }
}

struct Active {
    lease: Rc<()>,
    worker: Worker,
}

pub struct Forward {
    check: ForwardCheck,
    diff: AdoptionDiff,
    restoration: Option<Restoration>,
    review: Option<(Box<WorkspaceRunSummary>, Option<TargetComparison>)>,
    stale: bool,
}

impl Forward {
    pub fn diff(&self) -> &AdoptionDiff {
        &self.diff
    }
    pub fn restored(&self) -> Option<&Restoration> {
        self.restoration.as_ref()
    }
    pub fn stale(&self) -> bool {
        self.stale
    }
    pub fn result(&self) -> Option<(&WorkspaceRunSummary, Option<&TargetComparison>)> {
        self.review.as_ref().map(|(s, c)| (s.as_ref(), c.as_ref()))
    }
}

/// Kept outside window projections. The desktop retains the session through
/// cancellation until the last worker has finished and its receipt is drained.
pub struct Session {
    task: DesignTask,
    observed: Option<f64>,
    capabilities: Option<[Capability; 4]>,
    checked: Option<CheckedDesign>,
    source: Option<Source>,
    basis: Option<Rc<DesignBasis>>,
    trial: TrialSession,
    preview: Option<AdoptionPreview>,
    forward: Option<Forward>,
    active: Option<Active>,
    progress: Arc<Mutex<Option<EquationProgress>>>,
    problem: Option<Problem>,
    cancelled: bool,
}

impl Session {
    pub fn new(app: &AppState) -> SharedSession {
        Rc::new(RefCell::new(Self {
            task: DesignTask::new(app),
            observed: None,
            capabilities: None,
            checked: None,
            source: None,
            basis: None,
            trial: TrialSession::default(),
            preview: None,
            forward: None,
            active: None,
            progress: Default::default(),
            problem: None,
            cancelled: false,
        }))
    }

    pub fn task(&self) -> &DesignTask {
        &self.task
    }
    pub fn observed(&self) -> Option<f64> {
        self.observed
    }
    pub fn checked(&self) -> Option<&CheckedDesign> {
        self.checked.as_ref()
    }
    pub fn report(&self) -> Option<&TrialReport> {
        self.trial.settled()
    }
    pub fn problem(&self) -> Option<&Problem> {
        self.problem.as_ref()
    }
    pub fn preview(&self) -> Option<&AdoptionPreview> {
        self.preview.as_ref()
    }
    pub fn forward(&self) -> Option<&Forward> {
        self.forward.as_ref()
    }
    pub fn forward_pending(&self) -> bool {
        self.forward
            .as_ref()
            .is_some_and(|f| f.check.pending().is_some())
    }
    pub fn busy(&self) -> bool {
        self.active.is_some() || self.forward_pending()
    }
    /// A plain editable draft holds no result or privilege to invalidate.
    pub fn needs_poll(&self) -> bool {
        self.active.is_some()
            || self.checked.is_some()
            || self.observed.is_some()
            || self.report().is_some()
            || self.forward.as_ref().is_some_and(|f| !f.stale)
    }
    pub fn cancelled(&self) -> bool {
        self.cancelled
    }
    pub fn phase(&self) -> Option<TrialPhase> {
        self.trial.pending().map(|p| p.phase())
    }
    pub fn progress(&self) -> Option<EquationProgress> {
        self.progress.lock().expect("design progress").clone()
    }

    pub fn edit(&mut self, show: impl FnOnce(&mut DesignTask, Option<&[Capability; 4]>) -> bool) {
        let generation = self.task.generation.clone();
        let changed = show(&mut self.task, self.capabilities.as_ref());
        if changed || !Arc::ptr_eq(&generation, &self.task.generation) {
            self.clear_candidate();
            self.problem = None;
            self.cancelled = false;
        }
    }

    fn clear_candidate(&mut self) {
        self.trial.invalidate();
        self.checked = None;
        self.capabilities = None;
        self.preview = None;
    }
}
