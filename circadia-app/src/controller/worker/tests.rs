use super::*;
use crate::CalculatedSchedule;
use crate::ConfigInput;
use crate::ConfigStore;
use crate::Curve;
use crate::NativeNotifications;
use crate::NativeSettings;
use crate::ObservationMode;
use crate::Recompute;
use crate::SchedulingState;
use crate::Target;
use crate::TemperatureMode;
use crate::TimeInterval;
use crate::WindowsZone;
use crate::controller::managed;
use crate::native::NativeBackend;
use circadia_winsafe::sync::WaitEvent;
use std::sync::mpsc;
use tempfile::TempDir;
use test_case::test_case;
use win_nightlight_lib::ColorTemperature;

#[test]
fn unchanged_publication_reuses_the_snapshot_and_command_changes_still_notify() {
    let calculation = CalculationWorker::start(|| Ok(())).expect("calculation worker");
    let (notify, notifications) = mpsc::channel();
    let shared = Arc::new(Shared {
        origin: Instant::now(),
        queue: Mutex::new(Queue::default()),
        latest: Mutex::new(None),
        generation: AtomicU64::new(0),
        exit: AtomicU8::new(ExitRequest::None as u8),
        finished: AtomicBool::new(false),
        wake: Arc::new(NativeWake::new().expect("wake event")),
        calculation: calculation.client(),
        notify: Arc::new(move || notify.send(()).map_err(io::Error::other)),
    });
    let mut worker = Worker::new(
        None,
        ControlRuntime::new("circadia.exe").expect("runtime"),
        Arc::clone(&shared),
        Native::with_backend(Backend(Arc::default())),
        || Foreground::Unknown,
    );
    worker.publish().expect("initial publication");
    notifications.try_recv().expect("initial notification");
    let initial = shared
        .latest
        .lock()
        .expect("snapshot lock")
        .clone()
        .expect("initial snapshot");
    for _ in 0..100 {
        worker.publish().expect("unchanged publication");
    }
    assert!(notifications.try_recv().is_err());
    assert!(Arc::ptr_eq(
        &initial,
        shared
            .latest
            .lock()
            .expect("snapshot lock")
            .as_ref()
            .expect("snapshot")
    ));
    worker.command = Some((1, CommandOutcome::Applied));
    worker.publish().expect("command acknowledgement");
    notifications.try_recv().expect("command notification");
    assert_eq!(
        shared
            .latest
            .lock()
            .expect("snapshot lock")
            .as_ref()
            .expect("snapshot")
            .command,
        Some((1, CommandOutcome::Applied))
    );
    shared.request(ExitRequest::Stopped);
    worker.publish().expect("shutdown publication");
    notifications.try_recv().expect("shutdown notification");
    assert!(
        shared
            .latest
            .lock()
            .expect("snapshot lock")
            .as_ref()
            .expect("snapshot")
            .stopped
    );
    calculation.shutdown().expect("calculation shutdown");
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Call {
    Register,
    Settings,
    State,
    Schedule,
    Temperature(u16, TemperatureMode),
    Cleanup,
    Activate(bool),
    Release,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "active is the simulated Night light state, and off_fails and settings_fails inject independent failures"
)]
struct Records {
    settings: NativeSettings,
    active: bool,
    calls: Vec<Call>,
    temperature_changed: Option<mpsc::SyncSender<()>>,
    blocked: Option<(mpsc::SyncSender<()>, mpsc::Receiver<()>)>,
    off_fails: bool,
    settings_fails: bool,
}

impl Default for Records {
    fn default() -> Self {
        Self {
            settings: NativeSettings {
                schedule_enabled: false,
                temperature: Some(3400),
                previewing: false,
            },
            active: true,
            calls: Vec::new(),
            temperature_changed: None,
            blocked: None,
            off_fails: false,
            settings_fails: false,
        }
    }
}

struct Backend(Arc<Mutex<Records>>);

impl Backend {
    fn records(&self) -> std::sync::MutexGuard<'_, Records> {
        self.0.lock().expect("native test state")
    }
}

impl NativeBackend for Backend {
    fn restore_watchers(&mut self) -> Vec<NativeFailure> {
        self.records().calls.push(Call::Register);
        Vec::new()
    }

    fn release_watchers(&mut self) {
        self.records().calls.push(Call::Release);
    }

    fn notifications(&mut self, _mode: ObservationMode) -> NativeNotifications {
        NativeNotifications::default()
    }

    fn handles(&self) -> Vec<WaitEvent<'_>> {
        Vec::new()
    }

    fn settings(&mut self) -> Result<NativeSettings, NativeFailure> {
        let mut state = self.records();
        state.calls.push(Call::Settings);
        if state.settings_fails {
            return Err(NativeFailure::injected(
                DiagnosticOperation::NativeSettingsRead,
            ));
        }
        Ok(state.settings)
    }

    fn active(&mut self) -> Result<bool, NativeFailure> {
        let mut state = self.records();
        state.calls.push(Call::State);
        Ok(state.active)
    }

    fn disable_schedule(&mut self) -> Result<(), NativeFailure> {
        let mut state = self.records();
        state.calls.push(Call::Schedule);
        state.settings.schedule_enabled = false;
        Ok(())
    }

    fn temperature(
        &mut self,
        temperature: ColorTemperature,
        mode: TemperatureMode,
    ) -> Result<(), NativeFailure> {
        let blocked = self.records().blocked.take();
        if let Some((entered, release)) = blocked {
            entered
                .send(())
                .map_err(|_error| NativeFailure::injected(DiagnosticOperation::TemperatureWrite))?;
            release
                .recv_timeout(Duration::from_secs(10))
                .map_err(|_error| NativeFailure::injected(DiagnosticOperation::TemperatureWrite))?;
        }
        let mut state = self.records();
        state
            .calls
            .push(Call::Temperature(temperature.kelvin(), mode));
        state.settings.temperature = Some(temperature.kelvin().cast_signed());
        state.settings.previewing =
            matches!(mode, TemperatureMode::Hold | TemperatureMode::ApplyHeld);
        if let Some(notify) = &state.temperature_changed {
            let _sent = notify.try_send(());
        }
        Ok(())
    }

    fn end_preview(&mut self) -> Result<(), NativeFailure> {
        let mut state = self.records();
        state.calls.push(Call::Cleanup);
        state.settings.previewing = false;
        Ok(())
    }

    fn set_active(&mut self, active: bool) -> Result<(), NativeFailure> {
        let mut state = self.records();
        state.calls.push(Call::Activate(active));
        if !active && state.off_fails {
            return Err(NativeFailure::injected(
                DiagnosticOperation::NativeActivationWrite,
            ));
        }
        state.active = active;
        Ok(())
    }
}

fn input(kelvin: i64) -> ConfigInput {
    ConfigInput {
        daytime_kelvin: kelvin,
        middle_kelvin: kelvin,
        sleep_kelvin: kelvin,
        ..managed()
    }
}

fn startup(directory: &TempDir) -> Option<Arc<Config>> {
    match fs_err::read_to_string(directory.path().join("config.toml")) {
        Ok(text) => crate::load(&text, None)
            .ok()
            .map(|(config, _)| Arc::new(config)),
        Err(_) => Some(Arc::new(
            managed().validate().expect("managed configuration"),
        )),
    }
}

fn start(
    directory: &TempDir,
    records: &Arc<Mutex<Records>>,
) -> (ControllerWorker, mpsc::Receiver<()>) {
    start_with_foreground(directory, records, || Foreground::Unknown)
}

fn start_with_foreground(
    directory: &TempDir,
    records: &Arc<Mutex<Records>>,
    foreground: impl FnMut() -> Foreground + Send + 'static,
) -> (ControllerWorker, mpsc::Receiver<()>) {
    let (notify, notified) = mpsc::sync_channel(1);
    records.lock().expect("records").temperature_changed = Some(notify.clone());
    let worker = ControllerWorker::with_native(
        "circadia.exe",
        startup(directory),
        move || match notify.try_send(()) {
            Ok(()) | Err(mpsc::TrySendError::Full(())) => Ok(()),
            Err(mpsc::TrySendError::Disconnected(())) => {
                Err(io::Error::other("test receiver disconnected"))
            }
        },
        Native::with_backend(Backend(Arc::clone(records))),
        foreground,
    )
    .expect("controller worker");
    (worker, notified)
}

fn wait_for(
    client: &ControllerClient,
    notified: &mpsc::Receiver<()>,
    predicate: impl Fn(&ControllerSnapshot) -> bool,
) -> Arc<ControllerSnapshot> {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(snapshot) = client.snapshot().expect("snapshot")
            && predicate(&snapshot)
        {
            return snapshot;
        }
        notified
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .expect("matching controller snapshot");
    }
}

fn acknowledged(snapshot: &ControllerSnapshot, receipt: &CommandReceipt) -> bool {
    snapshot
        .command
        .as_ref()
        .is_some_and(|(processed, _outcome)| *processed >= receipt.id)
}

fn failure_records(log: &[String]) -> Vec<&str> {
    log.iter()
        .map(String::as_str)
        .filter(|record| record.contains(" circadia_app::diagnostics: "))
        .collect()
}

#[test]
fn shutdown_notifies_after_disconnecting_queued_actions() {
    let directory = tempfile::tempdir().expect("directory");
    ConfigStore::new(directory.path())
        .save(&input(3400).validate().expect("config"))
        .expect("saved config");
    let (entered, started) = mpsc::sync_channel(1);
    let (release, finish) = mpsc::sync_channel(1);
    let records = Arc::new(Mutex::new(Records {
        blocked: Some((entered, finish)),
        ..Records::default()
    }));
    let observer = Arc::new(Mutex::new(std::sync::Weak::<Shared>::new()));
    let completion_state = Arc::clone(&observer);
    let (notify, notified) = mpsc::sync_channel(1);
    let worker = ControllerWorker::with_native(
        "circadia.exe",
        startup(&directory),
        move || {
            if completion_state
                .lock()
                .expect("client observer")
                .upgrade()
                .is_some_and(|shared| shared.finished.load(Ordering::Acquire))
            {
                notify.try_send(()).expect("one final notification");
            }
            Ok(())
        },
        Native::with_backend(Backend(records)),
        || Foreground::Unknown,
    )
    .expect("worker");
    let client = worker.client();
    *observer.lock().expect("client observer") = Arc::downgrade(&client.0);
    started
        .recv_timeout(Duration::from_secs(10))
        .expect("native operation blocked");
    let receipt = client
        .submit(ControllerCommand::Recompute(Recompute::Unlock))
        .expect("queued action");
    client
        .request_exit(ExitKind::SessionEnd)
        .expect("exit requested");
    assert!(!client.is_finished());
    release.send(()).expect("finish native operation");
    notified
        .recv_timeout(Duration::from_secs(10))
        .expect("notification after final disconnect");
    assert!(client.is_finished());
    assert!(matches!(
        receipt.completion.try_recv(),
        Err(mpsc::TryRecvError::Disconnected)
    ));
    let exit = worker.shutdown();
    assert!(exit.worker.is_ok(), "{:?}", exit.worker);
    assert!(exit.calculation.is_ok(), "{:?}", exit.calculation);
}

