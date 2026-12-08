use super::CalculationClient;
use super::CalculationPurpose;
use super::CalculationRequest;
use super::CalculationResult;
use super::CalculationWorker;
use super::ControlError;
use super::ControlRuntime;
use super::ControlTime;
use super::ExitKind;
use super::ManagementState;
use super::NativeCycle;
use super::NativeDriver;
use super::OutputUpdate;
use super::Resumed;
use super::RunningPreview;
use super::RuntimeTime;
use super::SchedulingState;
use crate::Config;
use crate::DiagnosticCategory;
use crate::DiagnosticFailure;
use crate::DiagnosticLog;
use crate::DiagnosticOperation;
use crate::Foreground;
use crate::ManualCommand;
use crate::ManualOutcome;
use crate::Native;
use crate::NativeExit;
use crate::NativeFailure;
use crate::NativeWake;
use crate::PreviousWindow;
use crate::RecentApp;
use crate::SuppressionState;
use crate::WindowsZone;
use crate::elapsed_since_boot;
use crate::read_foreground;
use jiff::SignedDuration;
use jiff::Timestamp;
use jiff::civil::Time;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::collections::VecDeque;
use std::fmt;
use std::io;
use std::ops::Range;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::OnceLock;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::AtomicU8;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::Duration;
use std::time::Instant;

#[cfg(test)]
mod tests;

thread_local! {
    static CONTROLLER_THREAD: Cell<bool> = const { Cell::new(false) };
}

#[cfg(test)]
pub(crate) fn mark_controller_thread() {
    CONTROLLER_THREAD.set(true);
}

/// Identify a Windows or user event requiring fresh scheduling inputs.
#[derive(Clone, Copy, Debug)]
pub enum Recompute {
    /// Stop Preview and use the changed clock or zone immediately.
    Clock,
    /// Reevaluate current foreground and scheduling after session unlock.
    Unlock,
    /// Refresh once for a distinct taskbar recreation epoch.
    Taskbar(u64),
    /// Retry scheduling and expedite pending native recovery.
    Retry,
}

/// A schedule and its playback start, captured together when Preview is
/// selected.
#[derive(Clone, Debug)]
pub struct PreviewSelection {
    pub(crate) config: Arc<Config>,
    pub(crate) selected_at: Instant,
    wall: Timestamp,
    #[cfg(feature = "graph-measurement")]
    measured: Option<ControlTime>,
}

impl PreviewSelection {
    /// Capture the configuration and both playback clocks before queueing
    /// Preview.
    pub fn new(config: Arc<Config>) -> Self {
        Self {
            config,
            selected_at: Instant::now(),
            wall: Timestamp::now(),
            #[cfg(feature = "graph-measurement")]
            measured: crate::activity::clock().map(|time| time.output),
        }
    }

    fn entered(&self, origin: Instant) -> Option<ControlTime> {
        #[cfg(feature = "graph-measurement")]
        if let Some(time) = self.measured {
            return Some(time);
        }
        Some(ControlTime {
            wall: self.wall,
            elapsed: self.selected_at.checked_duration_since(origin)?,
        })
    }

    pub(crate) fn deadline(&self) -> Instant {
        self.selected_at + Duration::from_secs(self.config.input().preview_seconds.unsigned_abs())
    }
}

/// Send one ordered state-changing intent to the sole controller worker.
#[derive(Clone, Debug)]
pub enum ControllerCommand {
    /// Apply a new accepted configuration without a fade.
    ///
    /// - While Preview plays, a changed schedule applies when playback ends.
    Configure {
        /// The accepted configuration.
        config: Arc<Config>,
        /// The configuration owner's revision, reported once applied.
        revision: u64,
    },
    /// Start or stop the independent one-hour override.
    Manual(ManualCommand),
    /// Capture the accepted configuration and start independent calculation.
    /// Recheck it and availability before native playback.
    Preview(PreviewSelection),
    /// Stop playback and restore current live control.
    StopPreview,
    /// Record a UI operation outcome using only sanitized diagnostic data.
    Diagnostic {
        /// Operation whose failure or recovery changed.
        operation: DiagnosticOperation,
        /// Failure category and technical code, or successful recovery.
        result: Result<(), DiagnosticFailure>,
    },
    /// Process an already resolved foreground observation.
    Foreground {
        /// Current foreground identity and window title.
        foreground: Foreground,
        /// Previous foreground window's executable and the title it had when
        /// focus moved from it to a window of another executable, or none
        /// when that window closed or its title could not be read.
        previous: Option<PreviousWindow>,
    },
    /// Recompute after a Windows notification or explicit Retry.
    Recompute(Recompute),
    /// Stop Preview on session lock while retaining ordinary control.
    Lock,
    /// Cancel obsolete work without exit cleanup.
    Suspend,
    /// Reconcile one wake even when an advance suspend notice was missed.
    Resume {
        /// Stable identifier shared by notifications for the same wake.
        epoch: u64,
        /// Fresh foreground identity at resume.
        foreground: Foreground,
    },
}

impl ControllerCommand {
    fn interrupts_output(&self) -> bool {
        matches!(
            self,
            Self::Manual(_)
                | Self::Preview(_)
                | Self::StopPreview
                | Self::Lock
                | Self::Suspend
                | Self::Resume { .. }
                | Self::Recompute(Recompute::Clock)
        )
    }

