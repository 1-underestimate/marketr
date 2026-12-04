// Partly ported from Flect (https://github.com/Ko7ayuki/Flect), Apache
// License 2.0, Copyright 2026 Konayukiw, tag flect-1.2 (commit 9caf61b):
// the order of tries and keeping the smallest (src/App/Video/Compress/
// Pipeline.cs), the encode on the CPU when the GPU fails (src/App/Video/
// Ffmpeg.cs `RunEncodeAsync`), ffmpeg below normal priority, the encoder
// list and the hardware test encode (src/App/Video/Encoder.cs `Probe`,
// Hardware.cs `CanEncode`), and encoding in a scratch folder next to the
// output, locked while in use, abandoned ones swept after an hour
// (src/App/Files/TempDir.cs). Rewritten in Rust and changed: no
// thread-count ladder, the hardware result kept for the session instead of
// in a file, and the result moved in without ever replacing a file. See
// THIRD_PARTY_NOTICES.md.

//! Runs the user's own ffprobe and ffmpeg for Convert / Compress.
//!
//! Each run is a child process of the app, given its arguments as a list
//! (never through a shell), no console window and a priority below normal,
//! and tied to the app (`crate::tied_child`): killed with it, however the
//! app ends.
//! What to run is decided in `crate::convert` and `crate::convert_size`;
//! this module runs each try in a scratch folder of the job's own inside
//! `exports/`, reports how far it is, and moves the try to keep into
//! `exports/` under a free name. A stopped or failed job leaves nothing: its
//! scratch folder goes. Nothing is downloaded or installed, and the source
//! is only read.

use std::collections::{HashSet, VecDeque};
use std::io::{BufRead as _, BufReader, Read as _};
use std::path::{Path, PathBuf};
use std::process::{ChildStderr, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use app_core::{FsError, RelPath, Workspace};

use crate::convert::{self, EXPORTS_DIR, Ending, Format, Plan, Probe, ProgressReader};
use crate::convert_encoder::{self, Encoder, Hardware};
use crate::developer;
use crate::tied_child::TiedChild;

/// Lines of ffmpeg's own messages kept, to show when a job fails.
const TAIL_LINES: usize = 6;
/// Longest the encoder list may take (Flect's 8 s).
const LIST_TIMEOUT: Duration = Duration::from_secs(8);
/// Longest a hardware test encode may take (Flect's 15 s).
const TEST_TIMEOUT: Duration = Duration::from_secs(15);
/// Start of a scratch folder's name in `exports/`.
const SCRATCH_PREFIX: &str = ".convert-";
/// The file a running job holds open in its scratch folder.
const LOCK_NAME: &str = ".lock";
/// A scratch folder older than this and not locked was left by a job that
/// never finished (the app was killed): swept (Flect's `AbandonedAfter`).
const ABANDONED_AFTER: Duration = Duration::from_secs(60 * 60);

/// What the app found of ffmpeg on this machine, looked up once off the UI
/// thread and kept for the session.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tools {
    pub ffmpeg: Option<PathBuf>,
    pub ffprobe: Option<PathBuf>,
    /// The encoders this ffmpeg has.
    pub encoders: HashSet<String>,
    /// The GPUs whose test encode passed.
    pub hardware: Vec<Hardware>,
}

impl Tools {
    /// Both are there.
    pub fn ready(&self) -> bool {
        self.ffmpeg.is_some() && self.ffprobe.is_some()
    }
}

/// `program` on this process's `PATH`, the way Developer tools are looked
/// up, but only as an `.exe` on Windows: a `.bat` or `.cmd` of that name
/// would run through cmd.exe, a shell. Nothing is started.
fn find_program(program: &str) -> Option<PathBuf> {
    find_program_in(program, &std::env::var_os("PATH").unwrap_or_default())
}

/// `find_program` in the folders of `path` (a `PATH` value).
fn find_program_in(program: &str, path: &std::ffi::OsStr) -> Option<PathBuf> {
    let extension = if cfg!(windows) { ".exe" } else { "" };
    developer::find_in(program, path, &[extension.to_string()])
}

