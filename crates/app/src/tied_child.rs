//! Child processes that never outlive the app: the ffmpeg and ffprobe that
//! Convert / Compress runs.
//!
//! Cancelling a job and closing the app stop a child the ordinary way
//! (`convert_run::Control`). This is for when neither runs: the app is
//! killed (a crash, End task). On Windows each child is put in a Job Object
//! of its own made with "kill on job close". The app holds the job's only
//! handle, so when the app ends, however it ends, Windows closes the handle
//! and ends the child with it. Dropping a `TiedChild` closes the handle
//! too, which ends a child still running: wait for it first. Elsewhere the
//! child is a plain one.
//!
//! The child starts running before it is put in its job (std starts it
//! that way); were the app killed in that moment, it would be left.

use std::io;
use std::ops::{Deref, DerefMut};
use std::process::{Child, Command, Output};

/// A child process that ends with the app. Used as the `Child` it wraps.
#[derive(Debug)]
pub struct TiedChild {
    child: Child,
    /// `None` when Windows would not make the job or take the child into
    /// it: the child then runs as a plain one.
    _job: Option<sys::Job>,
}

impl TiedChild {
    /// Starts `command` and ties the child to the app.
    pub fn spawn(command: &mut Command) -> io::Result<TiedChild> {
        let child = command.spawn()?;
        let job = sys::Job::holding(&child);
        Ok(TiedChild { child, _job: job })
    }

    /// Waits for the child and collects what it printed, as
    /// `Child::wait_with_output`; the job is let go only once it has ended.
    pub fn wait_with_output(self) -> io::Result<Output> {
        let TiedChild { child, _job: job } = self;
        let output = child.wait_with_output();
        drop(job);
        output
    }

    /// Whether the child is in a job of its own.
    #[cfg(test)]
    fn is_tied(&self) -> bool {
        self._job.is_some()
    }
}

impl Deref for TiedChild {
    type Target = Child;

    fn deref(&self) -> &Child {
        &self.child
    }
}

impl DerefMut for TiedChild {
    fn deref_mut(&mut self) -> &mut Child {
        &mut self.child
    }
}

#[cfg(windows)]
mod sys {
    use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
    use std::process::Child;

    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
    };

    /// A Job Object that ends what is in it when its handle closes. The
    /// handle is closed once, when this is dropped.
    #[derive(Debug)]
    pub struct Job(OwnedHandle);

    impl Job {
        /// A new job holding `child`. `None` when Windows refuses a step
        /// (the app itself in a job that allows no other, say); the empty
        /// job is closed again.
        pub fn holding(child: &Child) -> Option<Job> {
            // SAFETY: both pointers may be null: no security attributes (so
            // the handle is not inherited by any child) and no name (so no
            // other process can open the job).
            let raw = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if raw.is_null() {
                return None;
            }
            // SAFETY: `raw` is a handle CreateJobObjectW has just opened and
            // nothing else holds, so `OwnedHandle` may own it and close it.
            let job = Job(unsafe { OwnedHandle::from_raw_handle(raw) });
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            // SAFETY: the job's handle is open, and the pointer and size are
            // those of `limits`, the structure this information class takes,
            // which lives through the call and is only read by it.
            let set = unsafe {
                SetInformationJobObject(
                    job.0.as_raw_handle(),
                    JobObjectExtendedLimitInformation,
                    (&raw const limits).cast(),
                    size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                )
            };
            if set == 0 {
                return None;
            }
            // SAFETY: both handles are open for the call: the job's is ours,
            // the process's belongs to `child`, borrowed for it.
            let assigned = unsafe { AssignProcessToJobObject(job.0.as_raw_handle(), child.as_raw_handle()) };
            (assigned != 0).then_some(job)
        }
    }
}

#[cfg(not(windows))]
mod sys {
    use std::process::Child;

    /// Children are not tied outside Windows.
    #[derive(Debug)]
    pub struct Job;

    impl Job {
        pub fn holding(_child: &Child) -> Option<Job> {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use std::process::Stdio;
    use std::time::{Duration, Instant};

    use super::*;

    /// Set for the copy of the test program that `a_child_ends_with_its_job`
    /// starts: it then sleeps in `sleeps_when_asked`.
    const SLEEP_ENV: &str = "TIED_CHILD_TEST_SLEEP";

    /// Not a test of its own: the child of the next one. Run by hand it
    /// returns at once.
    #[test]
    #[ignore]
    fn sleeps_when_asked() {
        if std::env::var_os(SLEEP_ENV).is_some() {
            std::thread::sleep(Duration::from_secs(60));
        }
    }

    /// This test program, sleeping a minute as a child.
    fn sleeper() -> Command {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args(["--ignored", "--exact", "tied_child::tests::sleeps_when_asked"])
            .env(SLEEP_ENV, "1")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        command
    }

    /// Waits up to `limit` for `child` to end.
    fn ended_within(child: &mut Child, limit: Duration) -> bool {
        let deadline = Instant::now() + limit;
        while Instant::now() < deadline {
            if child.try_wait().unwrap().is_some() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    #[test]
    #[cfg(windows)]
    fn a_child_ends_with_its_job() {
        // What the app ending does to the job's handle, done here by
        // letting the job go while the child still runs.
        let tied = TiedChild::spawn(&mut sleeper()).unwrap();
        assert!(tied.is_tied());
        let TiedChild { mut child, _job: job } = tied;
        assert!(!ended_within(&mut child, Duration::from_millis(300)), "the sleeper ended by itself");
        drop(job);
        let ended = ended_within(&mut child, Duration::from_secs(5));
        if !ended {
            let _ = child.kill();
        }
        assert!(ended, "the child outlived its job");
    }

    #[test]
    fn a_tied_child_is_used_as_a_child() {
        let mut tied = TiedChild::spawn(&mut sleeper()).unwrap();
        // The ordinary ways still work: kill and wait.
        tied.kill().unwrap();
        assert!(!tied.wait().unwrap().success());
        // And collecting what a child printed, as ffprobe's answer is.
        let mut list = Command::new(std::env::current_exe().unwrap());
        list.args(["--list", "--exact", "tied_child::tests::a_tied_child_is_used_as_a_child"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let output = TiedChild::spawn(&mut list).unwrap().wait_with_output().unwrap();
        assert!(output.status.success());
        assert!(String::from_utf8_lossy(&output.stdout).contains("a_tied_child_is_used_as_a_child: test"));
    }
}
