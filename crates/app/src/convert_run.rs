//! Runs the user's own ffprobe and ffmpeg for Convert / Compress.
//!
//! Each run is a child process of the app, given its arguments as a list
//! (never through a shell) and no console window. What to run is planned in
//! `crate::convert`; this module runs it, reports how far it is, and removes
//! what a stopped or failed job leaves: the partial output and the two-pass
//! logs. Nothing is downloaded or installed, and the source is only read.

use std::collections::VecDeque;
use std::io::{BufRead as _, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStderr, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

use app_core::{RelPath, Workspace};

use crate::branding;
use crate::convert::{self, EXPORTS_DIR, Ending, Format, Plan, Probe, ProgressReader};
use crate::developer;

/// Lines of ffmpeg's own messages kept, to show when a job fails.
const TAIL_LINES: usize = 6;

/// Where ffmpeg and ffprobe were found on the `PATH`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tools {
    pub ffmpeg: Option<PathBuf>,
    pub ffprobe: Option<PathBuf>,
}

impl Tools {
    /// Both are there.
    pub fn ready(&self) -> bool {
        self.ffmpeg.is_some() && self.ffprobe.is_some()
    }
}

/// Looks ffmpeg and ffprobe up the way Developer tools are. Touches the
/// disk: call it off the UI thread. Nothing is started.
pub fn find_tools() -> Tools {
    Tools {
        ffmpeg: developer::find_program("ffmpeg"),
        ffprobe: developer::find_program("ffprobe"),
    }
}

/// `program`, started without a shell, without a console window and with
/// nothing to read from.
fn command(program: &Path) -> Command {
    let mut command = Command::new(program);
    command.stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        /// `CREATE_NO_WINDOW`: no console flashes up for the run.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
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
    let output = command(ffprobe)
        .args(convert::ffprobe_args(&input))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|error| format!("ffprobe did not start: {error}"))?;
    if !output.status.success() {
        let text = String::from_utf8_lossy(&output.stderr);
        let last = text.lines().map(str::trim).rfind(|line| !line.is_empty());
        return Err(last.unwrap_or("ffprobe could not read it.").to_string());
    }
    convert::parse_probe(&String::from_utf8_lossy(&output.stdout))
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
    /// Tells this job's two-pass logs from another's.
    pub id: u64,
}

/// What a running job reports, in order.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// The output's place, once chosen.
    Started(PathBuf),
    /// How far it is, 0 to 1, when the length is known; in pass `pass`
    /// (from 0) of `passes`.
    Progress {
        done: Option<f32>,
        pass: usize,
        passes: usize,
    },
    Finished(Finish),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Finish {
    Done { output: PathBuf, bytes: u64 },
    /// With ffmpeg's last lines, or what kept it from running.
    Failed(Vec<String>),
    Cancelled,
}

/// What a job leaves when it does not finish.
#[derive(Debug, Default)]
struct Leftovers {
    /// The output ffmpeg is writing.
    output: Option<PathBuf>,
    /// The folder of the two-pass logs; it is the job's own.
    scratch: Option<PathBuf>,
}

/// Shared between a job's thread and the shell: the switch that cancels
/// it, its running ffmpeg, and what to remove if it stops.
#[derive(Debug, Default)]
pub struct Control {
    cancelled: AtomicBool,
    child: Mutex<Option<Child>>,
    leftovers: Mutex<Leftovers>,
}

/// The lock, even after a thread panicked while holding it.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Control {
    /// Cancels the job: its running ffmpeg is stopped and no other starts.
    /// The job's thread then removes what it left and says `Cancelled`.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        if let Some(child) = lock(&self.child).as_mut() {
            let _ = child.kill();
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    /// Cancels the job and removes what it left before returning: for when
    /// the app closes, which does not wait for the job's thread.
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
        let mut child = command
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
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

    fn mark_output(&self, output: &Path) {
        lock(&self.leftovers).output = Some(output.to_path_buf());
    }

    fn mark_scratch(&self, scratch: &Path) {
        lock(&self.leftovers).scratch = Some(scratch.to_path_buf());
    }

    /// The output is finished, or was never this job's: it stays.
    fn keep_output(&self) {
        lock(&self.leftovers).output = None;
    }

    /// Removes what is still marked.
    fn clean_up(&self) {
        let leftovers = std::mem::take(&mut *lock(&self.leftovers));
        if let Some(output) = leftovers.output {
            let _ = std::fs::remove_file(output);
        }
        if let Some(scratch) = leftovers.scratch {
            let _ = std::fs::remove_dir_all(scratch);
        }
    }
}

/// Runs `spec` to the end, telling `send` how it goes, the last event
/// being `Finished`. Blocks: run it on a thread of its own.
pub fn run(spec: &Spec, control: &Control, send: &dyn Fn(Event)) {
    let finish = run_passes(spec, control, send);
    control.clean_up();
    send(Event::Finished(finish));
}