/// Looks ffmpeg and ffprobe up on the `PATH`, then asks ffmpeg for its
/// encoders and test-encodes on each GPU it lists. Blocks for up to a few
/// seconds: call it off the UI thread.
pub fn find_tools() -> Tools {
    let mut tools = Tools {
        ffmpeg: find_program("ffmpeg"),
        ffprobe: find_program("ffprobe"),
        ..Tools::default()
    };
    if let Some(ffmpeg) = tools.ffmpeg.clone() {
        let mut list = command(&ffmpeg);
        list.args(convert_encoder::LIST_ARGS);
        if let Some((true, text)) = run_briefly(&mut list, LIST_TIMEOUT) {
            tools.encoders = convert_encoder::parse_encoders(&text);
        }
        for hardware in convert_encoder::hardware_listed(&tools.encoders) {
            let mut test = command(&ffmpeg);
            test.args(convert_encoder::hardware_test_args(hardware));
            if run_briefly(&mut test, TEST_TIMEOUT).is_some_and(|(ok, _)| ok) {
                tools.hardware.push(hardware);
            }
        }
    }
    tools
}

/// `program`, started without a shell, without a console window, below
/// normal priority (Flect runs ffmpeg so) and with nothing to read from.
fn command(program: &Path) -> Command {
    let mut command = Command::new(program);
    command.stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        /// `CREATE_NO_WINDOW`: no console flashes up for the run.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        /// `BELOW_NORMAL_PRIORITY_CLASS`: the app stays quick while it runs.
        const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;
        command.creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS);
    }
    command
}

/// Runs a short command to its end: whether it succeeded and what it
/// printed. Stopped after `timeout`, and `None`, as is a failure to start.
fn run_briefly(command: &mut Command, timeout: Duration) -> Option<(bool, String)> {
    let mut child = TiedChild::spawn(command.stdout(Stdio::piped()).stderr(Stdio::null())).ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stdout.read_to_string(&mut text);
        text
    });
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    Some((status.success(), reader.join().unwrap_or_default()))
}

/// A path as ffmpeg takes it: the plain form of a Windows path, as text.
fn path_text(path: &Path) -> Result<String, String> {
    let plain = app_core::plain_path(path);
    plain
        .to_str()
        .map(str::to_string)
        .ok_or_else(|| format!("{} is not a Unicode path.", path.display()))
}

/// What ffprobe says about `file`. Waits for it: call it off the UI thread.
pub fn probe(ffprobe: &Path, file: &Path) -> Result<Probe, String> {
    let input = path_text(file)?;
    let mut reading = command(ffprobe);
    reading
        .args(convert::ffprobe_args(&input))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let output = TiedChild::spawn(&mut reading)
        .and_then(TiedChild::wait_with_output)
        .map_err(|error| format!("ffprobe did not start: {error}"))?;
    if !output.status.success() {
        let text = String::from_utf8_lossy(&output.stderr);
        let last = text.lines().map(str::trim).rfind(|line| !line.is_empty());
        return Err(last.unwrap_or("ffprobe could not read it.").to_string());
    }
    let mut probe = convert::parse_probe(&String::from_utf8_lossy(&output.stdout))?;
    // ffprobe 8.1 gives no size for some pictures (a JPEG with a % in its
    // name): the file's own size, then.
    if probe.bytes.is_none() {
        probe.bytes = std::fs::metadata(file).ok().map(|meta| meta.len());
    }
    Ok(probe)
}

/// One job, as the runner needs it.
#[derive(Clone, Debug)]
pub struct Spec {
    pub ffmpeg: PathBuf,
    pub source: PathBuf,
    /// The source's file name, which the output's name starts from.
    pub name: String,
    pub suffix: &'static str,
    pub plan: Plan,
    /// The open folder: the output goes to its `exports/`.
    pub folder: PathBuf,
    /// Tells this job's scratch folder from another's.
    pub id: u64,
    /// Makes the picture of an MP4.
    pub encoder: Encoder,
    /// What this ffmpeg has, for the CPU fallback.
    pub encoders: HashSet<String>,
}

/// What a running job reports, in order.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// A try starts: what it does.
    Step(String),
    /// How far the try is, 0 to 1, when the length is known.
    Progress(Option<f32>),
    /// The GPU's encode failed; the try runs again on the CPU, and the GPU
    /// is not to be used again this session (Flect's `DisableHardware`).
    HardwareFailed(Hardware),
    Finished(Finish),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Finish {
    Done { output: PathBuf, bytes: u64 },
    /// With ffmpeg's last lines, or what kept it from running.
    Failed(Vec<String>),
    Cancelled,
}