    pub(crate) fn bytes(&self) -> usize {
        let input = match self {
            Self::Preview(selection) => Some(selection.config.input()),
            Self::Configure { config, .. } => Some(config.input()),
            Self::Manual(_)
            | Self::StopPreview
            | Self::Diagnostic { .. }
            | Self::Foreground { .. }
            | Self::Recompute(_)
            | Self::Lock
            | Self::Suspend
            | Self::Resume { .. } => None,
        };
        let payload = if let Some(input) = input {
            input
                .wake
                .len()
                .saturating_add(input.bedtime.len())
                .saturating_add(
                    input
                        .suppression
                        .iter()
                        .chain(&input.exclusions)
                        .map(|entry| {
                            entry
                                .executable
                                .len()
                                .saturating_add(entry.name.len())
                                .saturating_add(entry.title.len())
                                .saturating_add(entry.path.as_ref().map_or(0, String::len))
                                .saturating_add(size_of::<crate::AppEntry>())
                        })
                        .fold(0_usize, usize::saturating_add),
                )
        } else {
            match self {
                Self::Foreground {
                    foreground:
                        Foreground::Application {
                            executable,
                            path,
                            title,
                        },
                    ..
                }
                | Self::Resume {
                    foreground:
                        Foreground::Application {
                            executable,
                            path,
                            title,
                        },
                    ..
                } => executable
                    .len()
                    .saturating_add(path.as_os_str().len())
                    .saturating_add(title.as_ref().map_or(0, String::len)),
                Self::Foreground {
                    foreground: Foreground::Unknown | Foreground::Shell | Foreground::Transient,
                    ..
                }
                | Self::Resume {
                    foreground: Foreground::Unknown | Foreground::Shell | Foreground::Transient,
                    ..
                }
                | Self::Configure { .. }
                | Self::Manual(_)
                | Self::Preview(_)
                | Self::StopPreview
                | Self::Diagnostic { .. }
                | Self::Recompute(_)
                | Self::Lock
                | Self::Suspend => 0,
            }
        };
        size_of::<Self>().saturating_add(payload)
    }
}

/// Report a processed command independently of native health.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommandOutcome {
    /// Apply the command to runtime or accepted configuration.
    Applied,
    /// Reject the action under current availability or playback rules.
    Unavailable,
}

/// Retain one command's result independently of later snapshots.
#[derive(Debug)]
pub struct CommandReceipt {
    /// Match the command to published controller state.
    pub id: u64,
    /// Monotonic instant at which the queue admitted this command.
    pub submitted_at: Instant,
    /// Initial calculation revision for Edit or Preview graph results.
    pub calculation: Option<u64>,
    /// Receive once, using `try_recv` on the UI thread.
    ///
    /// - Dropping the receiver does not cancel the command.
    /// - Disconnection without a result means completion was not reported;
    ///   partial effects may have occurred before shutdown or worker failure.
    pub completion: mpsc::Receiver<CommandOutcome>,
}

/// Publish immutable controller state without waiting for native operations.
#[derive(Clone, Debug)]
pub struct ControllerSnapshot {
    /// Accepted configuration.
    pub accepted: Option<Arc<Config>>,
    /// Last scheduled output, excluding Preview and suppression.
    pub last_scheduled: Option<u16>,
    /// Active schedule availability.
    pub scheduling: SchedulingState,
    /// Whether Circadia manages Night light or is changing that state.
    pub management: ManagementState,
    /// Captured playback timeline, independent of native latency.
    pub preview: Option<RunningPreview>,
    /// Instant from which `preview` start and end times are measured.
    pub origin: Instant,
    /// Current calculation, the captured Preview curve while Preview plays.
    pub calculation: Option<Arc<CalculationResult>>,
    /// Whether playback has entered, including pending curve calculation.
    pub preview_active: bool,
    /// Logical deadline from `origin`, including pending Preview calculation.
    pub preview_deadline: Option<Duration>,
    /// Current independent suppression sources and the manual deadline.
    pub suppression: SuppressionState,
    /// Most recent eligible executable identities and membership.
    pub recent: Vec<RecentApp>,
    /// Latest command acknowledgement and its outcome.
    pub command: Option<(u64, CommandOutcome)>,
    /// Outstanding native failures with sanitized display and diagnostic data.
    pub native_errors: BTreeMap<DiagnosticOperation, Arc<NativeFailure>>,
    /// Revision of the last applied `Configure` command, or zero.
    pub configured_revision: u64,
    /// Output evaluation error discovered outside the calculation worker.
    pub control_error: Option<Arc<ControlError>>,
    /// Whether the native worker has stopped accepting commands.
    pub stopped: bool,
}

struct Envelope {
    id: u64,
    command: ControllerCommand,
    calculation: Option<u64>,
    completion: mpsc::SyncSender<CommandOutcome>,
}

#[derive(Default)]
struct Queue {
    commands: VecDeque<Envelope>,
    bytes: usize,
    sequence: u64,
    resume_epoch: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum ExitRequest {
    None,
    /// The worker's run ended without an exit request.
    Stopped,
    Quit,
    SessionEnd,
    Panic,
}

impl ExitRequest {
    fn decode(value: u8) -> Self {
        [
            Self::None,
            Self::Stopped,
            Self::Quit,
            Self::SessionEnd,
            Self::Panic,
        ]
        .into_iter()
        .find(|request| *request as u8 == value)
        .unwrap_or(Self::Panic)
    }

    fn replaces(self, current: Self) -> bool {
        match self {
            Self::None => false,
            Self::Stopped | Self::Quit => current == Self::None,
            Self::SessionEnd | Self::Panic => true,
        }
    }
}

impl From<ExitKind> for ExitRequest {
    fn from(kind: ExitKind) -> Self {
        match kind {
            ExitKind::Quit => Self::Quit,
            ExitKind::SessionEnd => Self::SessionEnd,
            ExitKind::Panic => Self::Panic,
        }
    }
}

struct Shared {
    origin: Instant,
    queue: Mutex<Queue>,
    latest: Mutex<Option<Arc<ControllerSnapshot>>>,
    generation: AtomicU64,
    exit: AtomicU8,
    finished: AtomicBool,
    wake: Arc<NativeWake>,
    calculation: CalculationClient,
    notify: Arc<dyn Fn() -> io::Result<()> + Send + Sync>,
}

impl Shared {
    fn exit(&self) -> ExitRequest {
        ExitRequest::decode(self.exit.load(Ordering::Acquire))
    }

    fn stopping(&self) -> bool {
        self.exit() != ExitRequest::None
    }