#[test]
fn configuration_recomputation_refreshes_previously_unknown_foreground() {
    let directory = tempfile::tempdir().expect("directory");
    let mut config = input(3400);
    config.suppression = vec![crate::AppEntry::new("game.exe", "game.exe")];
    config.focus_delay_ms = 0;
    ConfigStore::new(directory.path())
        .save(&config.clone().validate().expect("config"))
        .expect("saved config");
    let records = Arc::new(Mutex::new(Records::default()));
    let mut initial = true;
    let (worker, notified) = start_with_foreground(&directory, &records, move || {
        if std::mem::take(&mut initial) {
            Foreground::Unknown
        } else {
            Foreground::application("game.exe")
        }
    });
    let client = worker.client();
    wait_for(&client, &notified, |snapshot| {
        snapshot.last_scheduled == Some(3400)
    });
    let edited = client
        .submit(ControllerCommand::Configure {
            config: Arc::new(config.validate().expect("config")),
            revision: 1,
        })
        .expect("configure");
    let snapshot = wait_for(&client, &notified, |snapshot| {
        acknowledged(snapshot, &edited) && snapshot.scheduling == SchedulingState::Available
    });
    assert!(snapshot.suppression.automatic);
    let exit = worker.shutdown();
    assert!(exit.worker.is_ok(), "{:?}", exit.worker);
    assert!(exit.calculation.is_ok(), "{:?}", exit.calculation);
}

#[test]
fn ui_diagnostics_record_failure_once_and_recovery_without_changing_configuration() {
    let directory = tempfile::tempdir().expect("directory");
    let store = ConfigStore::new(directory.path());
    let initial = input(3400).validate().expect("valid configuration");
    store.save(&initial).expect("save fixture");
    let log = crate::log::capture(tracing::Level::INFO, || {
        let records = Arc::new(Mutex::new(Records::default()));
        let (worker, notified) = start(&directory, &records);
        let client = worker.client();
        let failure = DiagnosticFailure {
            category: DiagnosticCategory::AccessDenied,
            code: Some(5),
        };
        for result in [Err(failure), Err(failure), Ok(())] {
            let receipt = client
                .submit(ControllerCommand::Diagnostic {
                    operation: DiagnosticOperation::Location,
                    result,
                })
                .expect("report UI result");
            wait_for(&client, &notified, |snapshot| {
                acknowledged(snapshot, &receipt)
            });
        }
        assert!(worker.shutdown().worker.is_ok());
    });
    assert_eq!(
        failure_records(&log),
        [
            "WARN circadia_app::diagnostics: failure operation=location category=access_denied code=5",
            "INFO circadia_app::diagnostics: recovered operation=location",
        ]
    );
    assert_eq!(startup(&directory).map(Arc::unwrap_or_clone), Some(initial));
}

#[test]
fn preview_calculation_starts_before_a_blocked_native_call_returns() {
    let directory = tempfile::tempdir().expect("directory");
    ConfigStore::new(directory.path())
        .save(&input(3400).validate().expect("config"))
        .expect("saved config");
    let (entered, started) = mpsc::sync_channel(1);
    let (release, finish) = mpsc::sync_channel(1);
    let records = Arc::new(Mutex::new(Records {
        blocked: Some((entered, finish)),
        ..Records::default()
    }));
    let (worker, notified) = start(&directory, &records);
    let client = worker.client();
    started
        .recv_timeout(Duration::from_secs(10))
        .expect("blocked native call");
    let selection = PreviewSelection::new(Arc::new(input(3400).validate().expect("config")));
    let selected_at = selection.selected_at;
    let preview = client
        .submit(ControllerCommand::Preview(selection))
        .expect("Preview");
    let deadline = Instant::now() + Duration::from_secs(2);
    let calculated = loop {
        if let Some(result) = client.calculations().latest().expect("calculation")
            && Some(result.revision) == preview.calculation
        {
            break Some(result);
        }
        if notified
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .is_err()
        {
            break None;
        }
    };
    release.send(()).expect("finish native call");
    let snapshot = wait_for(&client, &notified, |snapshot| {
        acknowledged(snapshot, &preview) && snapshot.preview.is_some()
    });
    let playback = snapshot.preview.as_ref().expect("native playback");
    assert_eq!(playback.start, selected_at.duration_since(client.0.origin));
    assert_eq!(
        playback.end.checked_sub(playback.start),
        Some(Duration::from_secs(10))
    );
    let exit = worker.shutdown();
    assert!(exit.worker.is_ok(), "{:?}", exit.worker);
    assert!(exit.calculation.is_ok(), "{:?}", exit.calculation);
    assert!(
        calculated.is_some(),
        "Preview calculation must not wait for native dispatch"
    );
    assert_eq!(
        calculated
            .expect("independent result")
            .request
            .config
            .input()
            .daytime_kelvin,
        3400
    );
}

#[test]
fn full_queue_rejects_more_commands_but_exit_still_cancels_admission() {
    let directory = tempfile::tempdir().expect("directory");
    ConfigStore::new(directory.path())
        .save(&input(3400).validate().expect("config"))
        .expect("saved config");
    let (entered, started) = mpsc::sync_channel(1);
    let (release, finish) = mpsc::sync_channel(1);
    let records = Arc::new(Mutex::new(Records {
        blocked: Some((entered, finish)),
        ..Records::default()
    }));
    let (worker, _notified) = start(&directory, &records);
    let client = worker.client();
    started
        .recv_timeout(Duration::from_secs(10))
        .expect("blocked native operation");
    let receipts: Vec<_> = (0..128)
        .map(|_| {
            client
                .submit(ControllerCommand::Recompute(Recompute::Unlock))
                .expect("queue capacity")
        })
        .collect();
    assert_eq!(
        client
            .submit(ControllerCommand::Recompute(Recompute::Unlock))
            .expect_err("full queue")
            .kind(),
        io::ErrorKind::WouldBlock
    );
    client
        .request_exit(ExitKind::SessionEnd)
        .expect("exit bypasses queue capacity");
    assert_eq!(
        client
            .submit(ControllerCommand::StopPreview)
            .expect_err("closed admission")
            .kind(),
        io::ErrorKind::BrokenPipe
    );
    release.send(()).expect("complete synchronous call");
    let exit = worker.shutdown();
    assert!(exit.worker.is_ok(), "{:?}", exit.worker);
    assert!(exit.calculation.is_ok(), "{:?}", exit.calculation);
    for receipt in receipts {
        assert!(matches!(
            receipt.completion.try_recv(),
            Err(mpsc::TryRecvError::Disconnected)
        ));
    }
    assert!(
        records
            .lock()
            .expect("records")
            .calls
            .ends_with(&[Call::Cleanup, Call::Activate(false)])
    );
}

#[test_case(ControllerCommand::StopPreview; "stop")]
#[test_case(ControllerCommand::Suspend; "suspend")]
fn cancellation_after_queued_preview_does_not_start_late_playback(command: ControllerCommand) {
    let directory = tempfile::tempdir().expect("directory");
    ConfigStore::new(directory.path())
        .save(&input(3400).validate().expect("config"))
        .expect("saved config");
    let (entered, started) = mpsc::sync_channel(1);
    let (release, finish) = mpsc::sync_channel(1);
    let records = Arc::new(Mutex::new(Records {
        blocked: Some((entered, finish)),
        ..Records::default()
    }));
    let (worker, notified) = start(&directory, &records);
    let client = worker.client();
    started
        .recv_timeout(Duration::from_secs(10))
        .expect("native call blocked");
    let preview = client
        .submit(ControllerCommand::Preview(PreviewSelection::new(Arc::new(
            input(3400).validate().expect("config"),
        ))))
        .expect("Preview");
    let suspended = matches!(command, ControllerCommand::Suspend);
    let cancelled = client.submit(command).expect("cancel Preview");
    release.send(()).expect("finish native call");
    let snapshot = wait_for(&client, &notified, |snapshot| {
        acknowledged(snapshot, &cancelled)
            && (suspended || snapshot.scheduling == SchedulingState::Available)
    });
    assert!(!snapshot.preview_active);
    assert!(matches!(
        preview.completion.try_recv().expect("Preview result"),
        CommandOutcome::Applied
    ));
    assert!(matches!(
        cancelled
            .completion
            .try_recv()
            .expect("cancellation result"),
        CommandOutcome::Applied
    ));
    let exit = worker.shutdown();
    assert!(exit.worker.is_ok(), "{:?}", exit.worker);
    assert!(exit.calculation.is_ok(), "{:?}", exit.calculation);
}

#[test]
fn manual_start_after_a_queued_preview_keeps_its_playback() {
    let directory = tempfile::tempdir().expect("directory");
    saved(&directory);
    let (entered, started) = mpsc::sync_channel(1);
    let (release, finish) = mpsc::sync_channel(1);
    let records = Arc::new(Mutex::new(Records {
        blocked: Some((entered, finish)),
        ..Records::default()
    }));
    let (worker, notified) = start(&directory, &records);
    let client = worker.client();
    started
        .recv_timeout(Duration::from_secs(10))
        .expect("native call blocked");
    let preview = client
        .submit(ControllerCommand::Preview(PreviewSelection::new(Arc::new(
            input(3400).validate().expect("config"),
        ))))
        .expect("Preview");
    let manual = client
        .submit(ControllerCommand::Manual(ManualCommand::Start))
        .expect("manual start");
    release.send(()).expect("finish native call");
    let snapshot = wait_for(&client, &notified, |snapshot| {
        acknowledged(snapshot, &manual) && snapshot.preview.is_some()
    });
    assert!(snapshot.suppression.manual());
    for receipt in [preview, manual] {
        assert!(matches!(
            receipt.completion.try_recv().expect("command result"),
            CommandOutcome::Applied
        ));
    }
    assert!(worker.shutdown().worker.is_ok());
}

#[test]
fn duplicate_resume_preserves_generation_and_requires_only_one_application() {
    let directory = tempfile::tempdir().expect("directory");
    ConfigStore::new(directory.path())
        .save(&input(3400).validate().expect("config"))
        .expect("saved config");
    let records = Arc::new(Mutex::new(Records::default()));
    let (worker, notified) = start(&directory, &records);
    let client = worker.client();
    wait_for(&client, &notified, |snapshot| {
        snapshot.last_scheduled == Some(3400)
    });
    let id = client
        .submit(ControllerCommand::Resume {
            epoch: 42,
            foreground: Foreground::Unknown,
        })
        .expect("resume");
    let generation = client.0.generation.load(Ordering::Acquire);
    wait_for(&client, &notified, |snapshot| {
        acknowledged(snapshot, &id) && {
            records
                .lock()
                .expect("records")
                .calls
                .iter()
                .filter(|call| matches!(call, Call::Temperature(..)))
                .count()
                == 2
        }
    });
    let id = client
        .submit(ControllerCommand::Resume {
            epoch: 42,
            foreground: Foreground::Unknown,
        })
        .expect("duplicate resume");
    assert_eq!(client.0.generation.load(Ordering::Acquire), generation);
    wait_for(&client, &notified, |snapshot| acknowledged(snapshot, &id));
    client
        .request_exit(ExitKind::SessionEnd)
        .expect("exit requested");
    let exit = worker.shutdown();
    assert!(exit.worker.is_ok(), "{:?}", exit.worker);
    assert!(exit.calculation.is_ok(), "{:?}", exit.calculation);
    let temperatures: Vec<_> = records
        .lock()
        .expect("records")
        .calls
        .iter()
        .filter_map(|call| match call {
            Call::Temperature(value, mode) => Some((*value, *mode)),
            Call::Register
            | Call::Settings
            | Call::State
            | Call::Schedule
            | Call::Cleanup
            | Call::Activate(_)
            | Call::Release => None,
        })
        .collect();
    assert_eq!(
        temperatures,
        [
            (3400, TemperatureMode::Apply),
            (3400, TemperatureMode::Apply)
        ]
    );
}