/// Shared between a job's thread and the shell: the switch that cancels
/// it, its running ffmpeg, and the scratch folder to remove if it stops.
#[derive(Debug, Default)]
pub struct Control {
    cancelled: AtomicBool,
    child: Mutex<Option<TiedChild>>,
    /// The scratch folder, and its lock held open while the job runs.
    scratch: Mutex<Option<(PathBuf, Option<std::fs::File>)>>,
}

/// The lock, even after a thread panicked while holding it.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Control {
    /// Cancels the job: its running ffmpeg is stopped and no other starts.
    /// The job's thread then removes its scratch folder and says
    /// `Cancelled`.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        if let Some(child) = lock(&self.child).as_mut() {
            let _ = child.kill();
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    /// Cancels the job and removes its scratch folder before returning: for
    /// when the app closes, which does not wait for the job's thread.
    pub fn stop(&self) {
        self.cancel();
        if let Some(mut child) = lock(&self.child).take() {
            let _ = child.wait();
        }
        self.clean_up();
    }

    /// Starts `command` with its output piped, unless the job is cancelled
    /// (`None`). Under the same lock as `cancel`, so a cancel either comes
    /// first or finds the child to stop.
    fn start(&self, command: &mut Command) -> Result<Option<(ChildStdout, ChildStderr)>, String> {
        let mut slot = lock(&self.child);
        if self.is_cancelled() {
            return Ok(None);
        }
        let mut child = TiedChild::spawn(command.stdout(Stdio::piped()).stderr(Stdio::piped()))
            .map_err(|error| format!("ffmpeg did not start: {error}"))?;
        match (child.stdout.take(), child.stderr.take()) {
            (Some(stdout), Some(stderr)) => {
                *slot = Some(child);
                Ok(Some((stdout, stderr)))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                Err("ffmpeg's output could not be read.".to_string())
            }
        }
    }

    /// Waits for the running ffmpeg, once its output has closed. `None`
    /// when `stop` already took it.
    fn wait(&self) -> Option<ExitStatus> {
        let child = lock(&self.child).take();
        child.and_then(|mut child| child.wait().ok())
    }

    /// Keeps `scratch` to remove, and locks it (Flect's `TempDir`): a file
    /// held open that no one else may open, gone with the handle, so a
    /// sweep never takes a folder in use.
    fn mark_scratch(&self, scratch: &Path) {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt as _;
            /// `FILE_FLAG_DELETE_ON_CLOSE`.
            const DELETE_ON_CLOSE: u32 = 0x0400_0000;
            options.share_mode(0).custom_flags(DELETE_ON_CLOSE);
        }
        let held = options.open(scratch.join(LOCK_NAME)).ok();
        *lock(&self.scratch) = Some((scratch.to_path_buf(), held));
    }

    /// Removes the scratch folder, with every try in it. It is the job's
    /// own: made new for it.
    fn clean_up(&self) {
        if let Some((scratch, held)) = lock(&self.scratch).take() {
            drop(held);
            let _ = std::fs::remove_dir_all(scratch);
        }
    }
}

/// Runs `spec` to the end, telling `send` how it goes, the last event
/// being `Finished`. Blocks: run it on a thread of its own.
pub fn run(spec: &Spec, control: &Control, send: &dyn Fn(Event)) {
    let finish = run_tries(spec, control, send);
    control.clean_up();
    send(Event::Finished(finish));
}

/// How one run of ffmpeg went.
enum Ran {
    /// It made this many bytes.
    Made(u64),
    /// With ffmpeg's last lines.
    Failed(Vec<String>),
    Cancelled,
}

