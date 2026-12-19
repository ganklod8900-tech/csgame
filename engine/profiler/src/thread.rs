//! Time spent executing the current OS thread, separate from elapsed time
//! that includes blocking, preemption and descheduling.
#[cfg(target_os = "linux")]
pub fn thread_cpu_time() -> Option<std::time::Duration> {
    let mut t = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: CLOCK_THREAD_CPUTIME_ID has no lifetime requirements. The
    // output points to a valid, correctly aligned timespec for the full call.
    if unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) } != 0 {
        return None;
    }
    Some(std::time::Duration::new(
        t.tv_sec.try_into().ok()?,
        t.tv_nsec.try_into().ok()?,
    ))
}
#[cfg(windows)]
pub fn thread_cpu_time() -> Option<std::time::Duration> {
    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct FileTime {
        lo: u32,
        hi: u32,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThread() -> isize;
        fn GetThreadTimes(
            h: isize,
            creation: *mut FileTime,
            exit: *mut FileTime,
            kernel: *mut FileTime,
            user: *mut FileTime,
        ) -> i32;
    }
    let [mut created, mut exit, mut kernel, mut user] = [FileTime::default(); 4];
    // SAFETY: the pseudo handle is only used on the current thread and
    // all writable FILETIME values have separate storage and Win32 layout.
    let ok = unsafe {
        GetThreadTimes(
            GetCurrentThread(),
            &mut created,
            &mut exit,
            &mut kernel,
            &mut user,
        )
    };
    if ok == 0 {
        return None;
    }
    let ticks = |t: FileTime| u64::from(t.hi) << 32 | u64::from(t.lo);
    let combined = ticks(kernel).checked_add(ticks(user))?;
    Some(std::time::Duration::from_nanos(combined.checked_mul(100)?))
}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn thread_cpu_time() -> Option<std::time::Duration> {
    None
}

#[cfg(all(test, any(windows, target_os = "linux")))]
mod tests {
    #[test]
    fn cumulative_clock_never_runs_backwards() {
        let first = super::thread_cpu_time().unwrap();
        std::hint::black_box((0..500).map(std::hint::black_box).sum::<u64>());
        assert!(super::thread_cpu_time().unwrap() >= first);
    }
}