fn run_passes(spec: &Spec, control: &Control, send: &dyn Fn(Event)) -> Finish {
    if control.is_cancelled() {
        return Finish::Cancelled;
    }
    let output = match reserve_output(&spec.folder, &spec.name, spec.suffix, spec.plan.format) {
        Ok(output) => output,
        Err(error) => return Finish::Failed(vec![error]),
    };
    let passes = spec.plan.passes();
    let passlog = if passes > 1 {
        match make_scratch(spec.id) {
            Ok(scratch) => {
                control.mark_scratch(&scratch);
                scratch.join("pass")
            }
            Err(error) => return Finish::Failed(vec![error]),
        }
    } else {
        PathBuf::new()
    };
    send(Event::Started(output.clone()));
    let texts = (path_text(&spec.source), path_text(&output), path_text(&passlog));
    let (input, output_text, passlog) = match texts {
        (Ok(input), Ok(output), Ok(passlog)) => (input, output, passlog),
        (Err(error), _, _) | (_, Err(error), _) | (_, _, Err(error)) => return Finish::Failed(vec![error]),
    };

    let runs = convert::ffmpeg_args(&spec.plan, &input, &output_text, &passlog);
    let passes = runs.len();
    for (pass, args) in runs.iter().enumerate() {
        let last = pass + 1 == passes;
        let mut command = command(&spec.ffmpeg);
        command.args(args);
        let (stdout, stderr) = match control.start(&mut command) {
            Ok(Some(pipes)) => pipes,
            Ok(None) => return Finish::Cancelled,
            Err(error) => return Finish::Failed(vec![error]),
        };
        // From here the output may be on disk, half written.
        if last {
            control.mark_output(&output);
        }
        let tail = std::thread::spawn(move || read_tail(stderr));
        let mut reader = ProgressReader::default();
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Some(seconds) = reader.line(&line) {
                let done = convert::job_fraction(seconds, spec.plan.duration, pass, passes);
                send(Event::Progress { done, pass, passes });
            }
        }
        let status = control.wait();
        let tail = tail.join().unwrap_or_default();
        if control.is_cancelled() {
            return Finish::Cancelled;
        }
        let exit_ok = status.is_some_and(|status| status.success());
        if !last {
            if exit_ok {
                continue;
            }
            return match convert::ending(false, &tail, None) {
                Ending::Failed(lines) => Finish::Failed(lines),
                Ending::Done(_) => Finish::Failed(tail),
            };
        }
        // It would not write over a file that is there: that file is not
        // this job's to remove.
        if convert::refused_overwrite(&tail) {
            control.keep_output();
        }
        let bytes = std::fs::metadata(&output).ok().map(|meta| meta.len());
        return match convert::ending(exit_ok, &tail, bytes) {
            Ending::Done(bytes) => {
                control.keep_output();
                Finish::Done { output, bytes }
            }
            Ending::Failed(lines) => Finish::Failed(lines),
        };
    }
    Finish::Failed(vec!["Nothing to run.".to_string()])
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

/// A free name in `exports/` of `folder` for the output, the folder made
/// where missing. Confined to the open folder (`Workspace`): an `exports`
/// that leads outside it is refused. Nothing there is ever replaced.
fn reserve_output(folder: &Path, name: &str, suffix: &str, format: Format) -> Result<PathBuf, String> {
    let workspace = Workspace::open(folder).map_err(|error| error.to_string())?;
    let dir = RelPath::new(EXPORTS_DIR).map_err(|error| error.to_string())?;
    workspace
        .create_dir_all(&dir)
        .map_err(|error| format!("Could not make the {EXPORTS_DIR} folder: {error}"))?;
    if !workspace.resolve(EXPORTS_DIR).is_ok_and(|path| path.is_dir()) {
        return Err(format!("{EXPORTS_DIR} in the open folder is not a folder."));
    }
    let place = |file: &str| workspace.resolve(format!("{EXPORTS_DIR}/{file}"));
    let taken = |file: &str| place(file).map_or(true, |path| path.symlink_metadata().is_ok());
    let file = convert::free_output_name(name, suffix, format, taken)
        .ok_or_else(|| format!("No free name for {name} in {EXPORTS_DIR}."))?;
    place(&file)
        .map(|path| app_core::plain_path(&path))
        .map_err(|error| error.to_string())
}

