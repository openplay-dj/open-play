// Only the ignored replacement check reads these wall-clock attribution buckets.
use std::{
    cell::Cell,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Cost {
    pub lock_wait: Duration,
    pub load: Duration,
    pub lanes: Duration,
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