#[test]
fn a_repeated_resume_epoch_does_not_expedite_a_pending_native_retry() {
    let (calculated, calculations) = mpsc::channel();
    let calculation =
        CalculationWorker::start(move || calculated.send(()).map_err(io::Error::other))
            .expect("calculation worker");
    let shared = Arc::new(Shared {
        origin: Instant::now(),
        queue: Mutex::new(Queue::default()),
        latest: Mutex::new(None),
        generation: AtomicU64::new(0),
        exit: AtomicU8::new(ExitRequest::None as u8),
        finished: AtomicBool::new(false),
        wake: Arc::new(NativeWake::new().expect("wake event")),
        calculation: calculation.client(),
        notify: Arc::new(|| Ok(())),
    });
    let records = Arc::new(Mutex::new(Records {
        settings_fails: true,
        ..Records::default()
    }));
    let mut worker = Worker::new(
        Some(Arc::new(input(3400).validate().expect("config"))),
        ControlRuntime::new("circadia.exe").expect("runtime"),
        shared,
        Native::with_backend(Backend(records)),
        || Foreground::Unknown,
    );
    let origin = worker.origin;
    let failed_attempt = |worker: &mut Worker<_>| {
        calculations
            .recv_timeout(Duration::from_secs(10))
            .expect("calculation result");
        worker.apply_calculation().expect("calculation applied");
        worker
            .driver
            .cycle(|| time(origin), || true)
            .expect("native attempt");
        worker
            .driver
            .recovery()
            .deadline()
            .expect("pending native retry")
    };
    let resume = |worker: &mut Worker<_>, id| {
        let (completion, _completed) = mpsc::sync_channel(1);
        worker
            .apply(Envelope {
                id,
                command: ControllerCommand::Resume {
                    epoch: 42,
                    foreground: Foreground::Unknown,
                },
                calculation: None,
                completion,
            })
            .expect("resume");
    };
    worker
        .recalculate(OutputUpdate::Fade, None)
        .expect("startup calculation");
    failed_attempt(&mut worker);
    resume(&mut worker, 1);
    let pending = failed_attempt(&mut worker);
    resume(&mut worker, 2);
    assert_eq!(worker.driver.recovery().deadline(), Some(pending));
    calculation.shutdown().expect("calculation shutdown");
}

fn saved(directory: &TempDir) {
    ConfigStore::new(directory.path())
        .save(&input(3400).validate().expect("config"))
        .expect("saved config");
}

fn scheduled(snapshot: &ControllerSnapshot) -> bool {
    snapshot.last_scheduled == Some(3400)
}

#[test]
fn panic_cleanup_ends_preview_and_turns_night_light_off_once() {
    let directory = tempfile::tempdir().expect("directory");
    saved(&directory);
    let records = Arc::new(Mutex::new(Records::default()));
    let (worker, notified) = start(&directory, &records);
    let client = worker.client();
    wait_for(&client, &notified, scheduled);
    let before = records.lock().expect("records").calls.len();
    let deadline = OnceLock::new();
    client.finish_after_panic(&deadline, Duration::from_secs(10), &|_| {});
    assert!(client.is_finished());
    let requested = deadline.get().copied().expect("exit requested");
    let started = Instant::now();
    client.finish_after_panic(&deadline, Duration::from_secs(10), &|_| {});
    assert!(started.elapsed() < Duration::from_secs(1));
    assert_eq!(deadline.get().copied(), Some(requested));
    let exit = worker.shutdown();
    assert!(exit.worker.is_ok(), "{:?}", exit.worker);
    assert!(exit.calculation.is_ok(), "{:?}", exit.calculation);
    let calls = records.lock().expect("records").calls.clone();
    assert_eq!(
        calls.get(before..),
        Some([Call::Cleanup, Call::Activate(false)].as_slice())
    );
}

#[test]
fn panic_cleanup_stops_waiting_at_its_deadline_while_a_native_call_blocks() {
    let directory = tempfile::tempdir().expect("directory");
    saved(&directory);
    let (entered, blocked) = mpsc::sync_channel(1);
    let (release, finish) = mpsc::sync_channel(1);
    let records = Arc::new(Mutex::new(Records {
        blocked: Some((entered, finish)),
        ..Records::default()
    }));
    let (worker, _notified) = start(&directory, &records);
    let client = worker.client();
    blocked
        .recv_timeout(Duration::from_secs(10))
        .expect("native operation blocked");
    let started = Instant::now();
    client.finish_after_panic(&OnceLock::new(), Duration::from_millis(200), &|_| {});
    let waited = started.elapsed();
    assert!(waited >= Duration::from_millis(200), "{waited:?}");
    assert!(waited < Duration::from_secs(5), "{waited:?}");
    assert!(!client.is_finished());
    release.send(()).expect("finish native call");
    let exit = worker.shutdown();
    assert!(exit.worker.is_ok(), "{:?}", exit.worker);
    let calls = records.lock().expect("records").calls.clone();
    assert!(
        matches!(
            calls.as_slice(),
            [
                ..,
                Call::Temperature(..),
                Call::Cleanup,
                Call::Activate(false)
            ]
        ),
        "{calls:?}"
    );
}

#[test]
fn panic_cleanup_before_native_access_exits_without_night_light_calls() {
    let directory = tempfile::tempdir().expect("directory");
    fs_err::write(directory.path().join("config.toml"), "wake = [").expect("invalid config");
    let records = Arc::new(Mutex::new(Records::default()));
    let (worker, notified) = start(&directory, &records);
    let client = worker.client();
    wait_for(&client, &notified, |snapshot| {
        snapshot.scheduling == SchedulingState::Waiting
    });
    client.finish_after_panic(&OnceLock::new(), Duration::from_secs(10), &|_| {});
    assert!(client.is_finished());
    let exit = worker.shutdown();
    assert!(exit.worker.is_ok(), "{:?}", exit.worker);
    assert!(exit.native.is_none());
    assert_eq!(records.lock().expect("records").calls, []);
}

#[test]
fn panic_cleanup_on_the_controller_thread_returns_without_requesting_exit() {
    let directory = tempfile::tempdir().expect("directory");
    saved(&directory);
    let records = Arc::new(Mutex::new(Records::default()));
    let registered = Arc::new(OnceLock::<ControllerClient>::new());
    let outcome = Arc::new(Mutex::new(None));
    let (hooked, observed) = (Arc::clone(&registered), Arc::clone(&outcome));
    let (worker, notified) = start_with_foreground(&directory, &records, move || {
        if let Some(client) = hooked.get() {
            let deadline = OnceLock::new();
            let started = Instant::now();
            client.finish_after_panic(&deadline, Duration::from_secs(10), &|_| {});
            *observed.lock().expect("outcome") =
                Some((deadline.get().is_some(), started.elapsed()));
        }
        Foreground::Unknown
    });
    let client = worker.client();
    wait_for(&client, &notified, scheduled);
    registered
        .set(client.clone())
        .expect("client registered once");
    let id = client
        .submit(ControllerCommand::Recompute(Recompute::Unlock))
        .expect("recompute");
    let snapshot = wait_for(&client, &notified, |snapshot| acknowledged(snapshot, &id));
    assert!(!snapshot.stopped);
    let (requested, waited) = outcome
        .lock()
        .expect("outcome")
        .expect("cleanup called on the controller thread");
    assert!(!requested);
    assert!(waited < Duration::from_secs(1), "{waited:?}");
    let exit = worker.shutdown();
    assert!(exit.worker.is_ok(), "{:?}", exit.worker);
}

#[test]
fn suppression_and_preview_transitions_each_record_once_at_the_default_level() {
    let directory = tempfile::tempdir().expect("directory");
    let mut config = input(3400);
    config.suppression = vec![crate::AppEntry::new("game.exe", "game.exe")];
    config.focus_delay_ms = 0;
    ConfigStore::new(directory.path())
        .save(&config.clone().validate().expect("config"))
        .expect("saved config");
    let log = crate::log::capture(tracing::Level::INFO, || {
        let records = Arc::new(Mutex::new(Records::default()));
        let (worker, notified) = start(&directory, &records);
        let client = worker.client();
        wait_for(&client, &notified, |snapshot| {
            snapshot.last_scheduled == Some(3400)
        });
        let submit = |command| {
            let receipt = client.submit(command).expect("command");
            wait_for(&client, &notified, |snapshot| {
                acknowledged(snapshot, &receipt)
            })
        };
        for executable in ["editor.exe", "browser.exe", "game.exe", "editor.exe"] {
            submit(ControllerCommand::Foreground {
                foreground: Foreground::application(executable),
                previous: None,
            });
            let snapshot = wait_for(&client, &notified, |snapshot| {
                snapshot.suppression.automatic == (executable == "game.exe")
            });
            assert!(!snapshot.suppression.manual());
        }
        submit(ControllerCommand::Manual(ManualCommand::Start));
        submit(ControllerCommand::Manual(ManualCommand::Stop));
        submit(ControllerCommand::Preview(PreviewSelection::new(Arc::new(
            config.clone().validate().expect("preview config"),
        ))));
        wait_for(&client, &notified, |snapshot| snapshot.preview.is_some());
        submit(ControllerCommand::StopPreview);
        wait_for(&client, &notified, |snapshot| !snapshot.preview_active);
        assert!(worker.shutdown().worker.is_ok());
    });
    let transitions: Vec<_> = log
        .iter()
        .filter(|record| record.contains(" circadia_app::controller::worker: "))
        .collect();
    assert_eq!(
        transitions,
        [
            "INFO circadia_app::controller::worker: management started",
            "INFO circadia_app::controller::worker: automatic suppression started",
            "INFO circadia_app::controller::worker: automatic suppression ended",
            "INFO circadia_app::controller::worker: manual suppression started",
            "INFO circadia_app::controller::worker: manual suppression ended",
            "INFO circadia_app::controller::worker: preview started",
            "INFO circadia_app::controller::worker: preview ended",
        ]
    );
}

