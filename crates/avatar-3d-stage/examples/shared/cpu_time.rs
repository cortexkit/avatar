//! CPU time in seconds, from the C library's `clock_gettime`: the whole
//! process's, all threads together, and the calling thread's alone. On a
//! system without those clocks there are no CPU times.

// Each example uses only part of this module.
#![allow(dead_code, unused_imports)]

#[cfg(any(target_os = "macos", target_os = "linux"))]
mod clocks {
    #[repr(C)]
    struct Timespec {
        tv_sec: i64,
        tv_nsec: i64,
    }

    extern "C" {
        fn clock_gettime(clock: i32, time: *mut Timespec) -> i32;
    }

    #[cfg(target_os = "macos")]
    const PROCESS: i32 = 12;
    #[cfg(target_os = "macos")]
    const THREAD: i32 = 16;
    #[cfg(target_os = "linux")]
    const PROCESS: i32 = 2;
    #[cfg(target_os = "linux")]
    const THREAD: i32 = 3;

    fn read(clock: i32) -> Option<f64> {
        let mut time = Timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: `time` is a timespec the call may write.
        let status = unsafe { clock_gettime(clock, &mut time) };
        (status == 0).then_some(time.tv_sec as f64 + time.tv_nsec as f64 * 1e-9)
    }

    pub fn process() -> Option<f64> {
        read(PROCESS)
    }

    pub fn thread() -> Option<f64> {
        read(THREAD)
    }
}

/// Without a known clock, no CPU times.
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
mod clocks {
    pub fn process() -> Option<f64> {
        None
    }

    pub fn thread() -> Option<f64> {
        None
    }
}

pub use clocks::{process, thread};