    fn request(&self, request: ExitRequest) {
        let mut current = self.exit.load(Ordering::Acquire);
        while request.replaces(ExitRequest::decode(current)) {
            match self.exit.compare_exchange_weak(
                current,
                request as u8,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => break,
                Err(actual) => current = actual,
            }
        }
    }
}

struct StopAdmission(Arc<Shared>);

impl Drop for StopAdmission {
    fn drop(&mut self) {
        self.0.request(ExitRequest::Stopped);
        let mut queue = self
            .0
            .queue
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        queue.commands.clear();
        queue.bytes = 0;
        drop(queue);
        self.0.finished.store(true, Ordering::Release);
        drop((self.0.notify)());
    }
}

/// Submit bounded ordered commands and read immutable published results.
#[derive(Clone)]
pub struct ControllerClient(Arc<Shared>);

impl fmt::Debug for ControllerClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ControllerClient").finish_non_exhaustive()
    }
}

impl ControllerClient {
    pub(crate) fn is_stopping(&self) -> bool {
        self.0.stopping()
    }

    pub(crate) fn is_finished(&self) -> bool {
        self.0.finished.load(Ordering::Acquire)
    }

    /// Enqueue a command without waiting for a native call or disk operation.
    ///
    /// - Success acknowledges admission, not command completion.
    /// - Configure and Preview graph calculation starts independently of native
    ///   work.
    ///
    /// # Errors
    /// Report stopped admission, queue saturation, synchronization, or wake
    /// failure.
    pub fn submit(&self, command: ControllerCommand) -> io::Result<CommandReceipt> {
        let mut queue = self
            .0
            .queue
            .lock()
            .map_err(|_error| io::Error::other("controller queue lock failed"))?;
        if self.0.stopping() {
            return Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "controller stopped",
            ));
        }
        let bytes = queue.bytes.saturating_add(command.bytes());
        if queue.commands.len() >= super::COMMAND_QUEUE_CAPACITY
            || bytes > super::COMMAND_QUEUE_BYTES
        {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "controller command queue is full",
            ));
        }
        let id = queue
            .sequence
            .checked_add(1)
            .ok_or_else(|| io::Error::other("controller command sequence exhausted"))?;
        let submitted_at = Instant::now();
        let request = match &command {
            ControllerCommand::Preview(selection) => selection
                .entered(self.0.origin)
                .filter(|_| submitted_at < selection.deadline())
                .map(|entered| {
                    (
                        selection.config.as_ref().clone(),
                        CalculationPurpose::Preview,
                        entered.wall,
                    )
                }),
            ControllerCommand::Configure { config, .. } => {
                let at = Timestamp::now();
                #[cfg(feature = "graph-measurement")]
                let at = crate::activity::clock().map_or(at, |time| time.output.wall);
                Some((config.as_ref().clone(), CalculationPurpose::Schedule, at))
            }
            ControllerCommand::Manual(_)
            | ControllerCommand::StopPreview
            | ControllerCommand::Diagnostic { .. }
            | ControllerCommand::Foreground { .. }
            | ControllerCommand::Recompute(_)
            | ControllerCommand::Lock
            | ControllerCommand::Suspend
            | ControllerCommand::Resume { .. } => None,
        };
        let calculation = request
            .map(|(config, purpose, at)| {
                self.0.calculation.submit(CalculationRequest {
                    config,
                    at,
                    purpose,
                })
            })
            .transpose()?;
        let interrupts = match &command {
            ControllerCommand::Resume { epoch, .. } => queue.resume_epoch != Some(*epoch),
            ControllerCommand::Configure { .. }
            | ControllerCommand::Manual(_)
            | ControllerCommand::Preview(_)
            | ControllerCommand::StopPreview
            | ControllerCommand::Diagnostic { .. }
            | ControllerCommand::Foreground { .. }
            | ControllerCommand::Recompute(_)
            | ControllerCommand::Lock
            | ControllerCommand::Suspend => command.interrupts_output(),
        };
        if let ControllerCommand::Resume { epoch, .. } = &command {
            queue.resume_epoch = Some(*epoch);
        }
        if interrupts {
            self.0.generation.store(id, Ordering::Release);
        }
        queue.sequence = id;
        queue.bytes = bytes;
        let (completion, received) = mpsc::sync_channel(1);
        queue.commands.push_back(Envelope {
            id,
            command,
            calculation,
            completion,
        });
        drop(queue);
        self.0.wake.signal()?;
        Ok(CommandReceipt {
            id,
            submitted_at,
            calculation,
            completion: received,
        })
    }

    /// Read the latest snapshot without acquiring the native worker's state.
    ///
    /// # Errors
    /// Report poisoned snapshot synchronization.
    pub fn snapshot(&self) -> io::Result<Option<Arc<ControllerSnapshot>>> {
        self.0
            .latest
            .lock()
            .map(|latest| latest.clone())
            .map_err(|_error| io::Error::other("controller snapshot lock failed"))
    }

    #[cfg(feature = "graph-measurement")]
    pub(crate) fn measurement_wake(&self) -> io::Result<()> {
        self.0.wake.signal()
    }

    /// Read independently calculated graph results while native output blocks.
    pub fn calculations(&self) -> CalculationClient {
        self.0.calculation.clone()
    }

    /// Stop admission and request exit without waiting for native work.
    ///
    /// - `SessionEnd` or `Panic` replaces an earlier `Quit` and ends its fade;
    ///   `Quit` does not replace an earlier request.
    ///
    /// # Errors
    /// Report a failed wake operation.
    pub fn request_exit(&self, kind: ExitKind) -> io::Result<()> {
        self.0.request(kind.into());
        self.0.wake.signal()
    }

    pub(crate) fn finish_after_panic(
        &self,
        deadline: &OnceLock<Instant>,
        wait: Duration,
        record: &dyn Fn(Option<bool>),
    ) {
        if CONTROLLER_THREAD.try_with(Cell::get).unwrap_or(false) {
            return;
        }
        // Several aborting panics can reach the hook; later calls share the
        // first deadline instead of extending it.
        let mut requested = false;
        let deadline = *deadline.get_or_init(|| {
            requested = true;
            record(None);
            drop(self.request_exit(ExitKind::Panic));
            Instant::now()
                .checked_add(wait)
                .unwrap_or_else(Instant::now)
        });
        while !self.is_finished() {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                break;
            }
            std::thread::sleep(remaining.min(Duration::from_millis(10)));
        }
        if requested {
            record(Some(self.is_finished()));
        }
    }
}

