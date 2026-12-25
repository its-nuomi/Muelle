//! A private job ties a helper and its descendants to the lifetime of its owner.

use std::{os::windows::io::AsRawHandle, process::Child};
use windows::{
    Win32::{
        Foundation::HANDLE,
        System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
            SetInformationJobObject,
        },
    },
    core::{Owned, Result},
};

pub(crate) struct WorkerJob(Owned<HANDLE>);

impl WorkerJob {
    pub(crate) fn new() -> Result<Self> {
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: Owned takes the sole, non-inheritable handle. The initialized
        // limits buffer lives through the call and matches the information class.
        unsafe {
            let job = Owned::new(CreateJobObjectW(None, None)?);
            SetInformationJobObject(
                *job,
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )?;
            Ok(Self(job))
        }
    }

    pub(crate) fn assign(&self, child: &mut Child) -> Result<()> {
        let process = HANDLE(child.as_raw_handle());
        // SAFETY: Both handles are borrowed from live owners for this call.
        unsafe { AssignProcessToJobObject(*self.0, process) }.inspect_err(|_| {
            // The job cannot clean up a child it failed to acquire.
            let _ = child.kill();
        })
    }
}