fn ready_worker(config: &Config) -> (Worker<impl FnMut() -> Foreground>, CalculationWorker) {
    let calculation = CalculationWorker::start(|| Ok(())).expect("calculation worker");
    let shared = Arc::new(Shared {
        origin: Instant::now()
            .checked_sub(Duration::from_secs(5))
            .expect("test clock origin"),
        queue: Mutex::new(Queue::default()),
        latest: Mutex::new(None),
        generation: AtomicU64::new(0),
        exit: AtomicU8::new(ExitRequest::None as u8),
        finished: AtomicBool::new(false),
        wake: Arc::new(NativeWake::new().expect("wake event")),
        calculation: calculation.client(),
        notify: Arc::new(|| Ok(())),
    });
    let mut worker = Worker::new(
        Some(Arc::new(config.clone())),
        ControlRuntime::new("circadia.exe").expect("runtime"),
        shared,
        Native::with_backend(Backend(Arc::default())),
        || Foreground::Unknown,
    );
    worker
        .recalculate(OutputUpdate::Fade, None)
        .expect("schedule request");
    apply_calculations(&mut worker, |runtime| {
        runtime.state() == SchedulingState::Available
    });
    worker.publish().expect("initial publication");
    (worker, calculation)
}

fn apply_calculations<F: FnMut() -> Foreground>(
    worker: &mut Worker<F>,
    until: impl Fn(&ControlRuntime) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !until(worker.driver.runtime()) {
        assert!(Instant::now() < deadline, "calculation result applied");
        std::thread::sleep(Duration::from_millis(5));
        worker.apply_calculation().expect("calculation result");
    }
}

fn apply_now<F: FnMut() -> Foreground>(
    worker: &mut Worker<F>,
    id: u64,
    command: ControllerCommand,
) {
    worker
        .apply(Envelope {
            id,
            command,
            calculation: None,
            completion: mpsc::sync_channel(1).0,
        })
        .expect("command applied");
}

fn preview_records(log: &[String]) -> Vec<&str> {
    log.iter()
        .map(String::as_str)
        .filter(|record| record.contains("preview"))
        .collect()
}

fn one_second_preview() -> Config {
    ConfigInput {
        preview_seconds: 1,
        ..input(3400)
    }
    .validate()
    .expect("config")
}

#[test]
fn delayed_admission_uses_the_selected_schedule_instant_and_remaining_duration() {
    let config = input(3400)
        .validate()
        .expect("ten-second Preview configuration");
    let (mut worker, calculation) = ready_worker(&config);
    let client = ControllerClient(Arc::clone(&worker.shared));
    let mut selection = PreviewSelection::new(Arc::new(config.clone()));
    selection.selected_at = worker.origin + Duration::from_secs(3);
    let wall = worker
        .now()
        .output
        .wall
        .checked_sub(jiff::SignedDuration::from_secs(2))
        .expect("selected instant");
    selection.wall = wall;
    let receipt = client
        .submit(ControllerCommand::Preview(selection))
        .expect("late admission");
    let envelope = worker
        .shared
        .queue
        .lock()
        .expect("queue")
        .commands
        .pop_front()
        .expect("Preview");
    worker.apply(envelope).expect("process Preview");
    apply_calculations(&mut worker, |runtime| runtime.preview().is_some());
    let playback = worker.driver.runtime().preview().expect("playing Preview");
    assert_eq!(playback.start, Duration::from_secs(3));
    assert_eq!(playback.end, Duration::from_secs(13));
    let calculated = client
        .calculations()
        .latest()
        .expect("calculation status")
        .expect("schedule");
    assert_eq!(Some(calculated.revision), receipt.calculation);
    assert_eq!(calculated.request.at, wall);
    calculation.shutdown().expect("calculation shutdown");
}

#[test]
fn a_full_queue_cannot_restart_an_expired_preview_when_admission_resumes() {
    let config = one_second_preview();
    let (mut worker, calculation) = ready_worker(&config);
    let client = ControllerClient(Arc::clone(&worker.shared));
    for _ in 0..super::super::COMMAND_QUEUE_CAPACITY {
        client.submit(ControllerCommand::Lock).expect("fill queue");
    }
    let mut selection = PreviewSelection::new(Arc::new(config.clone()));
    selection.selected_at = worker.origin + Duration::from_secs(1);
    let command = ControllerCommand::Preview(selection);
    assert_eq!(
        client
            .submit(command.clone())
            .expect_err("full queue")
            .kind(),
        io::ErrorKind::WouldBlock
    );
    {
        let mut queue = worker.shared.queue.lock().expect("queue");
        queue.commands.clear();
        queue.bytes = 0;
    }
    let retry = client.submit(command).expect("admitted retry");
    assert_eq!(retry.calculation, None);
    let envelope = worker
        .shared
        .queue
        .lock()
        .expect("queue")
        .commands
        .pop_front()
        .expect("retry");
    worker.apply(envelope).expect("process retry");
    assert_eq!(
        retry.completion.try_recv().expect("command outcome"),
        CommandOutcome::Unavailable
    );
    assert!(!worker.driver.runtime().preview_active());
    calculation.shutdown().expect("calculation shutdown");
}

#[test]
fn preview_while_management_is_off_records_that_it_did_not_start() {
    let config = unmanaged(3400).validate().expect("config");
    let log = crate::log::capture(tracing::Level::INFO, || {
        let (mut worker, calculation) = ready_worker(&config);
        apply_now(
            &mut worker,
            1,
            ControllerCommand::Preview(PreviewSelection::new(Arc::new(config.clone()))),
        );
        worker.publish().expect("publication");
        calculation.shutdown().expect("calculation shutdown");
    });
    assert_eq!(
        preview_records(&log),
        ["INFO circadia_app::controller::worker: preview not started"]
    );
}

#[test]
fn a_pending_preview_whose_deadline_passes_before_its_calculation_records_that_it_did_not_start() {
    let config = one_second_preview();
    let log = crate::log::capture(tracing::Level::INFO, || {
        let (mut worker, calculation) = ready_worker(&config);
        let entered = worker.now().output;
        apply_now(
            &mut worker,
            1,
            ControllerCommand::Preview(PreviewSelection::new(Arc::new(config.clone()))),
        );
        worker.publish().expect("pending publication");
        assert!(worker.driver.runtime().preview_active());
        let mut later = worker.now();
        later.output.elapsed = entered.elapsed + Duration::from_secs(2);
        worker
            .driver
            .runtime_mut()
            .advance(later)
            .expect("logical deadline");
        worker.publish().expect("publication after the deadline");
        assert!(!worker.driver.runtime().preview_active());
        calculation.shutdown().expect("calculation shutdown");
    });
    assert_eq!(
        preview_records(&log),
        ["INFO circadia_app::controller::worker: preview not started"]
    );
}

#[test]
fn a_stop_processed_with_its_preview_before_any_publication_records_that_it_did_not_start() {
    let config = one_second_preview();
    let log = crate::log::capture(tracing::Level::INFO, || {
        let (mut worker, calculation) = ready_worker(&config);
        apply_now(
            &mut worker,
            1,
            ControllerCommand::Preview(PreviewSelection::new(Arc::new(config.clone()))),
        );
        apply_now(&mut worker, 2, ControllerCommand::StopPreview);
        worker.publish().expect("publication");
        calculation.shutdown().expect("calculation shutdown");
    });
    assert_eq!(
        preview_records(&log),
        ["INFO circadia_app::controller::worker: preview not started"]
    );
}

#[test]
fn preview_started_is_recorded_when_playback_begins_not_when_the_run_is_pending() {
    let config = input(3400).validate().expect("config");
    let log = crate::log::capture(tracing::Level::INFO, || {
        let (mut worker, calculation) = ready_worker(&config);
        apply_now(
            &mut worker,
            1,
            ControllerCommand::Preview(PreviewSelection::new(Arc::new(config.clone()))),
        );
        worker.publish().expect("pending publication");
        tracing::info!("preview pending published");
        apply_calculations(&mut worker, |runtime| runtime.preview().is_some());
        worker.publish().expect("playback publication");
        calculation.shutdown().expect("calculation shutdown");
    });
    assert_eq!(
        preview_records(&log),
        [
            "INFO circadia_app::controller::worker::tests: preview pending published",
            "INFO circadia_app::controller::worker: preview started",
        ]
    );
}

fn schedule_valid_between(
    revision: u64,
    request: CalculationRequest,
    valid: TimeInterval,
) -> Arc<CalculationResult> {
    let curve = Arc::new(
        Curve::new(
            vec![
                Target {
                    instant: valid.start,
                    kelvin: 3400,
                },
                Target {
                    instant: valid.end,
                    kelvin: 3400,
                },
            ],
            60,
        )
        .expect("constant curve"),
    );
    Arc::new(CalculationResult {
        revision,
        request,
        result: Ok(CalculatedSchedule {
            curve,
            events: Vec::new(),
            transition_starts: BTreeMap::new(),
            today_wake: "2026-10-27T07:00:00".parse().expect("fixture Wake"),
            today_bedtime: "2026-10-27T23:00:00".parse().expect("fixture Bedtime"),
            gridlines: Vec::new(),
            valid,
            graph: valid,
            views: vec![valid],
            preview: None,
            next_date: valid.end,
            solar_error: None,
            conflicts: Vec::new(),
            today: None,
        }),
    })
}

fn serves_now<F: FnMut() -> Foreground>(worker: &Worker<F>) -> bool {
    let wall = worker.now().output.wall;
    worker
        .schedule_window
        .as_ref()
        .is_some_and(|window| window.usable.contains(&wall) && wall < window.refresh)
}

fn minutes_from(wall: Timestamp, minutes: i64) -> Timestamp {
    wall.checked_add(jiff::SignedDuration::from_mins(minutes))
        .expect("representable instant")
}

#[test_case(-2880, -1440, -1440; "after the schedule ends")]
#[test_case(1440, 2880, 2880; "after the clock moves back before the schedule starts")]
#[test_case(-60, 60, -1; "after the next date passes")]
fn a_command_outside_the_schedule_window_waits_for_the_recalculated_schedule(
    start_minutes: i64,
    end_minutes: i64,
    refresh_minutes: i64,
) {
    let config = input(3400).validate().expect("config");
    let (mut worker, calculation) = ready_worker(&config);
    apply_now(
        &mut worker,
        1,
        ControllerCommand::Manual(ManualCommand::Start),
    );
    let now = worker.now();
    let valid = TimeInterval {
        start: minutes_from(now.output.wall, start_minutes),
        end: minutes_from(now.output.wall, end_minutes),
    };
    let runtime = worker.driver.runtime_mut();
    let request = runtime
        .configure(Some(&config), OutputUpdate::Fade, now)
        .expect("configure")
        .expect("calculation requested");
    runtime.expect_calculation(u64::MAX);
    assert!(
        runtime
            .calculated(schedule_valid_between(u64::MAX, request, valid), now)
            .expect("schedule applied under manual suppression")
    );
    worker.schedule_window = Some(ScheduleWindow {
        usable: valid.start..valid.end,
        refresh: minutes_from(now.output.wall, refresh_minutes),
    });
    let (completion, outcome) = mpsc::sync_channel(1);
    worker
        .apply_queued(VecDeque::from([Envelope {
            id: 2,
            command: ControllerCommand::Manual(ManualCommand::Stop),
            calculation: None,
            completion,
        }]))
        .expect("the controller keeps running");
    assert_eq!(outcome.try_recv(), Ok(CommandOutcome::Applied));
    apply_calculations(&mut worker, |runtime| {
        runtime.state() == SchedulingState::Available
    });
    assert!(!worker.driver.runtime().suppression().manual());
    assert!(worker.control_error.is_none());
    assert!(serves_now(&worker));
    calculation.shutdown().expect("calculation shutdown");
}