/// Preserve independent exit and worker outcomes for the application boundary.
#[derive(Debug)]
pub struct ControllerExit {
    /// Independent native cleanup and off attempts, absent before native
    /// access.
    pub native: Option<NativeExit>,
    /// Native worker completion or infrastructure failure.
    pub worker: io::Result<()>,
    /// Calculation worker completion or infrastructure failure.
    pub calculation: io::Result<()>,
}

/// Own the native and calculation threads until explicit graceful shutdown.
pub struct ControllerWorker {
    client: ControllerClient,
    thread: Option<JoinHandle<(Option<NativeExit>, io::Result<()>)>>,
    calculation: Option<CalculationWorker>,
}

impl fmt::Debug for ControllerWorker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ControllerWorker")
            .field("client", &self.client)
            .finish_non_exhaustive()
    }
}

impl ControllerWorker {
    /// Start the workers after the application establishes single-instance
    /// ownership.
    ///
    /// - `config` is the startup selection, or none during a configuration
    ///   error; without it the worker does not access Night light.
    /// - Keep `notify` nonblocking, thread-safe, and free of panics.
    /// - Normal startup can change live Night light after prerequisites pass.
    ///
    /// # Errors
    /// Report invalid executable identity or worker creation failure.
    pub fn start(
        running_executable: &str,
        config: Option<Arc<Config>>,
        notify: impl Fn() -> io::Result<()> + Send + Sync + 'static,
    ) -> io::Result<Self> {
        Self::with_native(
            running_executable,
            config,
            notify,
            Native::new(),
            read_foreground,
        )
    }

    pub(crate) fn with_native(
        running_executable: &str,
        config: Option<Arc<Config>>,
        notify: impl Fn() -> io::Result<()> + Send + Sync + 'static,
        native: Native,
        foreground: impl FnMut() -> Foreground + Send + 'static,
    ) -> io::Result<Self> {
        let runtime = ControlRuntime::new(running_executable).map_err(io::Error::other)?;
        let wake = Arc::new(NativeWake::new()?);
        let notify: Arc<dyn Fn() -> io::Result<()> + Send + Sync> = Arc::new(notify);
        let calculation_wake = Arc::clone(&wake);
        let calculation_notify = Arc::clone(&notify);
        let calculation = CalculationWorker::start(move || {
            calculation_wake.signal()?;
            calculation_notify()
        })?;
        let shared = Arc::new(Shared {
            origin: Instant::now(),
            queue: Mutex::new(Queue::default()),
            latest: Mutex::new(None),
            generation: AtomicU64::new(0),
            exit: AtomicU8::new(ExitRequest::None as u8),
            finished: AtomicBool::new(false),
            wake,
            calculation: calculation.client(),
            notify,
        });
        let client = ControllerClient(Arc::clone(&shared));
        #[cfg(feature = "output-measurement")]
        crate::measurement::bind_origin(shared.origin);
        let dispatch = tracing::dispatcher::get_default(Clone::clone);
        let thread = std::thread::Builder::new()
            .name("circadia-controller".into())
            .spawn(move || {
                let _log = tracing::dispatcher::set_default(&dispatch);
                CONTROLLER_THREAD.set(true);
                let _admission = StopAdmission(Arc::clone(&shared));
                let mut worker = Worker::new(config, runtime, shared, native, foreground);
                let result = worker.run();
                if let Err(error) = &result {
                    tracing::error!(
                        error = error as &(dyn std::error::Error + 'static),
                        "controller worker stopped"
                    );
                }
                worker.shared.request(ExitRequest::Stopped);
                let faded = worker.fade_before_exit();
                let exit = worker.driver.exit();
                for failure in exit
                    .iter()
                    .flat_map(|exit| [&exit.preview, &exit.off])
                    .filter_map(|result| result.as_ref().err())
                {
                    worker
                        .log
                        .failure(failure.operation(), failure.diagnostic());
                }
                let published = worker.publish();
                (exit, result.and(faded).and(published))
            });
        let thread = match thread {
            Ok(thread) => thread,
            Err(error) => {
                let cleanup = calculation.shutdown();
                return Err(io::Error::other(WorkerStartFailure {
                    thread: error,
                    calculation: cleanup.err(),
                }));
            }
        };
        Ok(Self {
            client,
            thread: Some(thread),
            calculation: Some(calculation),
        })
    }

    /// Clone nonblocking access to the workers.
    pub fn client(&self) -> ControllerClient {
        self.client.clone()
    }

    /// Request `Quit` unless another exit was requested, then wait for the
    /// current native call, the exit fade, the independent exit attempts, and
    /// both workers.
    pub fn shutdown(mut self) -> ControllerExit {
        self.finish()
    }

    fn finish(&mut self) -> ControllerExit {
        let signal = self.client.request_exit(ExitKind::Quit);
        let joined = self.thread.take().map(JoinHandle::join);
        let (native, worker) = match joined {
            Some(Ok(result)) => result,
            Some(Err(_panic)) => (None, Err(io::Error::other("controller worker panicked"))),
            None => (None, Ok(())),
        };
        let calculation = self
            .calculation
            .take()
            .map_or(Ok(()), CalculationWorker::shutdown);
        ControllerExit {
            native,
            worker: worker.and(signal),
            calculation,
        }
    }
}

impl Drop for ControllerWorker {
    fn drop(&mut self) {
        drop(self.finish());
    }
}

#[derive(Debug)]
struct WorkerStartFailure {
    thread: io::Error,
    calculation: Option<io::Error>,
}

impl fmt::Display for WorkerStartFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.calculation.is_some() {
            f.write_str("starting the controller and stopping its calculation worker")
        } else {
            f.write_str("starting the controller worker")
        }
    }
}

