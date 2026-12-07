use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

struct MeasuredAllocator;
static ALLOCS: AtomicUsize = AtomicUsize::new(0);
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

fn account(bytes: usize) {
    ALLOCS.fetch_add(1, Relaxed);
    let now = LIVE.fetch_add(bytes, Relaxed) + bytes;
    PEAK.fetch_max(now, Relaxed);
}

unsafe impl GlobalAlloc for MeasuredAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let pointer = unsafe { System.alloc(layout) };
        if !pointer.is_null() { account(layout.size()); }
        pointer
    }
    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size(), Relaxed);
        unsafe { System.dealloc(pointer, layout) };
    }
    unsafe fn realloc(&self, pointer: *mut u8, old: Layout, size: usize) -> *mut u8 {
        let replacement = unsafe { System.realloc(pointer, old, size) };
        if !replacement.is_null() {
            LIVE.fetch_sub(old.size(), Relaxed);
            account(size);
        }
        replacement
    }
}

#[global_allocator]
static ALLOCATOR: MeasuredAllocator = MeasuredAllocator;

fn flip(heap_id: u64, index: u32) -> production::Flip {
    production::Flip { after: 5, heap_id, index, handle: u64::from(index) + 4096,
        key: u64::from(index) + 1, late: Some(7), force: false }
}

fn check_keys(mut keys: Vec<u64>, count: u32) {
    keys.sort_unstable();
    assert_eq!(keys, (1..=u64::from(count)).collect::<Vec<_>>());
}

fn compare_drain(owner_local: bool, heaps: u64, records: u32) -> usize {
    if owner_local {
        let owners: Vec<_> = (1..=heaps).map(production::Deferred::new).collect();
        for (ordinal, owner) in owners.iter().enumerate() {
            let generation = ordinal as u64 + 1;
            for index in 0..records { assert_eq!(owner.enqueue(flip(generation, index), false), production::Admission::Added); }
        }
        for owner in &owners {
            assert!(owner.take_ready(4).is_empty());
            check_keys(owner.take_ready(5).iter().map(|f| f.key).collect(), records);
            assert_eq!(owner.retire().unwrap().cleaned, 0);
        }
    } else {
        // Same admitted records and two completion probes, using the baseline
        // global queue's partition operation; no guest/D3D12 behavior modeled.
        let queue = std::sync::Mutex::new(Vec::new());
        for generation in 1..=heaps {
            for index in 0..records { queue.lock().unwrap().push(flip(generation, index)); }
        }
        for generation in 1..=heaps {
            for finished in [4, 5] {
                let mut locked = queue.lock().unwrap();
                let (ready, wait): (Vec<_>, Vec<_>) = locked.drain(..)
                    .partition(|f| f.heap_id == generation && f.after <= finished);
                *locked = wait;
                if finished == 4 { assert!(ready.is_empty()); }
                else { check_keys(ready.iter().map(|f| f.key).collect(), records); }
            }
        }
        assert!(queue.into_inner().unwrap().is_empty());
    }
    heaps as usize * records as usize
}

fn cancellation_and_leases() -> usize {
    let owner = production::Deferred::new(1);
    let mut guards: Vec<_> = (0..3000).map(|i| owner.register((1, 1), flip(1, i))).collect();
    for (i, guard) in guards.iter_mut().enumerate() {
        if i % 3 == 0 { guard.take().unwrap().complete(5); }
        else if i % 3 == 1 { drop(guard.take()); }
    }
    let leased = owner.take_pending();
    assert_eq!(leased.len(), 1000);
    for guard in guards.into_iter().flatten() { guard.complete(5); }
    for item in leased {
        if item.index() % 2 == 0 { owner.restore(item); }
    }
    let mut actual: Vec<_> = owner.take_ready(5).into_iter().map(|f| f.index).collect();
    actual.sort_unstable();
    assert_eq!(actual, (0..3000).filter(|i| i % 3 == 0 || (i % 3 == 2 && i % 2 == 0)).collect::<Vec<_>>());
    assert!(owner.take_pending().is_empty());
    assert_eq!(owner.retire().unwrap().cleaned, 0);
    actual.len()
}

fn concurrent_producers() -> usize {
    let owner = production::Deferred::new(1);
    std::thread::scope(|scope| {
        for producer in 0..4 {
            let owner = &owner;
            scope.spawn(move || {
                for local in 0..2000 {
                    let index = producer * 2000 + local;
                    let guard = owner.register((producer as usize, 1), flip(1, index)).unwrap();
                    if index % 3 != 0 { guard.complete(5); }
                }
            });
        }
    });
    let mut actual: Vec<_> = owner.take_ready(5).into_iter().map(|f| f.index).collect();
    actual.sort_unstable();
    assert_eq!(actual, (0..8000).filter(|i| i % 3 != 0).collect::<Vec<_>>());
    assert!(owner.take_pending().is_empty());
    assert_eq!(owner.retire().unwrap().cleaned, 0);
    actual.len()
}

fn hot_slot() -> usize {
    let owner = production::Deferred::new(1);
    for i in 0..64000 {
        assert_eq!(owner.enqueue(flip(1, 0), true), if i == 0 {
            production::Admission::Added
        } else { production::Admission::Coalesced });
    }
    assert_eq!(owner.take_ready(5), vec![flip(1, 0)]);
    let stats = owner.retire().unwrap();
    assert_eq!((stats.admitted, stats.coalesced, stats.cleaned), (1, 63999, 0));
    64000
}

fn measure(name: &str, repetition: usize, work: impl FnOnce() -> usize) {
    let allocations = ALLOCS.load(Relaxed);
    let live = LIVE.load(Relaxed);
    PEAK.store(live, Relaxed);
    let start = Instant::now();
    let count = work();
    let nanos = start.elapsed().as_nanos();
    let allocation_count = ALLOCS.load(Relaxed) - allocations;
    let peak_bytes = PEAK.load(Relaxed).saturating_sub(live);
    println!("{{\"workload\":\"{name}\",\"repetition\":{repetition},\"nanoseconds\":{nanos},\"allocations\":{allocation_count},\"peakAdditionalLiveBytes\":{peak_bytes},\"checkedRecords\":{count}}}");
}

fn main() {
    for repetition in 0..5 {
        for owner_local in if repetition % 2 == 0 { [false, true] } else { [true, false] } {
            let label = if owner_local { "production" } else { "baseline-queue-reference" };
            measure(&format!("one-heap-{label}"), repetition, || compare_drain(owner_local, 1, 64000));
            measure(&format!("64-heaps-{label}"), repetition, || compare_drain(owner_local, 64, 1000));
        }
        measure("production-cancellation-and-detached-leases", repetition, cancellation_and_leases);
        measure("production-four-producers", repetition, concurrent_producers);
        measure("production-hot-slot", repetition, hot_slot);
    }
}