#[test]
fn a_preview_is_cancelled_before_commands_when_the_time_leaves_the_usable_schedule_range() {
    let config = input(3400).validate().expect("config");
    let (mut worker, calculation) = ready_worker(&config);
    apply_now(
        &mut worker,
        1,
        ControllerCommand::Preview(PreviewSelection::new(Arc::new(config.clone()))),
    );
    apply_calculations(&mut worker, |runtime| runtime.preview().is_some());
    let wall = worker.now().output.wall;
    worker.schedule_window = Some(ScheduleWindow {
        usable: minutes_from(wall, 1440)..minutes_from(wall, 2880),
        refresh: minutes_from(wall, 2880),
    });
    worker
        .apply_queued(VecDeque::new())
        .expect("the controller keeps running");
    assert!(!worker.driver.runtime().preview_active());
    apply_calculations(&mut worker, |runtime| {
        runtime.state() == SchedulingState::Available
    });
    assert!(serves_now(&worker));
    calculation.shutdown().expect("calculation shutdown");
}

#[test]
fn a_date_that_passes_during_a_preview_is_recalculated_after_the_preview_ends() {
    let config = input(3400).validate().expect("config");
    let (mut worker, calculation) = ready_worker(&config);
    apply_now(
        &mut worker,
        1,
        ControllerCommand::Preview(PreviewSelection::new(Arc::new(config.clone()))),
    );
    apply_calculations(&mut worker, |runtime| runtime.preview().is_some());
    let wall = worker.now().output.wall;
    worker.schedule_window = Some(ScheduleWindow {
        usable: minutes_from(wall, -60)..minutes_from(wall, 60),
        refresh: minutes_from(wall, -1),
    });
    worker
        .apply_queued(VecDeque::new())
        .expect("the controller keeps running");
    assert!(worker.driver.runtime().preview_active());
    assert!(worker.schedule_window.is_some());
    let preview = worker
        .driver
        .runtime()
        .calculation()
        .map(|result| result.revision);
    apply_now(&mut worker, 2, ControllerCommand::StopPreview);
    worker
        .apply_queued(VecDeque::new())
        .expect("the controller keeps running");
    apply_calculations(&mut worker, |runtime| {
        runtime.calculation().map(|result| result.revision) != preview
    });
    assert!(serves_now(&worker));
    calculation.shutdown().expect("calculation shutdown");
}

#[test]
fn a_schedule_edit_during_a_preview_that_crosses_a_date_applies_without_a_fade() {
    let config = input(3400).validate().expect("config");
    let (mut worker, calculation) = ready_worker(&config);
    let origin = worker.origin;
    worker
        .driver
        .cycle(|| time(origin), || true)
        .expect("initial write");
    apply_now(
        &mut worker,
        1,
        ControllerCommand::Preview(PreviewSelection::new(Arc::new(config.clone()))),
    );
    apply_calculations(&mut worker, |runtime| runtime.preview().is_some());
    let wall = worker.now().output.wall;
    worker.schedule_window = Some(ScheduleWindow {
        usable: minutes_from(wall, -60)..minutes_from(wall, 60),
        refresh: minutes_from(wall, -1),
    });
    apply_now(
        &mut worker,
        2,
        ControllerCommand::Configure {
            config: Arc::new(input(2200).validate().expect("edited config")),
            revision: 2,
        },
    );
    assert!(worker.driver.runtime().preview_active());
    worker
        .apply_queued(VecDeque::from([Envelope {
            id: 3,
            command: ControllerCommand::StopPreview,
            calculation: None,
            completion: mpsc::sync_channel(1).0,
        }]))
        .expect("the controller keeps running");
    worker
        .apply_queued(VecDeque::new())
        .expect("the controller keeps running");
    apply_calculations(&mut worker, |runtime| {
        runtime.state() == SchedulingState::Available
    });
    worker
        .driver
        .cycle(|| time(origin), || true)
        .expect("edited write");
    let output = worker.driver.runtime_mut().output();
    assert_eq!(output.fade_deadline(), None);
    assert_eq!(
        output.last_written().map(ColorTemperature::kelvin),
        Some(2200)
    );
    calculation.shutdown().expect("calculation shutdown");
}

#[test]
fn a_result_calculated_before_sleep_is_recalculated_at_the_current_time() {
    let config = input(3400).validate().expect("config");
    let (mut worker, calculation) = ready_worker(&config);
    let now = worker.now();
    let mut request = worker
        .driver
        .runtime_mut()
        .configure(Some(&config), OutputUpdate::Fade, now)
        .expect("configure")
        .expect("calculation requested");
    request.at = minutes_from(now.output.wall, -4320);
    let revision = worker
        .shared
        .calculation
        .submit(request)
        .expect("calculation submitted");
    worker.driver.runtime_mut().expect_calculation(revision);
    let deadline = Instant::now() + Duration::from_secs(10);
    while worker
        .shared
        .calculation
        .latest()
        .expect("latest calculation")
        .is_none_or(|result| result.revision != revision)
    {
        assert!(Instant::now() < deadline, "calculation finished");
        std::thread::sleep(Duration::from_millis(5));
    }
    worker
        .apply_calculation()
        .expect("the controller keeps running");
    apply_calculations(&mut worker, |runtime| {
        runtime.state() == SchedulingState::Available
    });
    assert!(
        worker
            .driver
            .runtime()
            .calculation()
            .is_some_and(|result| result.revision != revision)
    );
    assert!(worker.control_error.is_none());
    assert!(serves_now(&worker));
    calculation.shutdown().expect("calculation shutdown");
}