impl std::error::Error for WorkerStartFailure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.thread)
    }
}

struct Worker<F> {
    shared: Arc<Shared>,
    origin: Instant,
    driver: NativeDriver,
    accepted: Option<Arc<Config>>,
    management: ManagementState,
    command: Option<(u64, CommandOutcome)>,
    configured_revision: u64,
    native_errors: BTreeMap<DiagnosticOperation, Arc<NativeFailure>>,
    control_error: Option<Arc<ControlError>>,
    schedule_window: Option<ScheduleWindow>,
    taskbar_epoch: Option<u64>,
    log: DiagnosticLog,
    preview_run: PreviewRun,
    foreground: F,
}

struct ScheduleWindow {
    usable: Range<Timestamp>,
    refresh: Timestamp,
}

#[derive(Clone, Copy)]
enum PreviewRun {
    None,
    Pending,
    Playing,
}

impl<F: FnMut() -> Foreground> Worker<F> {
    fn new(
        config: Option<Arc<Config>>,
        runtime: ControlRuntime,
        shared: Arc<Shared>,
        native: Native,
        foreground: F,
    ) -> Self {
        Self {
            origin: shared.origin,
            shared,
            driver: NativeDriver::new(runtime, native),
            accepted: config,
            management: ManagementState::Off,
            command: None,
            configured_revision: 0,
            native_errors: BTreeMap::new(),
            control_error: None,
            schedule_window: None,
            taskbar_epoch: None,
            log: DiagnosticLog::default(),
            preview_run: PreviewRun::None,
            foreground,
        }
    }

    fn now(&self) -> RuntimeTime {
        time(self.origin)
    }

    fn recalculate(&mut self, update: OutputUpdate, prepared: Option<u64>) -> io::Result<()> {
        let now = self.now();
        if update != OutputUpdate::Apply
            && self.driver.runtime().preview_active()
            && self.accepted_schedule_differs()
            && self.accepted_managing()
        {
            return self
                .driver
                .runtime_mut()
                .foreground(&(self.foreground)(), None, now)
                .map_err(io::Error::other);
        }
        let request = self
            .driver
            .runtime_mut()
            .configure(self.accepted.as_deref(), update, now)
            .map_err(io::Error::other)?;
        self.driver
            .runtime_mut()
            .foreground(&(self.foreground)(), None, now)
            .map_err(io::Error::other)?;
        if let Some(request) = request {
            // A Configure prepares a Schedule calculation at submission;
            // reusing it would replace the Preview request of a
            // queued or playing Preview.
            let revision = match prepared {
                Some(revision)
                    if request.purpose == CalculationPurpose::Schedule
                        && self.shared.calculation.is_current(revision)? =>
                {
                    revision
                }
                Some(_) | None => self.shared.calculation.submit(request)?,
            };
            self.driver.runtime_mut().expect_calculation(revision);
        }
        Ok(())
    }

    fn apply_queued(&mut self, commands: VecDeque<Envelope>) -> io::Result<()> {
        // A command can make the schedule the output target, and evaluating
        // the schedule fails outside its calculated interval. A command can
        // arrive before the resume or clock-change notification, so recompute
        // first. Outside the usable range, recompute as for a clock change: a
        // plain recalculation keeps a Preview, whose end then evaluates the
        // outdated schedule.
        let now = self.now();
        let wall = now.output.wall;
        let usable = self
            .schedule_window
            .as_ref()
            .map(|window| window.usable.contains(&wall));
        let due = self
            .schedule_window
            .as_ref()
            .is_some_and(|window| wall >= window.refresh);
        if usable == Some(false) {
            self.schedule_window = None;
            self.recompute(Recompute::Clock, now)?;
        } else if due {
            #[cfg(feature = "graph-measurement")]
            crate::activity::record(crate::ActivityEvent::DateRecompute);
            self.schedule_window = None;
            self.recalculate(OutputUpdate::Fade, None)?;
        }
        let admission = Arc::clone(&self.shared);
        for command in commands
            .into_iter()
            .take_while(|_command| !admission.stopping())
        {
            self.apply(command)?;
        }
        self.apply_calculation()?;
        self.apply_deferred()
    }

    fn run(&mut self) -> io::Result<()> {
        self.recalculate(OutputUpdate::Fade, None)?;
        while !self.shared.stopping() {
            let (commands, generation) = {
                let mut queue = self
                    .shared
                    .queue
                    .lock()
                    .map_err(|_error| io::Error::other("controller queue lock failed"))?;
                queue.bytes = 0;
                (
                    std::mem::take(&mut queue.commands),
                    self.shared.generation.load(Ordering::Acquire),
                )
            };
            self.apply_queued(commands)?;
            self.publish()?;
            let origin = self.origin;
            let shared = Arc::clone(&self.shared);
            let cycle = self.driver.cycle(
                || time(origin),
                || !shared.stopping() && shared.generation.load(Ordering::Acquire) == generation,
            );
            match cycle {
                Ok(report) => self.native_result(report)?,
                Err(error) => self.evaluation_error(error)?,
            }
            self.apply_deferred()?;
            if self.shared.stopping() {
                break;
            }
            let observed = self
                .driver
                .observe(|| time(origin))
                .map_err(io::Error::other)?;
            self.native_result(observed)?;
            self.publish()?;
            let now = self.now();
            let native = match self.driver.next_deadline(now) {
                Ok(deadline) => deadline,
                Err(error) => {
                    self.evaluation_error(error)?;
                    None
                }
            };
            let date_deadline = self
                .schedule_window
                .as_ref()
                .map(|window| window.refresh.min(window.usable.end));
            let date = date_deadline.map(|date| {
                Duration::try_from(date.duration_since(now.output.wall)).unwrap_or(Duration::ZERO)
            });
            let timeout = native
                .map(|deadline| deadline.saturating_sub(now.output.elapsed))
                .into_iter()
                .chain(date)
                .min();
            #[cfg(feature = "graph-measurement")]
            crate::activity::record(crate::ActivityEvent::DateDeadline(date_deadline));
            #[cfg(feature = "graph-measurement")]
            let timeout = if crate::activity::clock().is_some() {
                None
            } else {
                timeout
            };
            let reason = self.shared.wake.wait(&self.driver.handles(), timeout)?;
            #[cfg(feature = "graph-measurement")]
            crate::activity::record(crate::ActivityEvent::WorkerWake(reason));
            #[cfg(not(feature = "graph-measurement"))]
            let _ = reason;
        }
        Ok(())
    }

