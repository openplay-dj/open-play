// Muted replacement checks read these wall-clock attribution buckets.
use std::{
    cell::Cell,
    panic::Location,
    sync::{Mutex, MutexGuard},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Cost {
    pub lock_wait: Duration,
    pub locks: usize,
    pub deferred: usize,
    pub longest: Option<(Duration, &'static Location<'static>)>,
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
// Attribute waits to the requesting UI operation without formatting or
// storing a trace per frame. Only instrumented builds include this path.
#[track_caller]
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    let now = Instant::now();
    let guard = mutex.lock().unwrap();
    record_lock(now.elapsed());
    guard
}

#[track_caller]
pub(crate) fn record_lock(wait: Duration) {
    let mut cost = COST.get();
    cost.locks += 1;
    cost.lock_wait += wait;
    if cost.longest.is_none_or(|(prior, _)| wait > prior) {
        cost.longest = Some((wait, Location::caller()));
    }
    COST.set(cost);
}

pub(crate) fn defer() {
    let mut cost = COST.get();
    cost.deferred += 1;
    COST.set(cost);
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