fn run_tries(spec: &Spec, control: &Control, send: &dyn Fn(Event)) -> Finish {
    if control.is_cancelled() {
        return Finish::Cancelled;
    }
    let workspace = match Workspace::open(&spec.folder) {
        Ok(workspace) => workspace,
        Err(error) => return Finish::Failed(vec![error.to_string()]),
    };
    sweep_abandoned(&workspace, ABANDONED_AFTER);
    let scratch = match make_scratch(&workspace, spec.id) {
        Ok(scratch) => scratch,
        Err(error) => return Finish::Failed(vec![error]),
    };
    let scratch_abs = match workspace.resolve(scratch.as_str()) {
        Ok(path) => app_core::plain_path(&path),
        Err(error) => return Finish::Failed(vec![error.to_string()]),
    };
    control.mark_scratch(&scratch_abs);
    let input = match path_text(&spec.source) {
        Ok(input) => input,
        Err(error) => return Finish::Failed(vec![error]),
    };

    let extension = spec.plan.format.extension();
    let mut search = spec.plan.search();
    let mut encoder = spec.encoder.clone();
    let mut files = Vec::new();
    while let Some(attempt) = search.next() {
        let file = format!("~try-{}.{extension}", files.len() + 1);
        let path = scratch_abs.join(&file);
        files.push(file);
        let made = loop {
            let step = if attempt.encodes_video() {
                format!("{} · {}", attempt.label(), encoder.name)
            } else {
                attempt.label()
            };
            send(Event::Step(step));
            let output = match path_text(&path) {
                Ok(output) => output,
                Err(error) => return Finish::Failed(vec![error]),
            };
            let args = convert::attempt_args(&spec.plan, attempt, &encoder, &input, &output);
            let duration = matches!(spec.plan.format, Format::Mp4 | Format::Gif | Format::Mp3)
                .then_some(spec.plan.duration)
                .flatten();
            match run_once(&spec.ffmpeg, &args, &path, duration, control, send) {
                Ran::Made(bytes) => break Some(bytes),
                Ran::Cancelled => return Finish::Cancelled,
                Ran::Failed(lines) => {
                    let _ = std::fs::remove_file(&path);
                    // A GPU that fails: the same try on the CPU.
                    if attempt.encodes_video()
                        && let Some(hardware) = encoder.hardware
                        && let Some(fallback) = convert_encoder::cpu_fallback(&encoder, &spec.encoders)
                    {
                        send(Event::HardwareFailed(hardware));
                        encoder = fallback;
                        continue;
                    }
                    // A copy that fails only means the next way is tried.
                    if attempt.is_stage() {
                        break None;
                    }
                    return Finish::Failed(lines);
                }
            }
        };
        search.record(made);
    }
    let Some(found) = search.found() else {
        return Finish::Failed(vec!["No try made a file.".to_string()]);
    };
    match deliver(&workspace, &scratch, &files[found.index], spec) {
        Ok(output) => Finish::Done { output, bytes: found.bytes },
        Err(error) => Finish::Failed(vec![error]),
    }
}

/// Runs ffmpeg once into `path`, reporting its progress.
fn run_once(
    ffmpeg: &Path,
    args: &[String],
    path: &Path,
    duration: Option<f64>,
    control: &Control,
    send: &dyn Fn(Event),
) -> Ran {
    let mut command = command(ffmpeg);
    command.args(args);
    let (stdout, stderr) = match control.start(&mut command) {
        Ok(Some(pipes)) => pipes,
        Ok(None) => return Ran::Cancelled,
        Err(error) => return Ran::Failed(vec![error]),
    };
    let tail = std::thread::spawn(move || read_tail(stderr));
    let mut reader = ProgressReader::default();
    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
        if let Some(seconds) = reader.line(&line) {
            send(Event::Progress(convert::run_fraction(seconds, duration)));
        }
    }
    let status = control.wait();
    let tail = tail.join().unwrap_or_default();
    if control.is_cancelled() {
        return Ran::Cancelled;
    }
    let exit_ok = status.is_some_and(|status| status.success());
    let bytes = std::fs::metadata(path).ok().map(|meta| meta.len());
    match convert::ending(exit_ok, &tail, bytes) {
        Ending::Done(bytes) => Ran::Made(bytes),
        Ending::Failed(lines) => Ran::Failed(lines),
    }
}

/// The last lines ffmpeg wrote to its error output.
fn read_tail(stderr: ChildStderr) -> Vec<String> {
    let mut reader = BufReader::new(stderr);
    let mut tail = VecDeque::with_capacity(TAIL_LINES);
    let mut line = Vec::new();
    while reader.read_until(b'\n', &mut line).is_ok_and(|read| read > 0) {
        let text = String::from_utf8_lossy(&line).trim().to_string();
        line.clear();
        if text.is_empty() {
            continue;
        }
        if tail.len() == TAIL_LINES {
            tail.pop_front();
        }
        tail.push_back(text);
    }
    tail.into()
}