    fn fade_before_exit(&mut self) -> io::Result<()> {
        let kind = match self.shared.exit() {
            ExitRequest::Quit => ExitKind::Quit,
            ExitRequest::SessionEnd => ExitKind::SessionEnd,
            // A worker failure ends `run` without an exit request.
            ExitRequest::None | ExitRequest::Stopped | ExitRequest::Panic => ExitKind::Panic,
        };
        if let Err(error) = self.driver.begin_exit(kind, self.now()) {
            crate::log::exit_step_started("exit fade");
            tracing::warn!(%error, "starting the exit fade");
            crate::log::exit_step_finished("exit fade", false);
            return Ok(());
        }
        if kind != ExitKind::Quit || !self.driver.fading_out(self.now()) {
            return Ok(());
        }
        crate::log::exit_step_started("exit fade");
        let faded = self.exit_fade();
        let finished = !self.driver.runtime().fading_out(self.now().output);
        crate::log::exit_step_finished("exit fade", faded.is_ok() && finished);
        faded
    }

    fn exit_fade(&mut self) -> io::Result<()> {
        let origin = self.origin;
        let shared = Arc::clone(&self.shared);
        let quitting = || shared.exit() == ExitRequest::Quit;
        while quitting() && self.driver.fading_out(self.now()) {
            let now = self.now();
            let deadline = match self.driver.next_deadline(now) {
                Ok(Some(deadline)) => deadline,
                Ok(None) => break,
                Err(error) => {
                    tracing::warn!(%error, "exit fade");
                    break;
                }
            };
            self.shared.wake.wait(
                &self.driver.handles(),
                Some(deadline.saturating_sub(now.output.elapsed)),
            )?;
            let mut report = match self.driver.cycle(|| time(origin), quitting) {
                Ok(report) => report,
                Err(error) => {
                    tracing::warn!(%error, "exit fade");
                    break;
                }
            };
            let error = report.control_error.take();
            self.native_result(report)?;
            if let Some(error) = error {
                tracing::warn!(%error, "exit fade");
                break;
            }
            let observed = self
                .driver
                .observe(|| time(origin))
                .map_err(io::Error::other)?;
            self.native_result(observed)?;
        }
        Ok(())
    }

    fn accepted_managing(&self) -> bool {
        self.accepted
            .as_ref()
            .is_some_and(|config| config.input().manage_night_light)
    }

    fn accepted_schedule_differs(&self) -> bool {
        self.driver
            .runtime()
            .config()
            .zip(self.accepted.as_ref())
            .is_some_and(|(current, next)| !current.same_schedule(next))
    }

    fn apply_deferred(&mut self) -> io::Result<()> {
        if !self.accepted_schedule_differs() || self.driver.runtime().preview_active() {
            return Ok(());
        }
        self.recalculate(OutputUpdate::Apply, None)
    }

    fn evaluation_error(&mut self, error: ControlError) -> io::Result<()> {
        self.calculation_failed(DiagnosticOperation::ScheduleCalculation);
        self.control_error = Some(Arc::new(error));
        self.driver.runtime_mut().output().stop();
        self.recalculate(OutputUpdate::Fade, None)
    }

    fn apply_calculation(&mut self) -> io::Result<()> {
        let Some(result) = self.shared.calculation.latest()? else {
            return Ok(());
        };
        let now = self.now();
        let wall = now.output.wall;
        // The valid interval ends one ordinary fade after the last instant at
        // which a fade toward the schedule can start and still end inside it.
        let usable = result.result.as_ref().ok().map(|schedule| {
            let fade = SignedDuration::from_millis(result.request.config.input().ordinary_fade_ms);
            let end = schedule.valid.end.checked_sub(fade);
            schedule.valid.start..end.unwrap_or(schedule.valid.start)
        });
        // A result can finish before sleep or a clock change and arrive after
        // it, even when the suspend notification is missed. Recomputing as for
        // a clock change also cancels a Preview, whose next request would
        // otherwise repeat the outdated instant.
        if usable
            .as_ref()
            .is_some_and(|usable| !usable.contains(&wall))
            && self.driver.runtime().awaits_calculation(result.revision)
        {
            self.schedule_window = None;
            return self.recompute(Recompute::Clock, now);
        }
        if !self
            .driver
            .runtime_mut()
            .calculated(Arc::clone(&result), now)
            .map_err(io::Error::other)?
        {
            return Ok(());
        }
        self.control_error = None;
        match &result.result {
            Ok(schedule) => {
                self.log.recovered(DiagnosticOperation::ScheduleCalculation);
                if schedule.solar_error.is_some() {
                    self.calculation_failed(DiagnosticOperation::SolarCalculation);
                } else {
                    self.log.recovered(DiagnosticOperation::SolarCalculation);
                }
            }
            Err(_error) => self.calculation_failed(DiagnosticOperation::ScheduleCalculation),
        }
        self.schedule_window = None;
        let (Ok(schedule), Some(usable)) = (&result.result, usable) else {
            return Ok(());
        };
        let refresh = if schedule.next_date > wall
            || result.request.purpose == CalculationPurpose::Schedule
        {
            schedule.next_date
        } else {
            // A recalculation during a Preview requests the Preview's start
            // again, so its next date stays in the past.
            match following_date(wall) {
                Ok(date) => date,
                Err(error) => {
                    self.calculation_failed(DiagnosticOperation::ScheduleCalculation);
                    self.control_error = Some(Arc::new(error.into()));
                    usable.end
                }
            }
        };
        self.schedule_window = Some(ScheduleWindow { usable, refresh });
        Ok(())
    }

