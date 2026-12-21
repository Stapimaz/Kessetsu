use crate::ir::{Analysis, SimulatorCompatibility};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

pub const SIMULATION_SCHEMA_VERSION: &str = "kessetsu.simulation.v1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeSimulationContext {
    pub compatibility: SimulatorCompatibility,
    pub resources: BTreeMap<String, Vec<u8>>,
}

impl Default for NativeSimulationContext {
    fn default() -> Self {
        Self {
            compatibility: SimulatorCompatibility::Ngspice,
            resources: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimulationRequest {
    pub schema_version: String,
    pub netlist: String,
    pub analyses: Vec<Analysis>,
    pub timeout_ms: u64,
    pub artifact_policy: ArtifactPolicy,
}

impl SimulationRequest {
    pub fn new(netlist: impl Into<String>, analyses: Vec<Analysis>) -> Self {
        Self {
            schema_version: SIMULATION_SCHEMA_VERSION.to_string(),
            netlist: netlist.into(),
            analyses,
            // A multi-stage transient bench can take tens of seconds on a
            // student laptop; this matches the per-case study limit.
            timeout_ms: 120_000,
            artifact_policy: ArtifactPolicy::CleanupAlways,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactPolicy {
    CleanupAlways,
    RetainOnFailure,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SimulationStatus {
    Succeeded,
    Failed,
    TimedOut,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimulatorProcessStatus {
    pub exit_code: Option<i32>,
    pub success: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimulatorInfo {
    pub executable: String,
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimulationResult {
    pub schema_version: String,
    pub status: SimulationStatus,
    pub analyses: Vec<Analysis>,
    pub simulator: SimulatorInfo,
    pub process: SimulatorProcessStatus,
    pub measurements: BTreeMap<String, f64>,
    pub datasets: Vec<AnalysisDataset>,
    pub diagnostics: Vec<SimulatorDiagnostic>,
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
    pub raw_log: SimulatorLog,
    pub artifacts: Vec<SimulationArtifact>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnalysisDataset {
    pub index: usize,
    pub analysis: Analysis,
    pub data: Dataset,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Dataset {
    OperatingPoint { values: BTreeMap<String, f64> },
    Transient(RealSeriesDataset),
    Ac(ComplexSeriesDataset),
    DcSweep(RealSeriesDataset),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RealSeriesDataset {
    pub axis: SeriesAxis,
    pub signals: BTreeMap<String, Vec<f64>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComplexSeriesDataset {
    pub frequency_hz: Vec<f64>,
    pub signals: BTreeMap<String, ComplexSeries>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComplexSeries {
    pub real: Vec<f64>,
    pub imaginary: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeriesAxis {
    pub name: String,
    pub values: Vec<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SimulatorDiagnosticSeverity {
    Warning,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SimulatorDiagnosticKind {
    Warning,
    Convergence,
    Fatal,
    ResultParse,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimulatorDiagnostic {
    pub code: String,
    pub severity: SimulatorDiagnosticSeverity,
    pub kind: SimulatorDiagnosticKind,
    pub message: String,
}

impl SimulationResult {
    pub fn succeeded(&self) -> bool {
        self.status == SimulationStatus::Succeeded
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimulatorLog {
    pub stdout: String,
    pub stderr: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimulationArtifact {
    pub kind: String,
    pub path: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SimulationRunErrorKind {
    Io,
    Launch,
    VersionCheck,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimulationRunError {
    pub kind: SimulationRunErrorKind,
    pub message: String,
}

impl std::fmt::Display for SimulationRunError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for SimulationRunError {}

#[derive(Clone, Default)]
pub struct CancellationToken {
    cancelled: Arc<AtomicBool>,
}

impl CancellationToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }
}

pub trait SimulationRunner {
    fn run(
        &self,
        request: &SimulationRequest,
        cancellation: &CancellationToken,
    ) -> Result<SimulationResult, SimulationRunError>;
}

pub fn analysis_data_filename(index: usize, analysis: &Analysis) -> String {
    format!("kessetsu-analysis-{index:03}-{}.data", analysis.kind_name())
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use super::*;
    use crate::simulation_parser::{
        classify_simulator_log, parse_measurements, parse_wrdata, result_parse_diagnostic,
    };
    use std::env;
    use std::fs;
    use std::io::Read;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
    use std::thread;
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    static NEXT_RUN_ID: AtomicU64 = AtomicU64::new(0);

    #[derive(Debug, Clone)]
    pub struct NgspiceRunner {
        executable: PathBuf,
    }

    impl NgspiceRunner {
        pub fn discover() -> Self {
            Self::new(discover_ngspice_path())
        }

        pub fn new(executable: impl Into<PathBuf>) -> Self {
            Self {
                executable: executable.into(),
            }
        }

        pub fn executable(&self) -> &Path {
            &self.executable
        }

        fn probe_version(&self) -> Result<String, SimulationRunError> {
            let cancellation = CancellationToken::new();
            let captured = execute_process(
                &self.executable,
                &["-v"],
                None,
                Duration::from_secs(5),
                &cancellation,
            )?;
            if !captured.success {
                return Err(run_error(
                    SimulationRunErrorKind::VersionCheck,
                    format!(
                        "Ngspice version check failed for '{}' with process status {}.",
                        self.executable.display(),
                        display_exit_code(captured.exit_code)
                    ),
                ));
            }
            let output = if captured.stdout.trim().is_empty() {
                captured.stderr.as_str()
            } else {
                captured.stdout.as_str()
            };
            let version = output.lines().find_map(|line| {
                line.split_whitespace()
                    .map(|token| token.trim_matches('*'))
                    .find(|token| token.to_ascii_lowercase().starts_with("ngspice"))
            });
            let Some(version) = version else {
                return Err(run_error(
                    SimulationRunErrorKind::VersionCheck,
                    format!(
                        "Ngspice version check at '{}' produced no recognizable version.",
                        self.executable.display()
                    ),
                ));
            };
            Ok(version.to_string())
        }

        pub fn info(&self) -> Result<SimulatorInfo, SimulationRunError> {
            Ok(SimulatorInfo {
                executable: self.executable.to_string_lossy().into_owned(),
                version: self.probe_version()?,
            })
        }

        pub fn run_with_context(
            &self,
            request: &SimulationRequest,
            context: &NativeSimulationContext,
            cancellation: &CancellationToken,
        ) -> Result<SimulationResult, SimulationRunError> {
            self.run_inner(request, context, cancellation)
        }

        fn run_inner(
            &self,
            request: &SimulationRequest,
            context: &NativeSimulationContext,
            cancellation: &CancellationToken,
        ) -> Result<SimulationResult, SimulationRunError> {
            if request.schema_version != SIMULATION_SCHEMA_VERSION {
                return Err(run_error(
                    SimulationRunErrorKind::Io,
                    format!(
                        "Unsupported simulation request schema '{}'; expected '{}'.",
                        request.schema_version, SIMULATION_SCHEMA_VERSION
                    ),
                ));
            }

            if cancellation.is_cancelled() {
                return Ok(cancelled_before_launch(request, &self.executable));
            }
            let version = self.probe_version()?;
            let run_directory = RunDirectory::create()?;
            stage_resources(run_directory.path(), &context.resources)?;
            let netlist_path = run_directory.path().join("circuit.spice");
            fs::write(&netlist_path, &request.netlist).map_err(|error| {
                run_error(
                    SimulationRunErrorKind::Io,
                    format!(
                        "Failed to write temporary SPICE netlist '{}': {error}",
                        netlist_path.display()
                    ),
                )
            })?;

            let timeout = Duration::from_millis(request.timeout_ms.max(1));
            let args = match context.compatibility {
                SimulatorCompatibility::Ngspice => vec!["-n", "-b", "circuit.spice"],
                SimulatorCompatibility::NgspicePs => {
                    vec!["-D", "ngbehavior=ps", "-n", "-b", "circuit.spice"]
                }
            };
            let captured = execute_process(
                &self.executable,
                &args,
                Some(run_directory.path()),
                timeout,
                cancellation,
            )?;

            finish_run(request, captured, run_directory, &self.executable, version)
        }
    }

    impl SimulationRunner for NgspiceRunner {
        fn run(
            &self,
            request: &SimulationRequest,
            cancellation: &CancellationToken,
        ) -> Result<SimulationResult, SimulationRunError> {
            self.run_inner(request, &NativeSimulationContext::default(), cancellation)
        }
    }

    fn stage_resources(
        run_directory: &Path,
        resources: &BTreeMap<String, Vec<u8>>,
    ) -> Result<(), SimulationRunError> {
        for (reference, bytes) in resources {
            crate::models::validate_external_resource_reference(reference).map_err(|reason| {
                run_error(
                    SimulationRunErrorKind::Io,
                    format!("Invalid external simulation resource '{reference}': {reason}"),
                )
            })?;
            let destination = reference
                .split('/')
                .fold(run_directory.to_path_buf(), |path, segment| {
                    path.join(segment)
                });
            if let Some(parent) = destination.parent() {
                fs::create_dir_all(parent).map_err(|error| {
                    run_error(
                        SimulationRunErrorKind::Io,
                        format!("Failed to create temporary external-model directory: {error}"),
                    )
                })?;
            }
            fs::write(&destination, bytes).map_err(|error| {
                run_error(
                    SimulationRunErrorKind::Io,
                    format!("Failed to stage external simulation resource '{reference}': {error}"),
                )
            })?;
        }
        Ok(())
    }

    fn finish_run(
        request: &SimulationRequest,
        captured: CapturedProcess,
        mut run_directory: RunDirectory,
        executable: &Path,
        version: String,
    ) -> Result<SimulationResult, SimulationRunError> {
        let mut diagnostics = classify_simulator_log(&captured.stdout, &captured.stderr);
        if captured.timed_out {
            // Name the cause; missing datasets after a stop are only a consequence.
            diagnostics.push(SimulatorDiagnostic {
                code: "KES-S002".to_string(),
                severity: SimulatorDiagnosticSeverity::Error,
                kind: SimulatorDiagnosticKind::Fatal,
                message: format!(
                    "Ngspice did not finish within {} and was stopped. Long transient \
                     analyses need more time: shorten the stop time, use a larger step, or \
                     check for very small time constants.",
                    timeout_label(request.timeout_ms)
                ),
            });
        }
        let measurements = match parse_measurements(&captured.stdout) {
            Ok(measurements) => measurements,
            Err(parse_errors) => {
                diagnostics.extend(parse_errors.into_iter().map(|error| {
                    result_parse_diagnostic(format!("Could not parse measurement: {error}"))
                }));
                BTreeMap::new()
            }
        };
        let mut datasets = Vec::new();
        for (index, analysis) in request.analyses.iter().enumerate() {
            let filename = analysis_data_filename(index, analysis);
            let path = run_directory.path().join(&filename);
            if path.is_file() {
                match fs::read_to_string(&path) {
                    Ok(contents) => match parse_wrdata(analysis, &contents) {
                        Ok(data) => datasets.push(AnalysisDataset {
                            index,
                            analysis: analysis.clone(),
                            data,
                        }),
                        Err(error) => diagnostics.push(result_parse_diagnostic(format!(
                            "Could not parse analysis dataset '{filename}': {error}"
                        ))),
                    },
                    Err(error) => diagnostics.push(result_parse_diagnostic(format!(
                        "Could not read analysis dataset '{filename}': {error}"
                    ))),
                }
            } else if !captured.timed_out
                && request.netlist.contains(&format!("wrdata {filename} "))
            {
                diagnostics.push(result_parse_diagnostic(format!(
                    "Ngspice did not produce expected analysis dataset '{filename}'."
                )));
            }
        }

        let has_diagnostic_errors = diagnostics
            .iter()
            .any(|diagnostic| diagnostic.severity == SimulatorDiagnosticSeverity::Error);
        let status = if captured.cancelled {
            SimulationStatus::Cancelled
        } else if captured.timed_out {
            SimulationStatus::TimedOut
        } else if captured.success && !has_diagnostic_errors {
            SimulationStatus::Succeeded
        } else {
            SimulationStatus::Failed
        };

        let mut warnings = diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.severity == SimulatorDiagnosticSeverity::Warning)
            .map(|diagnostic| diagnostic.message.clone())
            .collect::<Vec<_>>();
        let errors = diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.severity == SimulatorDiagnosticSeverity::Error)
            .map(|diagnostic| diagnostic.message.clone())
            .collect::<Vec<_>>();

        let mut artifacts = Vec::new();
        if request.artifact_policy == ArtifactPolicy::RetainOnFailure
            && status != SimulationStatus::Succeeded
        {
            run_directory.retain();
            artifacts.push(SimulationArtifact {
                kind: "run_directory".to_string(),
                path: run_directory.path().to_string_lossy().into_owned(),
            });
        } else if let Err(error) = run_directory.cleanup() {
            let message = format!(
                "Could not remove temporary simulation directory '{}': {error}",
                run_directory.path().display()
            );
            warnings.push(message.clone());
            diagnostics.push(SimulatorDiagnostic {
                code: "KES-S003".to_string(),
                severity: SimulatorDiagnosticSeverity::Warning,
                kind: SimulatorDiagnosticKind::Warning,
                message,
            });
        }

        Ok(SimulationResult {
            schema_version: SIMULATION_SCHEMA_VERSION.to_string(),
            status,
            analyses: request.analyses.clone(),
            simulator: SimulatorInfo {
                executable: executable.to_string_lossy().into_owned(),
                version,
            },
            process: SimulatorProcessStatus {
                exit_code: captured.exit_code,
                success: captured.success,
            },
            measurements,
            datasets,
            diagnostics,
            warnings,
            errors,
            raw_log: SimulatorLog {
                stdout: captured.stdout,
                stderr: captured.stderr,
            },
            artifacts,
        })
    }

    pub(super) struct RunDirectory {
        path: PathBuf,
        cleanup: bool,
    }

    impl RunDirectory {
        pub(super) fn create() -> Result<Self, SimulationRunError> {
            let root = env::temp_dir();
            for _ in 0..16 {
                let sequence = NEXT_RUN_ID.fetch_add(1, AtomicOrdering::Relaxed);
                let timestamp = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_nanos();
                let path = root.join(format!(
                    "kessetsu-sim-{}-{timestamp}-{sequence}",
                    std::process::id()
                ));
                match fs::create_dir(&path) {
                    Ok(()) => {
                        return Ok(Self {
                            path,
                            cleanup: true,
                        });
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(error) => {
                        return Err(run_error(
                            SimulationRunErrorKind::Io,
                            format!(
                                "Failed to create temporary simulation directory '{}': {error}",
                                path.display()
                            ),
                        ));
                    }
                }
            }
            Err(run_error(
                SimulationRunErrorKind::Io,
                "Failed to allocate a unique temporary simulation directory.".to_string(),
            ))
        }

        pub(super) fn path(&self) -> &Path {
            &self.path
        }

        fn retain(&mut self) {
            self.cleanup = false;
        }

        fn cleanup(&mut self) -> std::io::Result<()> {
            if self.cleanup && self.path.exists() {
                fs::remove_dir_all(&self.path)?;
                self.cleanup = false;
            }
            Ok(())
        }
    }

    impl Drop for RunDirectory {
        fn drop(&mut self) {
            let _ = self.cleanup();
        }
    }

    struct CapturedProcess {
        exit_code: Option<i32>,
        success: bool,
        timed_out: bool,
        cancelled: bool,
        stdout: String,
        stderr: String,
    }

    fn timeout_label(timeout_ms: u64) -> String {
        if timeout_ms >= 1_000 && timeout_ms.is_multiple_of(1_000) {
            format!("{} s", timeout_ms / 1_000)
        } else {
            format!("{timeout_ms} ms")
        }
    }

    fn execute_process(
        executable: &Path,
        args: &[&str],
        current_dir: Option<&Path>,
        timeout: Duration,
        cancellation: &CancellationToken,
    ) -> Result<CapturedProcess, SimulationRunError> {
        let mut command = Command::new(executable);
        command
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(runtime_root) = executable.parent().and_then(Path::parent) {
            let spice_library = runtime_root.join("share").join("ngspice");
            if spice_library.join("scripts").join("spinit").is_file() {
                command.env("SPICE_LIB_DIR", spice_library);
            }
        }
        if let Some(current_dir) = current_dir {
            command.current_dir(current_dir);
        }
        let mut child = spawn_process(&mut command).map_err(|error| {
            run_error(
                SimulationRunErrorKind::Launch,
                format!(
                    "Failed to execute ngspice at '{}': {error}",
                    executable.display()
                ),
            )
        })?;

        let stdout = child
            .stdout
            .take()
            .expect("piped simulator stdout must be available");
        let stderr = child
            .stderr
            .take()
            .expect("piped simulator stderr must be available");
        let stdout_reader = thread::spawn(move || read_stream(stdout));
        let stderr_reader = thread::spawn(move || read_stream(stderr));

        let started = Instant::now();
        let mut timed_out = false;
        let mut cancelled = false;
        let exit_status = loop {
            if let Some(status) = child.try_wait().map_err(|error| {
                run_error(
                    SimulationRunErrorKind::Io,
                    format!("Failed while waiting for ngspice: {error}"),
                )
            })? {
                break status;
            }
            if cancellation.is_cancelled() {
                cancelled = true;
                let _ = child.kill();
                break child.wait().map_err(|error| {
                    run_error(
                        SimulationRunErrorKind::Io,
                        format!("Failed to reap cancelled ngspice process: {error}"),
                    )
                })?;
            }
            if started.elapsed() >= timeout {
                timed_out = true;
                let _ = child.kill();
                break child.wait().map_err(|error| {
                    run_error(
                        SimulationRunErrorKind::Io,
                        format!("Failed to reap timed-out ngspice process: {error}"),
                    )
                })?;
            }
            thread::sleep(Duration::from_millis(10));
        };

        let stdout = stdout_reader.join().map_err(|_| {
            run_error(
                SimulationRunErrorKind::Io,
                "Ngspice stdout reader panicked.",
            )
        })??;
        let stderr = stderr_reader.join().map_err(|_| {
            run_error(
                SimulationRunErrorKind::Io,
                "Ngspice stderr reader panicked.",
            )
        })??;

        Ok(CapturedProcess {
            exit_code: exit_status.code(),
            success: exit_status.success() && !timed_out && !cancelled,
            timed_out,
            cancelled,
            stdout: String::from_utf8_lossy(&stdout).into_owned(),
            stderr: String::from_utf8_lossy(&stderr).into_owned(),
        })
    }

    #[cfg(unix)]
    fn spawn_process(command: &mut Command) -> std::io::Result<std::process::Child> {
        for attempt in 0..=7 {
            match command.spawn() {
                Ok(child) => return Ok(child),
                Err(error) if error.raw_os_error() == Some(26) && attempt < 7 => {
                    // Linux can briefly return ETXTBSY when an executable script has just
                    // been created or replaced (notably on overlay filesystems used by CI).
                    // Retry only that transient kernel error; every other launch failure
                    // retains the fail-fast KES-S001 behavior.
                    thread::sleep(Duration::from_millis(10));
                }
                Err(error) => return Err(error),
            }
        }
        unreachable!("bounded process launch loop always returns")
    }

    #[cfg(not(unix))]
    fn spawn_process(command: &mut Command) -> std::io::Result<std::process::Child> {
        command.spawn()
    }

    fn read_stream(mut stream: impl Read) -> Result<Vec<u8>, SimulationRunError> {
        let mut bytes = Vec::new();
        stream.read_to_end(&mut bytes).map_err(|error| {
            run_error(
                SimulationRunErrorKind::Io,
                format!("Failed to read ngspice output: {error}"),
            )
        })?;
        Ok(bytes)
    }

    #[cfg(unix)]
    pub(super) const UNIX_NGSPICE_FALLBACK_PATHS: &[&str] = &[
        "/opt/homebrew/bin/ngspice",
        "/usr/local/bin/ngspice",
        "/opt/local/bin/ngspice",
    ];

    fn discover_ngspice_path() -> PathBuf {
        if let Some(configured_path) = env::var_os("KESSETSU_NGSPICE")
            && !configured_path.is_empty()
        {
            let configured_path = PathBuf::from(configured_path);
            return canonical_executable(&configured_path)
                .or_else(|| {
                    (configured_path.components().count() == 1)
                        .then(|| configured_path.to_str())
                        .flatten()
                        .and_then(executable_on_path)
                })
                .unwrap_or(configured_path);
        }

        let binary_name = if cfg!(windows) {
            "ngspice_con.exe"
        } else {
            "ngspice"
        };
        let mut candidates = vec![
            PathBuf::from("tools/ngspice/bin").join(binary_name),
            PathBuf::from("core/tools/ngspice/bin").join(binary_name),
            PathBuf::from("../core/tools/ngspice/bin").join(binary_name),
        ];
        if let Ok(executable) = env::current_exe()
            && let Some(parent) = executable.parent()
        {
            candidates.push(parent.join("tools/ngspice/bin").join(binary_name));
            for ancestor in parent.ancestors().take(5) {
                candidates.push(ancestor.join("core/tools/ngspice/bin").join(binary_name));
            }
        }
        let fallbacks: Vec<PathBuf> = {
            #[cfg(unix)]
            {
                UNIX_NGSPICE_FALLBACK_PATHS
                    .iter()
                    .map(PathBuf::from)
                    .collect()
            }
            #[cfg(not(unix))]
            {
                Vec::new()
            }
        };
        resolve_ngspice_path(
            &candidates,
            env::var_os("PATH").as_deref(),
            &fallbacks,
            binary_name,
        )
    }

    pub(super) fn resolve_ngspice_path(
        packaged: &[PathBuf],
        path_env: Option<&std::ffi::OsStr>,
        fallbacks: &[PathBuf],
        binary_name: &str,
    ) -> PathBuf {
        packaged
            .iter()
            .find_map(|candidate| canonical_executable(candidate))
            .or_else(|| executable_on_path_env(path_env, binary_name))
            .or_else(|| {
                fallbacks
                    .iter()
                    .find_map(|candidate| canonical_executable(candidate))
            })
            .unwrap_or_else(|| PathBuf::from(binary_name))
    }

    fn is_executable(candidate: &Path) -> bool {
        if !candidate.is_file() {
            return false;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::metadata(candidate)
                .map(|meta| meta.permissions().mode() & 0o111 != 0)
                .unwrap_or(false)
        }
        #[cfg(not(unix))]
        {
            true
        }
    }

    fn canonical_executable(candidate: &Path) -> Option<PathBuf> {
        is_executable(candidate)
            .then(|| fs::canonicalize(candidate).unwrap_or_else(|_| candidate.to_path_buf()))
    }

    fn executable_on_path(binary_name: &str) -> Option<PathBuf> {
        executable_on_path_env(env::var_os("PATH").as_deref(), binary_name)
    }

    fn executable_on_path_env(
        path_env: Option<&std::ffi::OsStr>,
        binary_name: &str,
    ) -> Option<PathBuf> {
        path_env.and_then(|path| {
            env::split_paths(path)
                .map(|directory| directory.join(binary_name))
                .find_map(|candidate| canonical_executable(&candidate))
        })
    }

    fn cancelled_before_launch(request: &SimulationRequest, executable: &Path) -> SimulationResult {
        SimulationResult {
            schema_version: SIMULATION_SCHEMA_VERSION.to_string(),
            status: SimulationStatus::Cancelled,
            analyses: request.analyses.clone(),
            simulator: SimulatorInfo {
                executable: executable.to_string_lossy().into_owned(),
                version: "not_probed".to_string(),
            },
            process: SimulatorProcessStatus {
                exit_code: None,
                success: false,
            },
            measurements: BTreeMap::new(),
            datasets: Vec::new(),
            diagnostics: Vec::new(),
            warnings: Vec::new(),
            errors: Vec::new(),
            raw_log: SimulatorLog {
                stdout: String::new(),
                stderr: String::new(),
            },
            artifacts: Vec::new(),
        }
    }

    fn display_exit_code(code: Option<i32>) -> String {
        code.map_or_else(|| "terminated".to_string(), |code| code.to_string())
    }

    fn run_error(kind: SimulationRunErrorKind, message: impl Into<String>) -> SimulationRunError {
        SimulationRunError {
            kind,
            message: message.into(),
        }
    }

    pub use self::NgspiceRunner as NativeNgspiceRunner;
}

#[cfg(not(target_arch = "wasm32"))]
pub use native::NativeNgspiceRunner as NgspiceRunner;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_and_result_domain_is_versioned_and_serializable() {
        let request = SimulationRequest::new("* test\n.end\n", vec![Analysis::OperatingPoint]);
        let value = serde_json::to_value(&request).expect("request should serialize");
        assert_eq!(value["schema_version"], SIMULATION_SCHEMA_VERSION);
        assert_eq!(value["analyses"][0]["kind"], "operating_point");
        assert_eq!(value["artifact_policy"], "cleanup_always");
    }

    #[test]
    fn cancellation_token_is_shared_between_runner_and_caller() {
        let caller = CancellationToken::new();
        let runner = caller.clone();
        assert!(!runner.is_cancelled());
        caller.cancel();
        assert!(runner.is_cancelled());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn run_directories_are_unique_and_cleaned_by_default() {
        use super::native::RunDirectory;

        let first = RunDirectory::create().expect("first run directory should be created");
        let second = RunDirectory::create().expect("second run directory should be created");
        let first_path = first.path().to_path_buf();
        let second_path = second.path().to_path_buf();
        assert_ne!(first_path, second_path);
        assert!(first_path.is_dir());
        assert!(second_path.is_dir());
        drop(first);
        drop(second);
        assert!(!first_path.exists());
        assert!(!second_path.exists());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn ngspice_discovery_probes_packaged_then_path_then_fallbacks() {
        use super::native::{RunDirectory, resolve_ngspice_path};
        use std::ffi::OsString;
        use std::fs;
        use std::path::PathBuf;

        let dir = RunDirectory::create().expect("temp dir");
        let packaged_bin = dir.path().join("packaged").join("ngspice");
        let path_dir = dir.path().join("path_bin");
        let path_bin = path_dir.join("ngspice");
        let fallback_first = dir.path().join("homebrew").join("ngspice");
        let fallback_second = dir.path().join("local").join("ngspice");
        let missing = dir.path().join("missing").join("ngspice");

        let create_exec = |path: &PathBuf| {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "stub").unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mut perms = fs::metadata(path).unwrap().permissions();
                perms.set_mode(0o755);
                fs::set_permissions(path, perms).unwrap();
            }
        };

        create_exec(&fallback_second);
        let empty_path = OsString::new();
        // When packaged and PATH have no match, probes fallbacks in order.
        let found_second = resolve_ngspice_path(
            std::slice::from_ref(&missing),
            Some(&empty_path),
            &[fallback_first.clone(), fallback_second.clone()],
            "ngspice",
        );
        assert_eq!(
            found_second,
            fs::canonicalize(&fallback_second).unwrap_or_else(|_| fallback_second.clone())
        );

        // First matching fallback wins over later fallbacks.
        create_exec(&fallback_first);
        let found_first = resolve_ngspice_path(
            std::slice::from_ref(&missing),
            Some(&empty_path),
            &[fallback_first.clone(), fallback_second.clone()],
            "ngspice",
        );
        assert_eq!(
            found_first,
            fs::canonicalize(&fallback_first).unwrap_or_else(|_| fallback_first.clone())
        );

        // PATH takes precedence over fallbacks.
        create_exec(&path_bin);
        let path_env = std::env::join_paths([&path_dir]).unwrap();
        let found_path = resolve_ngspice_path(
            std::slice::from_ref(&missing),
            Some(&path_env),
            &[fallback_first.clone(), fallback_second.clone()],
            "ngspice",
        );
        assert_eq!(
            found_path,
            fs::canonicalize(&path_bin).unwrap_or_else(|_| path_bin.clone())
        );

        // Packaged candidate takes precedence over PATH and fallbacks.
        create_exec(&packaged_bin);
        let found_packaged = resolve_ngspice_path(
            std::slice::from_ref(&packaged_bin),
            Some(&path_env),
            &[fallback_first.clone(), fallback_second.clone()],
            "ngspice",
        );
        assert_eq!(
            found_packaged,
            fs::canonicalize(&packaged_bin).unwrap_or_else(|_| packaged_bin.clone())
        );

        // Nothing found falls back to bare binary name.
        let found_bare = resolve_ngspice_path(
            std::slice::from_ref(&missing),
            Some(&empty_path),
            std::slice::from_ref(&missing),
            "ngspice",
        );
        assert_eq!(found_bare, PathBuf::from("ngspice"));

        #[cfg(unix)]
        {
            assert_eq!(
                super::native::UNIX_NGSPICE_FALLBACK_PATHS,
                [
                    "/opt/homebrew/bin/ngspice",
                    "/usr/local/bin/ngspice",
                    "/opt/local/bin/ngspice",
                ]
            );
            // Non-executable file on Unix must be skipped.
            let non_exec = dir.path().join("non_exec").join("ngspice");
            fs::create_dir_all(non_exec.parent().unwrap()).unwrap();
            fs::write(&non_exec, "not executable").unwrap();
            let skipped = resolve_ngspice_path(
                std::slice::from_ref(&non_exec),
                Some(&empty_path),
                std::slice::from_ref(&fallback_first),
                "ngspice",
            );
            assert_eq!(
                skipped,
                fs::canonicalize(&fallback_first).unwrap_or_else(|_| fallback_first.clone())
            );
        }
    }
}