#[test]
fn a_worker_that_stops_on_an_error_logs_it() {
    let directory = tempfile::tempdir().expect("directory");
    let log = crate::log::capture(tracing::Level::INFO, || {
        let Started { mut worker, .. } = start_at_kelvin(&directory, 250);
        worker
            .calculation
            .take()
            .expect("calculation worker")
            .shutdown()
            .expect("calculation shutdown");
        let client = worker.client();
        client
            .submit(ControllerCommand::Recompute(Recompute::Unlock))
            .expect("recompute submitted");
        let deadline = Instant::now() + Duration::from_secs(10);
        while !client.is_finished() {
            assert!(Instant::now() < deadline, "worker did not finish");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(worker.shutdown().worker.is_err());
    });
    assert!(
        log.iter().any(|record| record.starts_with(
            "ERROR circadia_app::controller::worker: controller worker stopped error="
        )),
        "{log:?}"
    );
}

fn temperatures(records: &Arc<Mutex<Records>>) -> Vec<u16> {
    records
        .lock()
        .expect("records")
        .calls
        .iter()
        .filter_map(|call| match call {
            Call::Temperature(value, _) => Some(*value),
            Call::Register
            | Call::Settings
            | Call::State
            | Call::Schedule
            | Call::Cleanup
            | Call::Activate(_)
            | Call::Release => None,
        })
        .collect()
}

fn last_scheduled(snapshot: &ControllerSnapshot, kelvin: u16) -> bool {
    snapshot.last_scheduled == Some(kelvin)
}

#[test]
fn configure_applies_a_lower_sleep_temperature_without_a_fade_and_reports_its_revision() {
    let directory = tempfile::tempdir().expect("directory");
    let local = WindowsZone::current()
        .and_then(|mut zone| zone.local(Timestamp::now()))
        .expect("local time");
    let now = i32::from(local.hour()) * 60 + i32::from(local.minute());
    let clock = |offset: i32| {
        let minutes = (now + offset).rem_euclid(24 * 60);
        format!("{:02}:{:02}", minutes / 60, minutes % 60)
    };
    let sleeping = ConfigInput {
        wake: clock(240),
        bedtime: clock(-240),
        scheduled_transition_minutes: 1,
        ..managed()
    };
    ConfigStore::new(directory.path())
        .save(&sleeping.clone().validate().expect("config"))
        .expect("saved config");
    let records = Arc::new(Mutex::new(Records::default()));
    let (worker, notified) = start(&directory, &records);
    let client = worker.client();
    wait_for(&client, &notified, |snapshot| {
        last_scheduled(snapshot, 2400)
    });
    let before = temperatures(&records).len();
    let config = ConfigInput {
        sleep_kelvin: 2200,
        ..sleeping
    }
    .validate()
    .expect("edited config");
    client
        .submit(ControllerCommand::Configure {
            config: Arc::new(config),
            revision: 7,
        })
        .expect("configure");
    let snapshot = wait_for(&client, &notified, |snapshot| {
        snapshot.configured_revision == 7 && last_scheduled(snapshot, 2200)
    });
    assert_eq!(
        snapshot
            .accepted
            .as_ref()
            .expect("accepted")
            .input()
            .sleep_kelvin,
        2200
    );
    assert_eq!(
        temperatures(&records).get(before..),
        Some([2200].as_slice())
    );
    assert!(worker.shutdown().worker.is_ok());
}

#[test]
fn a_tray_toggle_sent_as_configure_changes_suppression_for_the_focused_app() {
    let directory = tempfile::tempdir().expect("directory");
    saved(&directory);
    let records = Arc::new(Mutex::new(Records::default()));
    let (worker, notified) =
        start_with_foreground(&directory, &records, || Foreground::application("game.exe"));
    let client = worker.client();
    wait_for(&client, &notified, scheduled);
    assert!(
        !client
            .snapshot()
            .expect("snapshot")
            .expect("published")
            .suppression
            .automatic
    );
    let config = ConfigInput {
        suppression: vec![crate::AppEntry::new("game.exe", "game.exe")],
        ..input(3400)
    }
    .validate()
    .expect("toggled config");
    client
        .submit(ControllerCommand::Configure {
            config: Arc::new(config),
            revision: 3,
        })
        .expect("configure");
    wait_for(&client, &notified, |snapshot| {
        snapshot.configured_revision == 3 && snapshot.suppression.automatic
    });
    assert!(worker.shutdown().worker.is_ok());
}

#[test]
fn resume_after_a_preview_interrupted_by_suspension_restores_the_accepted_schedule() {
    let directory = tempfile::tempdir().expect("directory");
    saved(&directory);
    let records = Arc::new(Mutex::new(Records::default()));
    let (worker, notified) = start(&directory, &records);
    let client = worker.client();
    wait_for(&client, &notified, scheduled);
    client
        .submit(ControllerCommand::Preview(PreviewSelection::new(Arc::new(
            input(3400).validate().expect("config"),
        ))))
        .expect("preview");
    wait_for(&client, &notified, |snapshot| snapshot.preview.is_some());
    client
        .submit(ControllerCommand::Configure {
            config: Arc::new(input(2600).validate().expect("config")),
            revision: 1,
        })
        .expect("configure during Preview");
    let snapshot = wait_for(&client, &notified, |snapshot| {
        snapshot.configured_revision == 1
    });
    assert!(
        snapshot.preview.is_some(),
        "Configure does not stop Preview"
    );
    let suspended = client.submit(ControllerCommand::Suspend).expect("suspend");
    wait_for(&client, &notified, |snapshot| {
        acknowledged(snapshot, &suspended)
    });
    client
        .submit(ControllerCommand::Resume {
            epoch: 1,
            foreground: Foreground::Unknown,
        })
        .expect("resume");
    wait_for(&client, &notified, |snapshot| {
        last_scheduled(snapshot, 2600)
    });
    assert_eq!(temperatures(&records).last(), Some(&2600));
    assert!(worker.shutdown().worker.is_ok());
}

#[test]
fn configure_after_a_queued_preview_keeps_its_playback() {
    let directory = tempfile::tempdir().expect("directory");
    saved(&directory);
    let records = Arc::new(Mutex::new(Records::default()));
    let (worker, notified) = start(&directory, &records);
    let client = worker.client();
    wait_for(&client, &notified, scheduled);
    let preview = client
        .submit(ControllerCommand::Preview(PreviewSelection::new(Arc::new(
            input(3400).validate().expect("config"),
        ))))
        .expect("preview");
    wait_for(&client, &notified, |snapshot| {
        acknowledged(snapshot, &preview)
    });
    let mut toggled = input(3400);
    toggled.suppression = vec![crate::AppEntry::new("game.exe", "game.exe")];
    client
        .submit(ControllerCommand::Configure {
            config: Arc::new(toggled.validate().expect("config")),
            revision: 1,
        })
        .expect("configure after Preview");
    wait_for(&client, &notified, |snapshot| {
        snapshot.configured_revision == 1 && snapshot.preview.is_some()
    });
    assert!(worker.shutdown().worker.is_ok());
}

#[test]
fn preview_plays_over_automatic_suppression_and_a_lock_fades_from_its_last_value_to_6500_k() {
    let directory = tempfile::tempdir().expect("directory");
    let config = ConfigInput {
        suppression: vec![crate::AppEntry::new("game.exe", "game.exe")],
        ..input(3000)
    }
    .validate()
    .expect("config");
    ConfigStore::new(directory.path())
        .save(&config)
        .expect("saved config");
    let records = Arc::new(Mutex::new(Records::default()));
    let (worker, notified) =
        start_with_foreground(&directory, &records, || Foreground::application("game.exe"));
    let client = worker.client();
    wait_for(&client, &notified, |snapshot| {
        snapshot.suppression.automatic && temperatures(&records).last() == Some(&6500)
    });
    let preview = client
        .submit(ControllerCommand::Preview(PreviewSelection::new(Arc::new(
            config,
        ))))
        .expect("Preview");
    wait_for(&client, &notified, |snapshot| {
        acknowledged(snapshot, &preview)
            && snapshot.preview.is_some()
            && temperatures(&records).last() == Some(&3000)
    });
    assert!(matches!(
        preview.completion.try_recv().expect("Preview result"),
        CommandOutcome::Applied
    ));
    let before = records.lock().expect("records").calls.len();
    let lock = client.submit(ControllerCommand::Lock).expect("lock");
    wait_for(&client, &notified, |snapshot| {
        acknowledged(snapshot, &lock)
            && !snapshot.preview_active
            && kelvins(&calls_since(&records, before)).last() == Some(&6500)
    });
    let calls = calls_since(&records, before);
    assert_eq!(
        calls
            .iter()
            .find(|call| matches!(call, Call::Temperature(..))),
        Some(&Call::Temperature(3000, TemperatureMode::Hold)),
        "{calls:?}"
    );
    let written = kelvins(&calls);
    assert!(
        written.windows(2).all(|pair| pair[0] < pair[1]),
        "{calls:?}"
    );
    assert!(worker.shutdown().worker.is_ok());
}

#[test]
fn a_worker_without_a_configuration_makes_no_native_call() {
    let records = Arc::new(Mutex::new(Records::default()));
    let (notify, notified) = mpsc::sync_channel(1);
    let worker = ControllerWorker::with_native(
        "circadia.exe",
        None,
        move || match notify.try_send(()) {
            Ok(()) | Err(mpsc::TrySendError::Full(())) => Ok(()),
            Err(mpsc::TrySendError::Disconnected(())) => {
                Err(io::Error::other("test receiver disconnected"))
            }
        },
        Native::with_backend(Backend(Arc::clone(&records))),
        || Foreground::Unknown,
    )
    .expect("worker");
    let client = worker.client();
    let snapshot = wait_for(&client, &notified, |_| true);
    assert_eq!(snapshot.scheduling, SchedulingState::Waiting);
    let exit = worker.shutdown();
    assert!(exit.native.is_none());
    assert_eq!(records.lock().expect("records").calls, []);
}

struct Started {
    worker: ControllerWorker,
    records: Arc<Mutex<Records>>,
    before: usize,
    _notified: mpsc::Receiver<()>,
}

fn start_at_kelvin(directory: &TempDir, ordinary_fade_ms: i64) -> Started {
    ConfigStore::new(directory.path())
        .save(
            &ConfigInput {
                ordinary_fade_ms,
                ..input(2400)
            }
            .validate()
            .expect("config"),
        )
        .expect("saved config");
    let mut records = Records::default();
    records.settings.temperature = Some(2400);
    let records = Arc::new(Mutex::new(records));
    let (worker, notified) = start(directory, &records);
    let client = worker.client();
    wait_for(&client, &notified, |snapshot| {
        snapshot.last_scheduled == Some(2400)
    });
    let before = records.lock().expect("records").calls.len();
    Started {
        worker,
        records,
        before,
        _notified: notified,
    }
}

fn kelvins(calls: &[Call]) -> Vec<u16> {
    calls
        .iter()
        .filter_map(|call| match call {
            Call::Temperature(kelvin, _) => Some(*kelvin),
            Call::Register
            | Call::Settings
            | Call::State
            | Call::Schedule
            | Call::Cleanup
            | Call::Activate(_)
            | Call::Release => None,
        })
        .collect()
}

#[test]
fn quit_fades_to_6500_k_before_cleanup_and_off() {
    let directory = tempfile::tempdir().expect("directory");
    let Started {
        worker,
        records,
        before,
        _notified,
    } = start_at_kelvin(&directory, 250);
    worker
        .client()
        .request_exit(ExitKind::Quit)
        .expect("exit requested");
    let exit = worker.shutdown();
    assert!(exit.worker.is_ok(), "{:?}", exit.worker);
    let native = exit.native.expect("exit after begun access");
    assert!(native.preview.is_ok());
    assert!(native.off.is_ok());
    let calls = records.lock().expect("records").calls.split_off(before);
    let written = kelvins(&calls);
    assert!(written.len() > 2, "{calls:?}");
    assert_eq!(written.last(), Some(&6500), "{calls:?}");
    assert!(
        written.windows(2).all(|pair| pair[0] < pair[1]),
        "{calls:?}"
    );
    assert!(
        calls.ends_with(&[Call::Cleanup, Call::Activate(false)]),
        "{calls:?}"
    );
}

#[test]
fn confirmed_session_end_during_the_quit_fade_skips_the_rest_of_the_fade() {
    let directory = tempfile::tempdir().expect("directory");
    let Started {
        worker,
        records,
        before,
        _notified,
    } = start_at_kelvin(&directory, 10_000);
    let client = worker.client();
    client.request_exit(ExitKind::Quit).expect("Quit requested");
    let deadline = Instant::now() + Duration::from_secs(5);
    while !records.lock().expect("records").calls[before..]
        .iter()
        .any(|call| matches!(call, Call::Temperature(_, TemperatureMode::Hold)))
    {
        assert!(Instant::now() < deadline, "exit fade did not start");
        std::thread::sleep(Duration::from_millis(5));
    }
    let ending = Instant::now();
    client
        .request_exit(ExitKind::SessionEnd)
        .expect("session end requested");
    let exit = worker.shutdown();
    assert!(ending.elapsed() < Duration::from_secs(5));
    assert!(exit.worker.is_ok(), "{:?}", exit.worker);
    let calls = records.lock().expect("records").calls.split_off(before);
    assert!(
        kelvins(&calls).iter().all(|kelvin| *kelvin < 6500),
        "{calls:?}"
    );
    assert!(
        calls.ends_with(&[Call::Cleanup, Call::Activate(false)]),
        "{calls:?}"
    );
}

#[test]
fn quit_after_a_confirmed_session_end_does_not_start_a_fade() {
    let directory = tempfile::tempdir().expect("directory");
    let Started {
        worker,
        records,
        before,
        _notified,
    } = start_at_kelvin(&directory, 250);
    let client = worker.client();
    client
        .request_exit(ExitKind::SessionEnd)
        .expect("session end requested");
    client.request_exit(ExitKind::Quit).expect("Quit requested");
    let exit = worker.shutdown();
    assert!(exit.worker.is_ok(), "{:?}", exit.worker);
    assert_eq!(
        records.lock().expect("records").calls.get(before..),
        Some([Call::Cleanup, Call::Activate(false)].as_slice())
    );
}

fn exit_client() -> (ControllerClient, CalculationWorker) {
    let calculation = CalculationWorker::start(|| Ok(())).expect("calculation worker");
    let shared = Arc::new(Shared {
        origin: Instant::now(),
        queue: Mutex::new(Queue::default()),
        latest: Mutex::new(None),
        generation: AtomicU64::new(0),
        exit: AtomicU8::new(ExitRequest::None as u8),
        finished: AtomicBool::new(false),
        wake: Arc::new(NativeWake::new().expect("wake event")),
        calculation: calculation.client(),
        notify: Arc::new(|| Ok(())),
    });
    (ControllerClient(shared), calculation)
}

#[test_case(ExitKind::Panic, ExitKind::SessionEnd, ExitRequest::SessionEnd; "session end after panic")]
#[test_case(ExitKind::SessionEnd, ExitKind::Panic, ExitRequest::Panic; "panic after session end")]
#[test_case(ExitKind::Quit, ExitKind::SessionEnd, ExitRequest::SessionEnd; "session end after quit")]
#[test_case(ExitKind::Quit, ExitKind::Panic, ExitRequest::Panic; "panic after quit")]
fn a_later_session_end_or_panic_replaces_the_earlier_exit_request(
    earlier: ExitKind,
    later: ExitKind,
    expected: ExitRequest,
) {
    let (client, calculation) = exit_client();
    client
        .request_exit(earlier)
        .expect("earlier exit requested");
    client.request_exit(later).expect("later exit requested");
    assert_eq!(client.0.exit(), expected);
    calculation.shutdown().expect("calculation shutdown");
}

#[test_case(ExitKind::SessionEnd, ExitRequest::SessionEnd; "after session end")]
#[test_case(ExitKind::Panic, ExitRequest::Panic; "after panic")]
fn quit_does_not_replace_an_earlier_exit_request(earlier: ExitKind, expected: ExitRequest) {
    let (client, calculation) = exit_client();
    client
        .request_exit(earlier)
        .expect("earlier exit requested");
    client.request_exit(ExitKind::Quit).expect("Quit requested");
    assert_eq!(client.0.exit(), expected);
    calculation.shutdown().expect("calculation shutdown");
}

#[test]
fn quit_preserves_the_cleanup_for_an_unrequested_worker_exit() {
    let (client, calculation) = exit_client();
    assert_eq!(client.0.exit(), ExitRequest::None);
    client.0.request(ExitRequest::Stopped);
    assert_eq!(client.0.exit(), ExitRequest::Stopped);
    client.request_exit(ExitKind::Quit).expect("Quit requested");
    assert_eq!(client.0.exit(), ExitRequest::Stopped);
    client
        .request_exit(ExitKind::SessionEnd)
        .expect("session end requested");
    client.0.request(ExitRequest::Stopped);
    assert_eq!(client.0.exit(), ExitRequest::SessionEnd);
    calculation.shutdown().expect("calculation shutdown");
}

#[test]
fn quit_followed_by_the_end_of_the_worker_run_still_fades_to_6500_k_before_cleanup_and_off() {
    let directory = tempfile::tempdir().expect("directory");
    let Started {
        worker,
        records,
        before,
        _notified,
    } = start_at_kelvin(&directory, 250);
    let client = worker.client();
    client.request_exit(ExitKind::Quit).expect("Quit requested");
    let deadline = Instant::now() + Duration::from_secs(10);
    while !client.is_finished() {
        assert!(Instant::now() < deadline, "worker did not finish");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(client.0.exit(), ExitRequest::Quit);
    let exit = worker.shutdown();
    assert!(exit.worker.is_ok(), "{:?}", exit.worker);
    let calls = records.lock().expect("records").calls.split_off(before);
    assert_eq!(kelvins(&calls).last(), Some(&6500), "{calls:?}");
    assert!(
        calls.ends_with(&[Call::Cleanup, Call::Activate(false)]),
        "{calls:?}"
    );
}

fn exit_step_records(log: &[String]) -> Vec<&str> {
    log.iter()
        .map(String::as_str)
        .filter(|record| record.contains(" exit step "))
        .collect()
}

fn wait_for_held_write(records: &Arc<Mutex<Records>>, before: usize) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !records.lock().expect("records").calls[before..]
        .iter()
        .any(|call| matches!(call, Call::Temperature(_, TemperatureMode::Hold)))
    {
        assert!(Instant::now() < deadline, "fade did not start");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test_case(false, "succeeded"; "off succeeds")]
#[test_case(true, "failed"; "off fails")]
fn quit_at_2400_k_records_the_exit_fade_preview_cleanup_and_off_attempt_in_order(
    off_fails: bool,
    off: &str,
) {
    let directory = tempfile::tempdir().expect("directory");
    let log = crate::log::capture(tracing::Level::DEBUG, || {
        let Started {
            worker,
            records,
            _notified,
            ..
        } = start_at_kelvin(&directory, 250);
        records.lock().expect("records").off_fails = off_fails;
        worker
            .client()
            .request_exit(ExitKind::Quit)
            .expect("exit requested");
        assert!(worker.shutdown().worker.is_ok());
    });
    assert_eq!(
        exit_step_records(&log),
        [
            r#"DEBUG circadia_app::log: exit step started step="exit fade""#,
            r#"DEBUG circadia_app::log: exit step finished step="exit fade" outcome="succeeded""#,
            r#"DEBUG circadia_app::log: exit step started step="preview cleanup""#,
            r#"DEBUG circadia_app::log: exit step finished step="preview cleanup" outcome="succeeded""#,
            r#"DEBUG circadia_app::log: exit step started step="off attempt""#,
            &format!(
                r#"DEBUG circadia_app::log: exit step finished step="off attempt" outcome="{off}""#
            ),
        ]
    );
}

#[test]
fn confirmed_session_end_during_the_quit_fade_records_the_exit_fade_as_failed() {
    let directory = tempfile::tempdir().expect("directory");
    let log = crate::log::capture(tracing::Level::DEBUG, || {
        let Started {
            worker,
            records,
            before,
            _notified,
        } = start_at_kelvin(&directory, 10_000);
        let client = worker.client();
        client.request_exit(ExitKind::Quit).expect("Quit requested");
        wait_for_held_write(&records, before);
        client
            .request_exit(ExitKind::SessionEnd)
            .expect("session end requested");
        assert!(worker.shutdown().worker.is_ok());
    });
    assert_eq!(
        exit_step_records(&log),
        [
            r#"DEBUG circadia_app::log: exit step started step="exit fade""#,
            r#"DEBUG circadia_app::log: exit step finished step="exit fade" outcome="failed""#,
            r#"DEBUG circadia_app::log: exit step started step="preview cleanup""#,
            r#"DEBUG circadia_app::log: exit step finished step="preview cleanup" outcome="succeeded""#,
            r#"DEBUG circadia_app::log: exit step started step="off attempt""#,
            r#"DEBUG circadia_app::log: exit step finished step="off attempt" outcome="succeeded""#,
        ]
    );
}

#[test]
fn quit_during_the_turn_off_fade_records_its_shared_steps_under_the_exit_step_names() {
    let directory = tempfile::tempdir().expect("directory");
    let log = crate::log::capture(tracing::Level::DEBUG, || {
        let Started {
            worker,
            records,
            before,
            _notified,
        } = start_at_kelvin(&directory, 1500);
        let client = worker.client();
        client
            .submit(ControllerCommand::Configure {
                config: Arc::new(
                    ConfigInput {
                        ordinary_fade_ms: 1500,
                        ..unmanaged(2400)
                    }
                    .validate()
                    .expect("config"),
                ),
                revision: 1,
            })
            .expect("configure");
        wait_for_held_write(&records, before);
        client.request_exit(ExitKind::Quit).expect("Quit requested");
        assert!(worker.shutdown().worker.is_ok());
        let calls = calls_since(&records, before);
        assert_eq!(kelvins(&calls).last(), Some(&6500), "{calls:?}");
        assert!(!calls.contains(&Call::Release), "{calls:?}");
    });
    assert_eq!(
        exit_step_records(&log),
        [
            r#"DEBUG circadia_app::log: exit step started step="exit fade""#,
            r#"DEBUG circadia_app::log: exit step finished step="exit fade" outcome="succeeded""#,
            r#"DEBUG circadia_app::log: exit step started step="preview cleanup""#,
            r#"DEBUG circadia_app::log: exit step finished step="preview cleanup" outcome="succeeded""#,
            r#"DEBUG circadia_app::log: exit step started step="off attempt""#,
            r#"DEBUG circadia_app::log: exit step finished step="off attempt" outcome="succeeded""#,
        ]
    );
}

#[test]
fn panic_cleanup_records_its_start_and_outcome_around_the_cleanup_and_off_attempts() {
    let directory = tempfile::tempdir().expect("directory");
    let log = crate::log::capture(tracing::Level::DEBUG, || {
        let Started {
            worker, _notified, ..
        } = start_at_kelvin(&directory, 250);
        let client = worker.client();
        client.finish_after_panic(
            &OnceLock::new(),
            Duration::from_secs(2),
            &panic_cleanup_records,
        );
        assert!(client.is_finished());
        assert!(worker.shutdown().worker.is_ok());
    });
    assert_eq!(
        exit_step_records(&log),
        [
            r#"DEBUG circadia_app::log: exit step started step="panic cleanup""#,
            r#"DEBUG circadia_app::log: exit step started step="preview cleanup""#,
            r#"DEBUG circadia_app::log: exit step finished step="preview cleanup" outcome="succeeded""#,
            r#"DEBUG circadia_app::log: exit step started step="off attempt""#,
            r#"DEBUG circadia_app::log: exit step finished step="off attempt" outcome="succeeded""#,
            r#"DEBUG circadia_app::log: exit step finished step="panic cleanup" outcome="succeeded""#,
        ]
    );
}

#[test]
fn panic_cleanup_that_reaches_its_deadline_records_that_it_failed() {
    let directory = tempfile::tempdir().expect("directory");
    saved(&directory);
    let log = crate::log::capture(tracing::Level::DEBUG, || {
        let (entered, blocked) = mpsc::sync_channel(1);
        let (release, finish) = mpsc::sync_channel(1);
        let records = Arc::new(Mutex::new(Records {
            blocked: Some((entered, finish)),
            ..Records::default()
        }));
        let (worker, _notified) = start(&directory, &records);
        let client = worker.client();
        blocked
            .recv_timeout(Duration::from_secs(10))
            .expect("native operation blocked");
        client.finish_after_panic(
            &OnceLock::new(),
            Duration::from_millis(200),
            &panic_cleanup_records,
        );
        assert!(!client.is_finished());
        release.send(()).expect("finish native call");
        assert!(worker.shutdown().worker.is_ok());
    });
    assert_eq!(
        exit_step_records(&log),
        [
            r#"DEBUG circadia_app::log: exit step started step="panic cleanup""#,
            r#"DEBUG circadia_app::log: exit step finished step="panic cleanup" outcome="failed""#,
            r#"DEBUG circadia_app::log: exit step started step="preview cleanup""#,
            r#"DEBUG circadia_app::log: exit step finished step="preview cleanup" outcome="succeeded""#,
            r#"DEBUG circadia_app::log: exit step started step="off attempt""#,
            r#"DEBUG circadia_app::log: exit step finished step="off attempt" outcome="succeeded""#,
        ]
    );
}

#[test]
fn exit_steps_are_not_recorded_at_the_default_level() {
    let directory = tempfile::tempdir().expect("directory");
    let log = crate::log::capture(tracing::Level::INFO, || {
        let Started {
            worker, _notified, ..
        } = start_at_kelvin(&directory, 250);
        let client = worker.client();
        client.request_exit(ExitKind::Quit).expect("Quit requested");
        client.finish_after_panic(&OnceLock::new(), Duration::from_secs(2), &|_| {});
        assert!(client.is_finished());
        assert!(worker.shutdown().worker.is_ok());
    });
    assert_eq!(exit_step_records(&log), Vec::<&str>::new());
}

fn unmanaged(kelvin: i64) -> ConfigInput {
    ConfigInput {
        manage_night_light: false,
        ..input(kelvin)
    }
}

fn start_unmanaged(
    directory: &TempDir,
    records: &Arc<Mutex<Records>>,
) -> (ControllerWorker, mpsc::Receiver<()>) {
    ConfigStore::new(directory.path())
        .save(&unmanaged(3400).validate().expect("config"))
        .expect("saved config");
    start(directory, records)
}

fn configure(
    client: &ControllerClient,
    notified: &mpsc::Receiver<()>,
    config: ConfigInput,
    revision: u64,
    until: impl Fn(&ControllerSnapshot) -> bool,
) -> Arc<ControllerSnapshot> {
    client
        .submit(ControllerCommand::Configure {
            config: Arc::new(config.validate().expect("config")),
            revision,
        })
        .expect("configure");
    wait_for(client, notified, |snapshot| {
        snapshot.configured_revision == revision && until(snapshot)
    })
}

#[test]
fn management_off_rejects_preview_manual_suppression_and_retry_without_native_calls() {
    let directory = tempfile::tempdir().expect("directory");
    let records = Arc::new(Mutex::new(Records::default()));
    let (worker, notified) = start_unmanaged(&directory, &records);
    let client = worker.client();
    let snapshot = wait_for(&client, &notified, |snapshot| {
        snapshot.scheduling == SchedulingState::Available
    });
    assert_eq!(snapshot.management, ManagementState::Off);
    for command in [
        ControllerCommand::Preview(PreviewSelection::new(Arc::new(
            unmanaged(3400).validate().expect("config"),
        ))),
        ControllerCommand::Manual(ManualCommand::Start),
        ControllerCommand::Recompute(Recompute::Retry),
    ] {
        let receipt = client.submit(command).expect("command");
        let snapshot = wait_for(&client, &notified, |snapshot| {
            acknowledged(snapshot, &receipt)
        });
        assert!(
            matches!(snapshot.command, Some((_, CommandOutcome::Unavailable))),
            "{:?}",
            snapshot.command
        );
        assert!(!snapshot.preview_active && !snapshot.suppression.manual());
    }
    let exit = worker.shutdown();
    assert!(exit.native.is_none());
    assert_eq!(records.lock().expect("records").calls, []);
}

#[test]
fn turning_management_on_and_off_records_each_change_once_and_hands_night_light_back() {
    let directory = tempfile::tempdir().expect("directory");
    let records = Arc::new(Mutex::new(Records::default()));
    let log = crate::log::capture(tracing::Level::INFO, || {
        let (worker, notified) = start_unmanaged(&directory, &records);
        let client = worker.client();
        wait_for(&client, &notified, |snapshot| {
            snapshot.scheduling == SchedulingState::Available
        });
        assert_eq!(records.lock().expect("records").calls, []);
        configure(&client, &notified, input(3400), 1, |snapshot| {
            snapshot.management == ManagementState::On && last_scheduled(snapshot, 3400)
        });
        assert_eq!(
            records.lock().expect("records").calls.first(),
            Some(&Call::Register)
        );
        configure(&client, &notified, unmanaged(3400), 2, |snapshot| {
            snapshot.management == ManagementState::Off
        });
        assert!(
            records.lock().expect("records").calls.ends_with(&[
                Call::Cleanup,
                Call::Activate(false),
                Call::Release
            ]),
            "{:?}",
            records.lock().expect("records").calls
        );
        let before = records.lock().expect("records").calls.len();
        let exit = worker.shutdown();
        assert!(exit.native.is_none());
        assert_eq!(records.lock().expect("records").calls.len(), before);
    });
    let management: Vec<_> = log
        .iter()
        .filter(|record| record.contains(": management "))
        .collect();
    assert_eq!(
        management,
        [
            "INFO circadia_app::controller::worker: management started",
            "INFO circadia_app::controller::worker: management ended",
        ]
    );
}

fn calls_since(records: &Arc<Mutex<Records>>, before: usize) -> Vec<Call> {
    records.lock().expect("records").calls[before..].to_vec()
}

#[test]
fn panic_cleanup_while_managing_at_2400_k_turns_night_light_off_without_a_fade_within_2_seconds() {
    let directory = tempfile::tempdir().expect("directory");
    let Started {
        worker,
        records,
        before,
        _notified,
    } = start_at_kelvin(&directory, 250);
    let client = worker.client();
    let started = Instant::now();
    client.finish_after_panic(&OnceLock::new(), Duration::from_secs(2), &|_| {});
    assert!(client.is_finished());
    assert!(started.elapsed() < Duration::from_secs(2));
    assert_eq!(
        calls_since(&records, before),
        [Call::Cleanup, Call::Activate(false)]
    );
    assert!(worker.shutdown().worker.is_ok());
}

#[test]
fn panic_cleanup_waits_for_a_120_ms_library_call_and_then_turns_night_light_off() {
    let directory = tempfile::tempdir().expect("directory");
    saved(&directory);
    let (entered, blocked) = mpsc::sync_channel(1);
    let (release, finish) = mpsc::sync_channel(1);
    let records = Arc::new(Mutex::new(Records {
        blocked: Some((entered, finish)),
        ..Records::default()
    }));
    let (worker, _notified) = start(&directory, &records);
    let client = worker.client();
    blocked
        .recv_timeout(Duration::from_secs(10))
        .expect("native operation blocked");
    let started = Instant::now();
    let call = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(120));
        release.send(()).expect("finish native call");
    });
    client.finish_after_panic(&OnceLock::new(), Duration::from_secs(2), &|_| {});
    let waited = started.elapsed();
    call.join().expect("library call thread");
    assert!(client.is_finished());
    assert!(waited >= Duration::from_millis(100), "{waited:?}");
    assert!(waited < Duration::from_secs(2), "{waited:?}");
    let calls = records.lock().expect("records").calls.clone();
    assert!(
        matches!(
            calls.as_slice(),
            [
                ..,
                Call::Temperature(..),
                Call::Cleanup,
                Call::Activate(false)
            ]
        ),
        "{calls:?}"
    );
    assert!(worker.shutdown().worker.is_ok());
}