    fn native_result(&mut self, report: NativeCycle) -> io::Result<()> {
        let healthy = report.attempt.as_ref().is_some_and(|attempt| {
            !attempt.cancelled && attempt.error.is_none() && report.control_error.is_none()
        });
        if healthy {
            let recovered: Vec<_> = self
                .native_errors
                .keys()
                .copied()
                .filter(|operation| *operation != DiagnosticOperation::Observation)
                .collect();
            for operation in recovered {
                self.recovered(operation);
            }
        }
        if let Some(attempt) = report.attempt {
            for error in attempt
                .error
                .into_iter()
                .chain(attempt.cleanup_error)
                .chain(attempt.observation_errors)
            {
                self.failed(error);
            }
        }
        if let Some(released) = report.released {
            self.forget_native_errors();
            for failure in [released.preview, released.off]
                .into_iter()
                .filter_map(Result::err)
            {
                self.failed(failure);
            }
        }
        if let Some(cleanup) = report.cleanup {
            match cleanup {
                Ok(()) => self.recovered(DiagnosticOperation::PreviewCleanup),
                Err(error) => self.failed(error),
            }
        }
        if let Some(errors) = report.observation {
            if errors.is_empty() {
                self.recovered(DiagnosticOperation::Observation);
            }
            for error in errors {
                self.failed(error);
            }
        }
        if let Some(error) = report.control_error {
            self.evaluation_error(error)?;
        }
        Ok(())
    }

    fn failed(&mut self, error: NativeFailure) {
        self.log.failure(error.operation(), error.diagnostic());
        self.native_errors
            .insert(error.operation(), Arc::new(error));
    }

    fn recovered(&mut self, operation: DiagnosticOperation) {
        self.native_errors.remove(&operation);
        self.log.recovered(operation);
    }

    fn forget_native_errors(&mut self) {
        for operation in std::mem::take(&mut self.native_errors).into_keys() {
            self.log.forget(operation);
        }
    }

    fn unchanged(&self, previous: &ControllerSnapshot, deadline: Option<Duration>) -> bool {
        let runtime = self.driver.runtime();
        let preview =
            |preview: &RunningPreview| (Arc::as_ptr(&preview.playback), preview.start, preview.end);
        previous.accepted == self.accepted
            && previous.last_scheduled == runtime.last_scheduled()
            && previous.scheduling == runtime.state()
            && previous.management == self.management
            && previous.preview.as_ref().map(preview) == runtime.preview().map(preview)
            && previous.origin == self.origin
            && previous.calculation.as_ref().map(Arc::as_ptr)
                == runtime.calculation().map(Arc::as_ptr)
            && previous.preview_active == runtime.preview_active()
            && previous.preview_deadline == deadline
            && previous.suppression == runtime.suppression()
            && previous.recent == runtime.recent_entries()
            && previous.command == self.command
            && previous
                .native_errors
                .iter()
                .map(|(operation, failure)| (operation, Arc::as_ptr(failure)))
                .eq(self
                    .native_errors
                    .iter()
                    .map(|(operation, failure)| (operation, Arc::as_ptr(failure))))
            && previous.configured_revision == self.configured_revision
            && previous.control_error.as_ref().map(Arc::as_ptr)
                == self.control_error.as_ref().map(Arc::as_ptr)
            && previous.stopped == self.shared.stopping()
    }

    fn publish(&mut self) -> io::Result<()> {
        self.management = self.driver.management(self.management);
        let runtime = self.driver.runtime();
        let deadline = runtime.preview_deadline().map_err(io::Error::other)?;
        if self
            .shared
            .latest
            .lock()
            .map_err(|_error| io::Error::other("controller snapshot lock failed"))?
            .as_ref()
            .is_some_and(|previous| self.unchanged(previous, deadline))
        {
            return Ok(());
        }
        let snapshot = ControllerSnapshot {
            accepted: self.accepted.clone(),
            last_scheduled: runtime.last_scheduled(),
            scheduling: runtime.state(),
            management: self.management,
            preview: runtime.preview().cloned(),
            origin: self.origin,
            calculation: runtime.calculation().cloned(),
            preview_active: runtime.preview_active(),
            preview_deadline: deadline,
            suppression: runtime.suppression(),
            recent: runtime.recent(),
            command: self.command.clone(),
            native_errors: self.native_errors.clone(),
            configured_revision: self.configured_revision,
            control_error: self.control_error.clone(),
            stopped: self.shared.stopping(),
        };
        let active = |snapshot: &ControllerSnapshot| {
            [
                snapshot
                    .accepted
                    .as_ref()
                    .is_some_and(|config| config.input().manage_night_light),
                snapshot.suppression.automatic,
                snapshot.suppression.manual(),
            ]
        };
        let current = active(&snapshot);
        let previous = self
            .shared
            .latest
            .lock()
            .map_err(|_error| io::Error::other("controller snapshot lock failed"))?
            .replace(Arc::new(snapshot));
        let previous = previous.as_deref().map_or([false; 3], active);
        for ((name, was), is) in ["management", "automatic suppression", "manual suppression"]
            .into_iter()
            .zip(previous)
            .zip(current)
        {
            if was != is {
                tracing::info!("{name} {}", if is { "started" } else { "ended" });
            }
        }
        self.record_preview();
        (self.shared.notify)()
    }

