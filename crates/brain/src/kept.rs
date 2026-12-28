//! Programs that end together with Raya, even if she crashes or is ended by force: a model left behind would hold gigabytes until
//! the computer is restarted.

use std::{
    io,
    process::{Child, Command, ExitStatus},
};

pub struct Kept {
    child: Child,
    #[cfg(windows)]
    _job: job::Job,
}

impl Kept {
    /// A shell stands by the program. When the pipe from Raya closes, for whatever reason, it ends the program.
    #[cfg(unix)]
    pub fn spawn(command: &mut Command) -> io::Result<Self> {
        const STANDS_BY: &str = r#"exec 3<&0
"$@" 3<&- </dev/null & program=$!
(cat <&3 >/dev/null; kill -9 $program) & watch=$!
exec 3<&-
wait $program; status=$?
kill $watch
exit $status"#;
        use std::process::Stdio;
        let mut shell = Command::new("/bin/sh");
        shell.args(["-c", STANDS_BY, "raya"]).arg(command.get_program()).args(command.get_args());
        for (name, value) in command.get_envs() {
            match value {
                Some(value) => shell.env(name, value),
                None => shell.env_remove(name),
            };
        }
        let child = shell.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
        Ok(Self { child })
    }

    #[cfg(windows)]
    pub fn spawn(command: &mut Command) -> io::Result<Self> {
        let mut child = crate::local::quiet(command).spawn()?;
        match job::Job::with(&child) {
            Ok(job) => Ok(Self { child, _job: job }),
            Err(error) => {
                let _ = child.kill();
                Err(io::Error::other(error))
            }
        }
    }

    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        self.child.try_wait()
    }
}

impl Drop for Kept {
    fn drop(&mut self) {
        // The shell must not go first.
        #[cfg(unix)]
        drop(self.child.stdin.take());
        #[cfg(windows)]
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(windows)]
mod job {
    use std::{mem::size_of, os::windows::io::AsRawHandle, process::Child};
    use windows::Win32::{
        Foundation::{CloseHandle, HANDLE},
        System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JobObjectExtendedLimitInformation, SetInformationJobObject,
        },
    };

    /// Windows ends everything in it once the last one who holds it is gone.
    pub struct Job(HANDLE);
    // SAFETY: a handle belongs to the whole process, not to a thread.
    unsafe impl Send for Job {}

    impl Job {
        pub fn with(child: &Child) -> windows::core::Result<Self> {
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            // SAFETY: the handles are open, and the limits live until the call is over and are as large as said.
            unsafe {
                let job = Self(CreateJobObjectW(None, None)?);
                SetInformationJobObject(
                    job.0,
                    JobObjectExtendedLimitInformation,
                    (&raw const limits).cast(),
                    size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                )?;
                AssignProcessToJobObject(job.0, HANDLE(child.as_raw_handle()))?;
                Ok(job)
            }
        }
    }
    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: opened in `with`, closed only here.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::{
        fs,
        path::Path,
        thread,
        time::{Duration, Instant},
    };

    fn is_running(id: &str) -> bool {
        Command::new("kill").args(["-0", id]).stderr(std::process::Stdio::null()).status().unwrap().success()
    }
    fn soon(is_so: impl Fn() -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs(5);
        while Instant::now() < end {
            if is_so() {
                return true;
            }
            thread::sleep(Duration::from_millis(20));
        }
        false
    }
    /// A program that writes down its number and then stays.
    fn stays(note: &Path) -> (Kept, String) {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", "echo $$ > \"$NOTE.new\"; mv \"$NOTE.new\" \"$NOTE\"; exec sleep 60"]).env("NOTE", note);
        let kept = Kept::spawn(&mut command).unwrap();
        assert!(soon(|| note.exists()));
        (kept, fs::read_to_string(note).unwrap().trim().to_string())
    }

    #[test]
    fn it_ends_with_raya_however_she_ends() {
        let folder = tempfile::tempdir().unwrap();
        let (mut kept, id) = stays(&folder.path().join("a"));
        assert!(is_running(&id) && kept.try_wait().unwrap().is_none());
        // All that's left of a program that was ended by force: its pipes are closed. Nothing of `Drop` runs.
        drop(kept.child.stdin.take());
        assert!(soon(|| !is_running(&id)));

        let (kept, id) = stays(&folder.path().join("b"));
        drop(kept);
        assert!(!is_running(&id));
    }

    #[test]
    fn how_it_ended_is_known() {
        let mut command = Command::new("/bin/sh");
        let mut kept = Kept::spawn(command.args(["-c", "exit 3"])).unwrap();
        assert_eq!(ended(&mut kept), Some(3));
    }
    fn ended(kept: &mut Kept) -> Option<i32> {
        let end = Instant::now() + Duration::from_secs(5);
        while Instant::now() < end {
            if let Some(status) = kept.try_wait().unwrap() {
                return status.code();
            }
            thread::sleep(Duration::from_millis(20));
        }
        None
    }
}
