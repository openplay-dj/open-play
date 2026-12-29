// Muted replacement checks read these wall-clock attribution buckets.
use std::{
    cell::Cell,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Cost {
    pub lock_wait: Duration,
    pub load: Duration,
    pub lanes: Duration,
    pub decks: Duration,
    pub mixer: Duration,
    pub library: Duration,
}
thread_local! {static COST:Cell<Cost>=Cell::default();}
pub(crate) fn measure<T>(bucket: fn(&mut Cost) -> &mut Duration, f: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let result = f();
    let mut value = COST.get();
    *bucket(&mut value) += start.elapsed();
    COST.set(value);
    result
}
pub(crate) fn take() -> Cost {
    COST.take()
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[cfg(test)]
pub fn cpu_time() -> Option<Duration> {
    use rustix::time::{ClockId, clock_gettime};
    let t = clock_gettime(ClockId::ThreadCPUTime);
    Some(Duration::new(t.tv_sec as u64, t.tv_nsec as u32))
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
#[cfg(test)]
pub fn cpu_time() -> Option<Duration> {
    None
}