    fn record_preview(&mut self) {
        let runtime = self.driver.runtime();
        let current = match (runtime.preview(), runtime.preview_active()) {
            (Some(_), _) => PreviewRun::Playing,
            (None, true) => PreviewRun::Pending,
            (None, false) => PreviewRun::None,
        };
        let record = match (self.preview_run, current) {
            (PreviewRun::None | PreviewRun::Pending, PreviewRun::Playing) => {
                Some("preview started")
            }
            (PreviewRun::Playing, PreviewRun::None | PreviewRun::Pending) => Some("preview ended"),
            (PreviewRun::Pending, PreviewRun::None) => Some("preview not started"),
            (PreviewRun::None, PreviewRun::None | PreviewRun::Pending)
            | (PreviewRun::Pending, PreviewRun::Pending)
            | (PreviewRun::Playing, PreviewRun::Playing) => None,
        };
        if let Some(record) = record {
            tracing::info!("{record}");
        }
        self.preview_run = current;
    }

    fn preview(
        &mut self,
        config: &Config,
        entered: ControlTime,
        calculation: Option<u64>,
        now: RuntimeTime,
    ) -> io::Result<bool> {
        self.driver
            .runtime_mut()
            .advance(now)
            .map_err(io::Error::other)?;
        self.apply_deferred()?;
        let matches = self.accepted.as_deref() == Some(config);
        let request = matches
            .then(|| self.driver.runtime_mut().preview_request(entered, now))
            .flatten();
        if let Some(request) = request {
            let revision = match calculation {
                Some(revision) if self.shared.calculation.is_current(revision)? => revision,
                Some(_) | None => self.shared.calculation.submit(request)?,
            };
            self.driver.runtime_mut().expect_calculation(revision);
            Ok(true)
        } else {
            if calculation.is_some() {
                self.recalculate(OutputUpdate::Adopt, None)?;
            }
            Ok(false)
        }
    }

    fn apply(&mut self, envelope: Envelope) -> io::Result<()> {
        let now = self.now();
        let mut outcome = CommandOutcome::Applied;
        let mut expedite = false;
        match envelope.command {
            ControllerCommand::Diagnostic { operation, result } => match result {
                Ok(()) => self.log.recovered(operation),
                Err(failure) => self.log.failure(operation, failure),
            },
            ControllerCommand::Manual(command) => {
                let result = self
                    .driver
                    .runtime_mut()
                    .manual(command, now)
                    .map_err(io::Error::other)?;
                expedite = result != ManualOutcome::Unavailable;
                if !expedite {
                    outcome = CommandOutcome::Unavailable;
                }
            }
            ControllerCommand::Preview(selection) => {
                if let Some(entered) = selection.entered(self.origin) {
                    expedite =
                        self.preview(&selection.config, entered, envelope.calculation, now)?;
                }
                if !expedite {
                    tracing::info!("preview not started");
                    outcome = CommandOutcome::Unavailable;
                }
            }
            ControllerCommand::StopPreview | ControllerCommand::Lock => {
                self.driver
                    .runtime_mut()
                    .stop_preview(now)
                    .map_err(io::Error::other)?;
            }
            ControllerCommand::Foreground {
                foreground,
                previous,
            } => {
                self.driver
                    .runtime_mut()
                    .foreground(&foreground, previous.as_ref(), now)
                    .map_err(io::Error::other)?;
            }
            ControllerCommand::Recompute(Recompute::Retry) if !self.driver.runtime().managing() => {
                outcome = CommandOutcome::Unavailable;
            }
            ControllerCommand::Recompute(reason) => {
                self.recompute(reason, now)?;
            }
            ControllerCommand::Suspend => self.driver.runtime_mut().suspend(now),
            ControllerCommand::Resume { epoch, foreground } => {
                let resumed = self
                    .driver
                    .runtime_mut()
                    .resume(epoch, &foreground, now)
                    .map_err(io::Error::other)?;
                expedite = matches!(resumed, Resumed::Processed(_));
                if let Resumed::Processed(Some(request)) = resumed {
                    let revision = self.shared.calculation.submit(request)?;
                    self.driver.runtime_mut().expect_calculation(revision);
                }
            }
            ControllerCommand::Configure { config, revision } => {
                self.configured_revision = revision;
                self.accepted = Some(config);
                if self.accepted_managing() && !self.driver.runtime().managing() {
                    self.forget_native_errors();
                    expedite = true;
                }
                self.recalculate(OutputUpdate::LiveEdit, envelope.calculation)?;
            }
        }
        if expedite {
            self.driver.expedite(self.now().output.elapsed);
        }
        // Several commands can run between publications, so a run that a
        // later command in the same batch ends is recorded here.
        self.record_preview();
        self.command = Some((envelope.id, outcome.clone()));
        drop(envelope.completion.try_send(outcome));
        Ok(())
    }

    fn calculation_failed(&mut self, operation: DiagnosticOperation) {
        self.log.failure(
            operation,
            DiagnosticFailure {
                category: DiagnosticCategory::Calculation,
                code: None,
            },
        );
    }

    fn recompute(&mut self, reason: Recompute, now: RuntimeTime) -> io::Result<()> {
        let mut update = OutputUpdate::Fade;
        match reason {
            Recompute::Clock => {
                if self.driver.runtime_mut().stop_preview_for_recompute() {
                    update = OutputUpdate::Apply;
                }
            }
            Recompute::Taskbar(epoch) => {
                if self.taskbar_epoch == Some(epoch) {
                    return Ok(());
                }
                self.taskbar_epoch = Some(epoch);
                self.driver.runtime_mut().output().request_refresh();
            }
            Recompute::Retry => self.driver.expedite(now.output.elapsed),
            Recompute::Unlock => {}
        }
        self.recalculate(update, None)
    }
}

fn time(origin: Instant) -> RuntimeTime {
    #[cfg(feature = "graph-measurement")]
    if let Some(time) = crate::activity::clock() {
        return time;
    }
    RuntimeTime {
        output: ControlTime {
            wall: Timestamp::now(),
            elapsed: origin.elapsed(),
        },
        uptime: elapsed_since_boot(),
    }
}

fn following_date(now: Timestamp) -> Result<Timestamp, crate::ScheduleError> {
    let mut zone = WindowsZone::current()?;
    let date = zone.local(now)?.date().tomorrow()?;
    zone.boundary(date.to_datetime(Time::MIN))
}