#[test]
fn panic_cleanup_during_the_turn_off_fade_skips_the_rest_of_the_fade_and_makes_each_attempt_once() {
    let directory = tempfile::tempdir().expect("directory");
    let Started {
        worker,
        records,
        before,
        _notified,
    } = start_at_kelvin(&directory, 10_000);
    let client = worker.client();
    client
        .submit(ControllerCommand::Configure {
            config: Arc::new(
                ConfigInput {
                    ordinary_fade_ms: 10_000,
                    ..unmanaged(2400)
                }
                .validate()
                .expect("config"),
            ),
            revision: 1,
        })
        .expect("configure");
    let deadline = Instant::now() + Duration::from_secs(5);
    while !calls_since(&records, before)
        .iter()
        .any(|call| matches!(call, Call::Temperature(_, TemperatureMode::Hold)))
    {
        assert!(Instant::now() < deadline, "turn-off fade did not start");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        client
            .snapshot()
            .expect("snapshot")
            .expect("published")
            .management,
        ManagementState::TurningOff
    );
    let started = Instant::now();
    client.finish_after_panic(&OnceLock::new(), Duration::from_secs(2), &|_| {});
    assert!(client.is_finished());
    assert!(started.elapsed() < Duration::from_secs(2));
    let calls = calls_since(&records, before);
    assert!(
        kelvins(&calls).iter().all(|kelvin| *kelvin < 6500),
        "{calls:?}"
    );
    assert!(
        calls.ends_with(&[Call::Cleanup, Call::Activate(false)]),
        "{calls:?}"
    );
    assert_eq!(
        calls
            .iter()
            .filter(|call| matches!(call, Call::Activate(false) | Call::Release))
            .count(),
        1,
        "{calls:?}"
    );
    assert!(worker.shutdown().worker.is_ok());
}

