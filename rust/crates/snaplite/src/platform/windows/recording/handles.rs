//! Events and timers that threads wait for.

use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateEventW, CreateWaitableTimerExW, INFINITE, SetEvent, SetWaitableTimer, TIMER_ALL_ACCESS,
    WaitForMultipleObjects, WaitForSingleObject,
};
use windows::core::Result;

pub struct Handle(HANDLE);

// SAFETY: Windows lets every thread of the process use its handles.
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: nobody else closes it.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

impl Handle {
    /// An event that stays set once it is.
    pub fn event() -> Result<Self> {
        unsafe { CreateEventW(None, true, false, None) }.map(Self)
    }

    /// An event that wakes one waiting thread each time.
    pub fn signal() -> Result<Self> {
        unsafe { CreateEventW(None, false, false, None) }.map(Self)
    }

    /// A timer that is on time, where Windows has them (from 10 1803 on); the others are up to 16 ms late.
    pub fn timer() -> Result<Self> {
        let create = |flags| unsafe { CreateWaitableTimerExW(None, None, flags, TIMER_ALL_ACCESS.0) };
        create(CREATE_WAITABLE_TIMER_HIGH_RESOLUTION).or_else(|_| create(0)).map(Self)
    }

    pub fn set(&self) {
        let _ = unsafe { SetEvent(self.0) };
    }

    /// Sets a timer off after some time in 100 ns units, and then again every `period` milliseconds, if that is not 0.
    pub fn set_off_after(&self, time: i64, period: i32) {
        // Below zero means from now on.
        let _ = unsafe { SetWaitableTimer(self.0, &-time, period, None, None, false) };
    }

    pub fn is_set(&self) -> bool {
        self.wait(0)
    }

    /// Returns whether it was set within that many milliseconds.
    pub fn wait(&self, ms: u32) -> bool {
        unsafe { WaitForSingleObject(self.0, ms) == WAIT_OBJECT_0 }
    }
}

/// Which of them was set first; without `ms`, however long that takes. The first in the list counts if several are.
pub fn wait_for<const N: usize>(handles: [&Handle; N], ms: Option<u32>) -> Option<usize> {
    let handles = handles.map(|h| h.0);
    let woken = unsafe { WaitForMultipleObjects(&handles, false, ms.unwrap_or(INFINITE)) };
    Some((woken.0.wrapping_sub(WAIT_OBJECT_0.0)) as usize).filter(|&i| i < N)
}
