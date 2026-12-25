//! Bounded stdout capture for the usage worker and the CLI it launches.

use std::{
    io::{self, Read},
    os::windows::{io::AsRawHandle, process::CommandExt},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};
use windows::{
    Win32::{
        Foundation::{HANDLE, WAIT_OBJECT_0},
        System::{
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First,
                Thread32Next,
            },
            Threading::{
                CREATE_NO_WINDOW, CREATE_SUSPENDED, GetProcessIdOfThread, OpenThread, ResumeThread,
                THREAD_QUERY_LIMITED_INFORMATION, THREAD_SUSPEND_RESUME, WaitForSingleObject,
            },
        },
    },
    core::Owned,
};

use crate::worker_job::WorkerJob;

const MAX_OUTPUT_BYTES: u64 = 1024 * 1024;
type OutputReceiver = mpsc::Receiver<io::Result<Vec<u8>>>;

pub(super) fn output(command: &mut Command, timeout: Duration) -> Result<Vec<u8>> {
    let deadline = Instant::now() + timeout;
    let job = WorkerJob::new()?;
    // No child code may run before assignment, or a fast descendant can
    // escape the job with a copy of the stdout pipe.
    let mut child = command
        .creation_flags((CREATE_NO_WINDOW | CREATE_SUSPENDED).0)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    job.assign(&mut child)?;
    let stdout = child.stdout.take().context("missing usage output")?;
    let reader = read_output(stdout)?;
    resume_child(child.id())?;
    let remaining = deadline.saturating_duration_since(Instant::now());
    let millis = u32::try_from(remaining.as_millis())?;
    // SAFETY: The child owns the process handle throughout this finite wait.
    let wait = unsafe { WaitForSingleObject(HANDLE(child.as_raw_handle()), millis) };
    // Terminate any descendants holding stdout before waiting for EOF, even
    // when the direct child exited successfully.
    drop(job);
    ensure!(
        wait == WAIT_OBJECT_0,
        "usage process timed out or wait failed"
    );
    ensure!(
        child.try_wait()?.is_some_and(|status| status.success()),
        "usage process failed"
    );
    receive_output(&reader, deadline)
}

// Stable std::process exposes the child process handle but not its primary
// thread. A newly created suspended process has just its initial thread.
fn resume_child(pid: u32) -> Result<()> {
    let mut entry = THREADENTRY32 {
        dwSize: size_of::<THREADENTRY32>() as u32,
        ..Default::default()
    };
    // SAFETY: Owned closes each new handle. The sized entry stays writable
    // throughout enumeration and we only resume the suspended child's thread.
    unsafe {
        let snapshot = Owned::new(CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0)?);
        Thread32First(*snapshot, &mut entry)?;
        while entry.th32OwnerProcessID != pid {
            Thread32Next(*snapshot, &mut entry)?;
        }
        let thread = Owned::new(OpenThread(
            THREAD_SUSPEND_RESUME | THREAD_QUERY_LIMITED_INFORMATION,
            false,
            entry.th32ThreadID,
        )?);
        ensure!(
            GetProcessIdOfThread(*thread) == pid,
            "usage thread changed owner"
        );
        ensure!(
            ResumeThread(*thread) != u32::MAX,
            "could not resume usage process"
        );
    }
    Ok(())
}

fn read_output(stdout: impl Read + Send + 'static) -> io::Result<OutputReceiver> {
    let (sender, receiver) = mpsc::channel();
    thread::Builder::new()
        .name("muelle-usage-stdout".into())
        .spawn(move || {
            let mut bytes = Vec::new();
            let result = stdout.take(MAX_OUTPUT_BYTES + 1).read_to_end(&mut bytes);
            let _ = sender.send(result.map(|_| bytes));
        })?;
    Ok(receiver)
}

fn receive_output(reader: &OutputReceiver, deadline: Instant) -> Result<Vec<u8>> {
    let bytes = reader.recv_timeout(deadline.saturating_duration_since(Instant::now()))??;
    ensure!(
        bytes.len() as u64 <= MAX_OUTPUT_BYTES,
        "usage output too large"
    );
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, io::Write};

    #[test]
    fn an_open_pipe_does_not_extend_the_process_deadline() -> Result<()> {
        let (pipe, mut writer) = io::pipe()?;
        let reader = read_output(pipe)?;
        writer.write_all(b"partial")?;
        let expired = receive_output(&reader, Instant::now());
        drop(writer);
        let error = expired.err().context("reader returned before EOF")?;
        assert_eq!(
            error.downcast::<mpsc::RecvTimeoutError>()?,
            mpsc::RecvTimeoutError::Timeout
        );
        assert_eq!(
            receive_output(&reader, Instant::now() + Duration::from_secs(5))?,
            b"partial"
        );
        Ok(())
    }

    #[test]
    fn oversized_output_is_rejected_instead_of_parsing_a_truncated_prefix() -> Result<()> {
        let reader = read_output(io::repeat(b'x'))?;
        let result = receive_output(&reader, Instant::now() + Duration::from_secs(5));
        assert!(result.is_err_and(|error| error.to_string().contains("too large")));
        Ok(())
    }

    fn fixture(mode: &str) -> Result<Command> {
        let mut command = Command::new(env::current_exe()?);
        command
            .args([
                "--exact",
                "--ignored",
                "--nocapture",
                "usage::process::tests::stdout_fixture",
            ])
            .env("MUELLE_STDOUT_FIXTURE", mode);
        Ok(command)
    }

    #[test]
    #[ignore = "Child process for the stdout deadline tests"]
    fn stdout_fixture() -> Result<()> {
        match env::var("MUELLE_STDOUT_FIXTURE").as_deref() {
            Ok("hold") => thread::sleep(Duration::from_secs(30)),
            Ok("spawn") => {
                // Leave the inherited pipe open after this process exits.
                drop(fixture("hold")?.spawn()?);
                println!("descendant started");
            }
            _ => {}
        }
        Ok(())
    }

    #[test]
    fn closing_the_job_releases_a_descendants_inherited_stdout() -> Result<()> {
        let bytes = output(&mut fixture("spawn")?, Duration::from_secs(5))?;
        assert!(String::from_utf8(bytes)?.contains("descendant started"));
        Ok(())
    }

    #[test]
    fn a_stalled_process_cannot_keep_the_reader_waiting() -> Result<()> {
        let start = Instant::now();
        let result = output(&mut fixture("hold")?, Duration::from_millis(100));
        assert!(result.is_err());
        assert!(start.elapsed() < Duration::from_secs(5));
        Ok(())
    }
}