#[test]
fn panic_cleanup_after_turning_management_off_finished_makes_no_native_call() {
    let directory = tempfile::tempdir().expect("directory");
    let Started {
        worker,
        records,
        _notified: notified,
        ..
    } = start_at_kelvin(&directory, 250);
    let client = worker.client();
    configure(&client, &notified, unmanaged(2400), 1, |snapshot| {
        snapshot.management == ManagementState::Off
    });
    let before = records.lock().expect("records").calls.len();
    client.finish_after_panic(&OnceLock::new(), Duration::from_secs(2), &|_| {});
    assert!(client.is_finished());
    let exit = worker.shutdown();
    assert!(exit.native.is_none());
    assert_eq!(calls_since(&records, before), []);
}

#[test]
fn the_same_off_failure_after_management_turns_on_again_is_recorded_again() {
    let directory = tempfile::tempdir().expect("directory");
    let log = crate::log::capture(tracing::Level::INFO, || {
        let Started {
            worker,
            records,
            _notified: notified,
            ..
        } = start_at_kelvin(&directory, 250);
        records.lock().expect("records").off_fails = true;
        let client = worker.client();
        let off_failed = |snapshot: &ControllerSnapshot| {
            snapshot.management == ManagementState::Off && !snapshot.native_errors.is_empty()
        };
        configure(&client, &notified, unmanaged(2400), 1, off_failed);
        configure(&client, &notified, input(2400), 2, |snapshot| {
            snapshot.management == ManagementState::On && snapshot.native_errors.is_empty()
        });
        configure(&client, &notified, unmanaged(2400), 3, off_failed);
        assert!(worker.shutdown().worker.is_ok());
    });
    let failures: Vec<_> = failure_records(&log)
        .into_iter()
        .filter(|record| record.contains("failure operation=native_activation_write"))
        .collect();
    assert_eq!(failures.len(), 2, "{log:?}");
}

#[test]
fn a_failed_off_attempt_while_turning_off_is_reported_once_and_not_retried() {
    let directory = tempfile::tempdir().expect("directory");
    let Started {
        worker,
        records,
        _notified: notified,
        ..
    } = start_at_kelvin(&directory, 250);
    records.lock().expect("records").off_fails = true;
    let client = worker.client();
    let snapshot = configure(&client, &notified, unmanaged(2400), 1, |snapshot| {
        snapshot.management == ManagementState::Off
    });
    assert_eq!(
        snapshot.native_errors.keys().copied().collect::<Vec<_>>(),
        [DiagnosticOperation::NativeActivationWrite]
    );
    assert!(
        !snapshot
            .accepted
            .as_ref()
            .expect("accepted")
            .input()
            .manage_night_light
    );
    let attempts = || {
        records
            .lock()
            .expect("records")
            .calls
            .iter()
            .filter(|call| **call == Call::Activate(false))
            .count()
    };
    assert_eq!(attempts(), 1);
    let retry = client
        .submit(ControllerCommand::Recompute(Recompute::Retry))
        .expect("retry");
    let snapshot = wait_for(&client, &notified, |snapshot| {
        acknowledged(snapshot, &retry)
    });
    assert!(matches!(
        snapshot.command,
        Some((_, CommandOutcome::Unavailable))
    ));
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(attempts(), 1);
    assert_eq!(
        client
            .snapshot()
            .expect("snapshot")
            .expect("published")
            .native_errors
            .len(),
        1
    );
    let exit = worker.shutdown();
    assert!(exit.native.is_none());
    assert_eq!(attempts(), 1);
}

fn panic_cleanup_records(finished: Option<bool>) {
    match finished {
        None => crate::log::exit_step_started("panic cleanup"),
        Some(succeeded) => crate::log::exit_step_finished("panic cleanup", succeeded),
    }
}