/// A new folder of the job's own for the two-pass logs, in the system's
/// temporary folder. Never one that was there: only what the job made is
/// removed.
fn make_scratch(id: u64) -> Result<PathBuf, String> {
    let base = std::env::temp_dir();
    let process = std::process::id();
    for n in 0..100 {
        let dir = base.join(format!("{}-convert-{process}-{id}-{n}", branding::APP_ID));
        match std::fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(format!("Could not make a folder for the two-pass logs: {error}")),
        }
    }
    Err("Could not make a folder for the two-pass logs.".to_string())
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
                codec: "h264".into(),
                kbps: None,
            }),
            audio: Some(Audio {
                codec: "aac".into(),
                kbps: None,
            }),
            still: false,
        };
        let target = Target::new(preset(PresetId::Discord), &Custom::default(), None);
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
        }
    }

    fn scratch_dirs(id: u64) -> Vec<PathBuf> {
        let start = format!("{}-convert-{}-{id}-", branding::APP_ID, std::process::id());
        fs::read_dir(std::env::temp_dir())
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| entry.file_name().to_string_lossy().starts_with(&start))
            .map(|entry| entry.path())
            .collect()
    }

    #[test]
    fn the_output_gets_a_free_name_in_exports() {
        let dir = tempfile::tempdir().unwrap();
        let first = reserve_output(dir.path(), "clip.mp4", "discord", Format::Mp4).unwrap();
        assert!(dir.path().join("exports").is_dir());
        assert!(first.ends_with("exports/clip discord.mp4"), "{}", first.display());
        // Taken, in any letter case: the next number, and the file there
        // is left as it was.
        fs::write(dir.path().join("exports/Clip Discord.mp4"), b"mine").unwrap();
        let second = reserve_output(dir.path(), "clip.mp4", "discord", Format::Mp4).unwrap();
        assert!(second.ends_with("exports/clip discord 2.mp4"), "{}", second.display());
        assert_eq!(fs::read(dir.path().join("exports/Clip Discord.mp4")).unwrap(), b"mine");
        // Plain paths: what ffmpeg takes.
        assert!(!second.to_string_lossy().starts_with(r"\\?\"));
    }

    #[test]
    fn an_exports_file_is_not_written_into() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("exports"), b"a file").unwrap();
        assert!(reserve_output(dir.path(), "clip.mp4", "x", Format::Mp4).is_err());
        assert_eq!(fs::read(dir.path().join("exports")).unwrap(), b"a file");
    }

    #[test]
    fn scratch_folders_are_new_each_time() {
        let (a, b) = (make_scratch(7_000_001).unwrap(), make_scratch(7_000_001).unwrap());
        assert_ne!(a, b);
        assert!(a.is_dir() && b.is_dir());
        fs::remove_dir_all(a).unwrap();
        fs::remove_dir_all(b).unwrap();
    }

    #[test]
    fn a_job_that_cannot_start_leaves_nothing_behind() {
        let dir = tempfile::tempdir().unwrap();
        let id = 7_000_002;
        let events = RefCell::new(Vec::new());
        run(&spec(dir.path(), id), &Control::default(), &|event| events.borrow_mut().push(event));
        let events = events.into_inner();
        assert_eq!(events.len(), 2, "{events:?}");
        let Event::Started(output) = &events[0] else { panic!("{events:?}") };
        assert!(output.ends_with("exports/clip discord.mp4"));
        let Event::Finished(Finish::Failed(lines)) = &events[1] else { panic!("{events:?}") };
        assert!(lines[0].starts_with("ffmpeg did not start"), "{lines:?}");
        // No output, no logs.
        assert!(!output.exists());
        assert_eq!(fs::read_dir(dir.path().join("exports")).unwrap().count(), 0);
        assert!(scratch_dirs(id).is_empty());
    }

    #[test]
    fn a_job_cancelled_before_it_starts_touches_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let control = Control::default();
        control.cancel();
        let events = RefCell::new(Vec::new());
        run(&spec(dir.path(), 7_000_003), &control, &|event| events.borrow_mut().push(event));
        assert_eq!(events.into_inner(), [Event::Finished(Finish::Cancelled)]);
        assert!(!dir.path().join("exports").exists());
    }

    #[test]
    fn what_a_stopped_job_made_is_removed_and_a_finished_output_kept() {
        let dir = tempfile::tempdir().unwrap();
        let (output, scratch) = (dir.path().join("half.mp4"), dir.path().join("logs"));
        fs::write(&output, b"half").unwrap();
        fs::create_dir(&scratch).unwrap();
        fs::write(scratch.join("pass-0.log"), b"log").unwrap();
        let control = Control::default();
        control.mark_output(&output);
        control.mark_scratch(&scratch);
        control.stop();
        assert!(control.is_cancelled());
        assert!(!output.exists() && !scratch.exists());

        // A finished output stays when the logs go.
        fs::write(&output, b"whole").unwrap();
        let control = Control::default();
        control.mark_output(&output);
        control.keep_output();
        control.clean_up();
        assert!(output.exists());
    }

    #[test]
    fn tools_are_looked_up_without_starting_them() {
        let tools = find_tools();
        assert_eq!(tools.ready(), tools.ffmpeg.is_some() && tools.ffprobe.is_some());
        assert!(!Tools::default().ready());
    }
}