/// A new folder of the job's own inside `exports/` of the open folder (made
/// where missing): next to the output, so the try kept is moved in, never
/// copied across drives. Never one that was there: only what the job made
/// is removed. Confined to the open folder (`Workspace`).
fn make_scratch(workspace: &Workspace, id: u64) -> Result<RelPath, String> {
    let exports = RelPath::new(EXPORTS_DIR).map_err(|error| error.to_string())?;
    workspace
        .create_dir_all(&exports)
        .map_err(|error| format!("Could not make the {EXPORTS_DIR} folder: {error}"))?;
    if !workspace.resolve(EXPORTS_DIR).is_ok_and(|path| path.is_dir()) {
        return Err(format!("{EXPORTS_DIR} in the open folder is not a folder."));
    }
    let process = std::process::id();
    for n in 0..100 {
        match workspace.create_dir(EXPORTS_DIR, &format!("{SCRATCH_PREFIX}{process}-{id}-{n}")) {
            Ok(rel) => return Ok(rel),
            Err(FsError::AlreadyExists(_)) => continue,
            Err(error) => return Err(format!("Could not make a scratch folder: {error}")),
        }
    }
    Err("Could not make a scratch folder.".to_string())
}

/// Removes the scratch folders in `exports/` that a killed app left: older
/// than `after`, not locked by a running job, and holding nothing but a
/// lock and tries, so nothing else is ever removed (Flect's
/// `TempDir.SweepAbandoned`).
fn sweep_abandoned(workspace: &Workspace, after: Duration) {
    let Ok(entries) = workspace.list_dir(EXPORTS_DIR) else {
        return;
    };
    for entry in entries {
        if !entry.name.starts_with(SCRATCH_PREFIX) {
            continue;
        }
        let Ok(dir) = workspace.resolve(entry.path.as_str()) else {
            continue;
        };
        let old = std::fs::metadata(&dir)
            .and_then(|meta| meta.modified())
            .is_ok_and(|modified| modified.elapsed().is_ok_and(|age| age >= after));
        let only_ours = std::fs::read_dir(&dir).is_ok_and(|inside| {
            inside.filter_map(Result::ok).all(|item| {
                let name = item.file_name();
                let name = name.to_string_lossy();
                item.file_type().is_ok_and(|kind| kind.is_file()) && (name == LOCK_NAME || name.starts_with("~try-"))
            })
        });
        if !old || !only_ours {
            continue;
        }
        // A lock that cannot be removed is held: the folder is in use.
        let lock = dir.join(LOCK_NAME);
        if lock.exists() && std::fs::remove_file(&lock).is_err() {
            continue;
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Moves the try `file` of `scratch` into `exports/` under the first free
/// name for the job: renamed inside the scratch folder, then moved, both
/// without ever replacing a file. A name taken meanwhile means the next.
fn deliver(workspace: &Workspace, scratch: &RelPath, file: &str, spec: &Spec) -> Result<PathBuf, String> {
    let format = spec.plan.format;
    let mut current = file.to_string();
    for _ in 0..10 {
        let taken = |name: &str| {
            workspace
                .resolve(format!("{EXPORTS_DIR}/{name}"))
                .map_or(true, |path| path.symlink_metadata().is_ok())
        };
        let name = convert::free_output_name(&spec.name, spec.suffix, format, taken)
            .ok_or_else(|| format!("No free name for {} in {EXPORTS_DIR}.", spec.name))?;
        let renamed = workspace
            .rename(format!("{}/{current}", scratch.as_str()), &name)
            .map_err(|error| error.to_string())?;
        current = name;
        match workspace.move_to(renamed.as_str(), EXPORTS_DIR) {
            Ok(moved) => {
                let path = workspace.resolve(moved.as_str()).map_err(|error| error.to_string())?;
                return Ok(app_core::plain_path(&path));
            }
            Err(FsError::AlreadyExists(_)) => continue,
            Err(error) => return Err(error.to_string()),
        }
    }
    Err(format!("No free name for {} in {EXPORTS_DIR}.", spec.name))
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::fs;

    use super::*;
    use crate::convert::{Audio, Custom, PresetId, Target, Video, preset};

    fn discord_plan() -> Plan {
        let probe = Probe {
            duration: Some(40.),
            bytes: Some(50_000_000),
            video: Some(Video {
                width: 1920,
                height: 1080,
                codec: "hevc".into(),
                kbps: None,
                fps: Some(30.),
            }),
            audio: Some(Audio {
                codec: "aac".into(),
                kbps: None,
                channels: 2,
            }),
            sound_tracks: 1,
            subtitle_tracks: 0,
            container: "matroska".into(),
            still: false,
        };
        let target = Target::new(preset(PresetId::Discord), &Custom::default());
        convert::plan(&probe, &target).unwrap()
    }

    fn spec(folder: &Path, id: u64) -> Spec {
        Spec {
            // Not a program: nothing is ever run by these tests.
            ffmpeg: folder.join("no-ffmpeg-here.exe"),
            source: folder.join("clip.mp4"),
            name: "clip.mp4".into(),
            suffix: "discord",
            plan: discord_plan(),
            folder: folder.to_path_buf(),
            id,
            encoder: Encoder {
                name: "libx264".into(),
                hardware: None,
            },
            encoders: HashSet::new(),
        }
    }

    #[test]
    fn a_job_that_cannot_start_leaves_nothing_behind() {
        let dir = tempfile::tempdir().unwrap();
        let events = RefCell::new(Vec::new());
        run(&spec(dir.path(), 1), &Control::default(), &|event| events.borrow_mut().push(event));
        let events = events.into_inner();
        assert_eq!(events.first(), Some(&Event::Step("Encoding at 1701 kbps · libx264".into())));
        let Some(Event::Finished(Finish::Failed(lines))) = events.last() else { panic!("{events:?}") };
        assert!(lines[0].starts_with("ffmpeg did not start"), "{lines:?}");
        // exports/ is made, and left empty: the scratch folder went.
        assert_eq!(fs::read_dir(dir.path().join("exports")).unwrap().count(), 0);
    }

    #[test]
    fn a_failed_gpu_encode_is_run_again_on_the_cpu() {
        let dir = tempfile::tempdir().unwrap();
        let mut spec = spec(dir.path(), 2);
        spec.encoder = Encoder {
            name: "h264_nvenc".into(),
            hardware: Some(Hardware::Nvenc),
        };
        spec.encoders = ["libx264", "h264_nvenc"].map(String::from).into();
        let events = RefCell::new(Vec::new());
        run(&spec, &Control::default(), &|event| events.borrow_mut().push(event));
        let events = events.into_inner();
        assert_eq!(
            events[..3],
            [
                Event::Step("Encoding at 1701 kbps · h264_nvenc".into()),
                Event::HardwareFailed(Hardware::Nvenc),
                Event::Step("Encoding at 1701 kbps · libx264".into()),
            ]
        );
        assert!(matches!(events.last(), Some(Event::Finished(Finish::Failed(_)))));
    }

    #[test]
    fn a_job_cancelled_before_it_starts_touches_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let control = Control::default();
        control.cancel();
        let events = RefCell::new(Vec::new());
        run(&spec(dir.path(), 3), &control, &|event| events.borrow_mut().push(event));
        assert_eq!(events.into_inner(), [Event::Finished(Finish::Cancelled)]);
        assert!(!dir.path().join("exports").exists());
    }

    #[test]
    fn scratch_folders_are_new_inside_exports() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = Workspace::open(dir.path()).unwrap();
        let (a, b) = (make_scratch(&workspace, 4).unwrap(), make_scratch(&workspace, 4).unwrap());
        assert_ne!(a, b);
        assert!(a.as_str().starts_with("exports/.convert-"), "{}", a.as_str());
        // An `exports` that is a file is not written into.
        let other = tempfile::tempdir().unwrap();
        fs::write(other.path().join("exports"), b"a file").unwrap();
        let workspace = Workspace::open(other.path()).unwrap();
        assert!(make_scratch(&workspace, 5).is_err());
        assert_eq!(fs::read(other.path().join("exports")).unwrap(), b"a file");
    }

    #[test]
    fn the_try_kept_is_moved_in_under_a_free_name_and_nothing_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = Workspace::open(dir.path()).unwrap();
        let scratch = make_scratch(&workspace, 6).unwrap();
        let scratch_abs = workspace.resolve(scratch.as_str()).unwrap();
        fs::write(scratch_abs.join("~try-2.mp4"), b"kept").unwrap();
        // Taken, in another letter case: the next number; the file there
        // stays as it was.
        fs::write(dir.path().join("exports/Clip Discord.mp4"), b"mine").unwrap();
        let output = deliver(&workspace, &scratch, "~try-2.mp4", &spec(dir.path(), 6)).unwrap();
        assert!(output.ends_with("exports/clip discord 2.mp4"), "{}", output.display());
        assert!(!output.to_string_lossy().starts_with(r"\\?\"), "a plain path");
        assert_eq!(fs::read(&output).unwrap(), b"kept");
        assert_eq!(fs::read(dir.path().join("exports/Clip Discord.mp4")).unwrap(), b"mine");
    }

    #[test]
    fn only_abandoned_scratch_folders_of_tries_are_swept() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = Workspace::open(dir.path()).unwrap();
        let exports = dir.path().join("exports");
        let left = make_scratch(&workspace, 7).unwrap();
        let left = workspace.resolve(left.as_str()).unwrap();
        fs::write(left.join("~try-1.mp4"), b"half").unwrap();
        // A folder of the user's that happens to match, with a file of theirs.
        fs::create_dir_all(exports.join(".convert-mine")).unwrap();
        fs::write(exports.join(".convert-mine/notes.txt"), b"mine").unwrap();
        // A running job's folder, locked.
        let running = make_scratch(&workspace, 8).unwrap();
        let running = workspace.resolve(running.as_str()).unwrap();
        let control = Control::default();
        control.mark_scratch(&running);
        fs::write(running.join("~try-1.mp4"), b"busy").unwrap();

        // Not old yet: nothing goes.
        sweep_abandoned(&workspace, Duration::from_secs(3600));
        assert!(left.exists());
        sweep_abandoned(&workspace, Duration::ZERO);
        assert!(!left.exists(), "abandoned tries are swept");
        assert_eq!(fs::read(exports.join(".convert-mine/notes.txt")).unwrap(), b"mine");
        if cfg!(windows) {
            assert!(running.join("~try-1.mp4").exists(), "a locked folder stays");
        }
        control.stop();
        assert!(!running.exists());
    }

    #[test]
    fn a_stopped_job_loses_its_scratch_folder() {
        let dir = tempfile::tempdir().unwrap();
        let scratch = dir.path().join(".convert-x");
        fs::create_dir(&scratch).unwrap();
        fs::write(scratch.join("~try-1.mp4"), b"half").unwrap();
        let control = Control::default();
        control.mark_scratch(&scratch);
        control.stop();
        assert!(control.is_cancelled());
        assert!(!scratch.exists());
    }

    #[test]
    #[cfg(windows)]
    fn ffmpeg_is_only_ever_an_exe() {
        // A batch file of the name, earlier on the PATH, would run through
        // cmd.exe: it is passed over for the program itself.
        let dir = tempfile::tempdir().unwrap();
        let (first, second) = (dir.path().join("a"), dir.path().join("b"));
        fs::create_dir_all(&first).unwrap();
        fs::create_dir_all(&second).unwrap();
        fs::write(first.join("ffmpeg.cmd"), b"@echo off").unwrap();
        fs::write(first.join("ffmpeg.bat"), b"@echo off").unwrap();
        let path = std::env::join_paths([&first, &second]).unwrap();
        assert_eq!(find_program_in("ffmpeg", &path), None);
        fs::write(second.join("ffmpeg.exe"), b"").unwrap();
        assert_eq!(find_program_in("ffmpeg", &path), Some(second.join("ffmpeg.exe")));
    }

    #[test]
    fn tools_without_ffmpeg_list_nothing() {
        let tools = Tools::default();
        assert!(!tools.ready() && tools.encoders.is_empty() && tools.hardware.is_empty());
        // A short command that cannot start gives no answer.
        let dir = tempfile::tempdir().unwrap();
        let mut missing = command(&dir.path().join("no-program-here.exe"));
        assert_eq!(run_briefly(&mut missing, Duration::from_secs(1)), None);
    }
}
