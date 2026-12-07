//! Isolated lane-01 staging candidate, not an integrated engine patch.
//!
//! The native adapter must own the mapped upload resource in U and the
//! destination backing (not merely a title address) in Arc<O>. Publication
//! requires the caller's current-mapping and CPU-writer exclusion guard.
//! Queue admission must serialize with descriptor/list version claims and
//! both actual reader timelines. No D3D12 calls or title hooks are in this file.
//! An error is terminal to this arena: the caller must stop, not continue
//! a fed consumer with an unannounced suffix.
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    InvalidConfig,
    Allocation,
    InvalidRange,
    UnsupportedHeap,
    WrongProducer,
    Full,
    SequenceExhausted,
    Poisoned,
    StaleMapping,
    RecordFailed,
    SignalFailed,
    InvalidCompletion,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin { Initial, Producer, Layer, InstanceLists }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Publication { Empty, ExcludedGpu, Owned(u64) }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permit { Ready, Wait, Stale }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Submit { Idle, Busy, Blocked, Submitted(FencePoint) }

/// Native adapter: the storage and its GPU resource owner must have one
/// lifetime. All writes target free slots, never an in-flight upload piece.
/// Implementations must not retain the source slice or write asynchronously.
pub trait UploadMemory {
    fn capacity(&self) -> usize;
    fn write(&mut self, offset: usize, source: &[u8]) -> Result<(), Error>;
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FencePoint { pub timeline: u64, pub value: u64 }

/// Construct only from a generation-pinned mapping under the real mapping
/// lock. This prototype deliberately cannot certify a native mapping.
pub struct Mapping<O> {
    pub allocation: u64,
    pub generation: u64,
    pub heap: u8,
    pub destination_offset: u64,
    pub extent: u64,
    pub owner: Arc<O>,
}
pub struct Piece<O> {
    pub allocation: u64,
    pub generation: u64,
    pub owner: Arc<O>,
    pub source_offset: usize,
    pub destination_offset: u64,
    pub len: usize,
    pub sequence: u64,
    last: bool,
}
struct Flight { pieces: usize, point: Option<FencePoint> }

/// Fixed-capacity FIFO. Allocation and construction happen before taking
/// any native feed/submission lock. No allocations in publish, submit or
/// completion (other than code supplied by the native caller).
/// Mutable access serializes transitions; put the complete admission protocol
/// behind a single external owner, not independent locks around each method.
pub struct Arena<U, O> {
    upload: Option<U>,
    slots: Option<Vec<Option<Piece<O>>>>,
    slot_bytes: usize,
    head: usize,
    used: usize,
    sequence: u64,
    timeline: u64,
    signaled: u64,
    completed: u64,
    flight: Option<Flight>,
    poisoned: bool,
}
impl<U: UploadMemory, O> Arena<U, O> {
    pub fn new(upload: U, slot_bytes: usize, slot_count: usize, timeline: u64) -> Result<Self, Error> {
        let bytes = slot_bytes.checked_mul(slot_count).ok_or(Error::InvalidConfig)?;
        if slot_bytes == 0 || slot_count == 0 || bytes > upload.capacity()
            || bytes > 64 * 1024 * 1024 || slot_count > 65_536 || timeline == 0
        { return Err(Error::InvalidConfig); }
        let mut slots = Vec::new();
        slots.try_reserve_exact(slot_count).map_err(|_| Error::Allocation)?;
        slots.resize_with(slot_count, || None);
        Ok(Self { upload: Some(upload), slots: Some(slots), slot_bytes, head: 0,
            used: 0, sequence: 0, timeline, signaled: 0, completed: 0,
            flight: None, poisoned: false })
    }
    pub fn used_slots(&self) -> usize { self.used }
    pub fn is_poisoned(&self) -> bool { self.poisoned }
    fn fail<T>(&mut self, error: Error) -> Result<T, Error> {
        self.poisoned = true;
        Err(error)
    }
    pub fn publish(&mut self, map: &Mapping<O>, offset: u64, source: &[u8],
                   origin: Origin) -> Result<Publication, Error> {
        if self.poisoned { return Err(Error::Poisoned); }
        let len = match u64::try_from(source.len()) {
            Ok(v) => v, Err(_) => return self.fail(Error::InvalidRange),
        };
        let end = match offset.checked_add(len) {
            Some(v) => v, None => return self.fail(Error::InvalidRange),
        };
        let destination = match map.destination_offset.checked_add(offset) {
            Some(v) => v, None => return self.fail(Error::InvalidRange),
        };
        if map.generation == 0 || map.allocation == 0 || end > map.extent
            || destination.checked_add(len).is_none()
        { return self.fail(Error::InvalidRange); }
        if map.heap == 4 { return Ok(Publication::ExcludedGpu); }
        if !matches!(map.heap, 1 | 2 | 3 | 5) { return self.fail(Error::UnsupportedHeap); }
        if map.heap == 5 && !matches!(origin, Origin::Initial | Origin::Layer | Origin::InstanceLists) {
            return self.fail(Error::WrongProducer);
        }
        if source.is_empty() { return Ok(Publication::Empty); }
        let count = source.len() / self.slot_bytes + usize::from(source.len() % self.slot_bytes != 0);
        let capacity = self.slots.as_ref().expect("owned arena").len();
        if count > capacity - self.used { return self.fail(Error::Full); }
        let sequence = match self.sequence.checked_add(1) {
            Some(v) => v, None => return self.fail(Error::SequenceExhausted),
        };
        // Transactional admission: reserve ALL pieces before touching memory;
        // write only free slots, publish NONE until the entire snapshot exists.
        // If the backend faults partway, no prefix is admitted.
        for (i, bytes) in source.chunks(self.slot_bytes).enumerate() {
            let slot = (self.head + self.used + i) % capacity;
            let at = slot * self.slot_bytes;
            if let Err(e) = self.upload.as_mut().expect("owned upload").write(at, bytes) {
                return self.fail(e);
            }
        }
        let slots = self.slots.as_mut().expect("owned arena");
        for (i, bytes) in source.chunks(self.slot_bytes).enumerate() {
            let slot = (self.head + self.used + i) % capacity;
            debug_assert!(slots[slot].is_none());
            slots[slot] = Some(Piece { allocation: map.allocation, generation: map.generation,
                owner: Arc::clone(&map.owner), source_offset: slot * self.slot_bytes,
                destination_offset: destination + (i * self.slot_bytes) as u64,
                len: bytes.len(), sequence, last: i + 1 == count });
        }
        self.sequence = sequence;
        self.used += count;
        Ok(Publication::Owned(sequence))
    }

    /// One complete publication at a time; no partially submitted batch can
    /// be mistaken for a ready copy. The caller's permit checks must include
    /// exact mapping generation and all recorded/in-flight older readers.
    /// The native record callback may record required copy/state transitions;
    /// finish must submit and successfully signal on the exact copy timeline.
    /// Never call either callback while holding a lock they can re-enter.
    pub fn submit_next(
        &mut self,
        mut permit: impl FnMut(&Piece<O>) -> Permit,
        mut record: impl FnMut(&U, &Piece<O>) -> Result<(), Error>,
        finish: impl FnOnce() -> Result<FencePoint, Error>,
    ) -> Result<Submit, Error> {
        if self.poisoned { return Err(Error::Poisoned); }
        if self.flight.is_some() { return Ok(Submit::Busy); }
        if self.used == 0 { return Ok(Submit::Idle); }
        let slots = self.slots.as_ref().expect("owned arena");
        let capacity = slots.len();
        let mut count = 0;
        let mut stale = false;
        let mut blocked = false;
        for i in 0..self.used {
            let p = slots[(self.head + i) % capacity].as_ref().expect("occupied");
            count += 1;
            match permit(p) {
                Permit::Ready => (),
                Permit::Wait => blocked = true,
                Permit::Stale => stale = true,
            }
            if p.last { break; }
        }
        if stale { return self.fail(Error::StaleMapping); }
        if blocked { return Ok(Submit::Blocked); }
        // Mark uncertain BEFORE calling the backend, including panic/unwind.
        self.flight = Some(Flight { pieces: count, point: None });
        self.poisoned = true;
        for i in 0..count {
            let p = slots[(self.head + i) % capacity].as_ref().expect("occupied");
            record(self.upload.as_ref().expect("owned upload"), p)
                .map_err(|_| Error::RecordFailed)?;
        }
        let point = finish().map_err(|_| Error::SignalFailed)?;
        if point.timeline != self.timeline || point.value <= self.signaled || point.value == u64::MAX {
            return Err(Error::SignalFailed);
        }
        self.signaled = point.value;
        self.flight.as_mut().expect("flight").point = Some(point);
        self.poisoned = false;
        Ok(Submit::Submitted(point))
    }

    /// Only an observed value from the actual native copy fence is admissible.
    /// Device removal's UINT64_MAX is an error, not evidence of completion.
    pub fn complete(&mut self, observed: FencePoint) -> Result<bool, Error> {
        if self.poisoned { return Err(Error::Poisoned); }
        if observed.timeline != self.timeline || observed.value < self.completed
            || observed.value > self.signaled || observed.value == u64::MAX
        { return self.fail(Error::InvalidCompletion); }
        self.completed = observed.value;
        let Some(flight) = &self.flight else { return Ok(false); };
        let Some(point) = flight.point else { return self.fail(Error::InvalidCompletion); };
        if observed.value < point.value { return Ok(false); }
        let count = flight.pieces;
        let slots = self.slots.as_mut().expect("owned arena");
        let capacity = slots.len();
        for i in 0..count { slots[(self.head + i) % capacity] = None; }
        self.head = (self.head + count) % capacity;
        self.used -= count;
        self.flight = None;
        Ok(true)
    }
    pub fn wait_failed(&mut self) -> Result<(), Error> { self.fail(Error::InvalidCompletion) }
}
impl<U, O> Drop for Arena<U, O> {
    fn drop(&mut self) {
        // A mistaken early drop, failed Signal or backend panic cannot free
        // kernel-visible storage/owners. This intentionally leaks a bounded
        // arena on a terminal fault; the caller must stop the runtime, never
        // construct replacement arenas in a loop. Native device shutdown and
        // multi-queue backing retirement remain external integration work.
        if self.flight.is_some() {
            if let Some(upload) = self.upload.take() { std::mem::forget(upload); }
            if let Some(slots) = self.slots.take() { std::mem::forget(slots); }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    struct Bytes { data: Vec<u8>, fail_at: Option<usize> }
    impl UploadMemory for Bytes {
        fn capacity(&self) -> usize { self.data.len() }
        fn write(&mut self, at: usize, source: &[u8]) -> Result<(), Error> {
            if self.fail_at == Some(at) { return Err(Error::Allocation); }
            self.data[at..at+source.len()].copy_from_slice(source);
            Ok(())
        }
    }
    fn make(slots: usize) -> Arena<Bytes, ()> {
        Arena::new(Bytes { data: vec![0; 8 * slots], fail_at: None }, 8, slots, 10).unwrap()
    }
    fn map(heap: u8) -> Mapping<()> {
        Mapping { allocation: 1, generation: 1, heap, destination_offset: 100, extent: 32, owner: Arc::new(()) }
    }
    fn point(value: u64) -> FencePoint { FencePoint { timeline: 10, value } }
    fn submit(a: &mut Arena<Bytes, ()>, n: u64) -> Submit {
        a.submit_next(|_| Permit::Ready, |_, _| Ok(()), || Ok(point(n))).unwrap()
    }
    #[test]
    fn snapshot_and_exact_offsets() {
        let mut a = make(4); let m = map(1);
        let mut s = vec![5; 13];
        assert_eq!(a.publish(&m, 3, &s, Origin::Producer), Ok(Publication::Owned(1)));
        s.fill(0);
        let mut seen = Vec::new();
        assert_eq!(a.submit_next(|_| Permit::Ready, |u,p| {
            seen.push((p.destination_offset, u.data[p.source_offset..p.source_offset+p.len].to_vec()));
            Ok(())
        }, || Ok(point(1))), Ok(Submit::Submitted(point(1))));
        assert_eq!(seen, vec![(103, vec![5;8]), (111,vec![5;5])]);
        assert_eq!(Arc::strong_count(&m.owner), 3);
        assert_eq!(a.complete(point(1)), Ok(true));
        assert_eq!(Arc::strong_count(&m.owner), 1);
    }
    #[test]
    fn full_is_terminal_without_partial_admission() {
        let mut a=make(3); let m=map(1);
        a.publish(&m,0,&[7;16],Origin::Producer).unwrap();
        assert_eq!(a.publish(&m,0,&[9;16],Origin::Producer),Err(Error::Full));
        assert_eq!(a.used_slots(),2);
        assert_eq!(Arc::strong_count(&m.owner),3);
        assert!(a.is_poisoned());
    }
    #[test]
    fn backend_failure_during_snapshot_admits_no_prefix() {
        let mut a=make(4);let m=map(1);
        a.upload.as_mut().unwrap().fail_at=Some(8);
        assert_eq!(a.publish(&m,0,&[5;16],Origin::Producer),Err(Error::Allocation));
        assert_eq!(a.used_slots(),0);assert_eq!(Arc::strong_count(&m.owner),1);
    }
    #[test]
    fn ring_wrap_only_after_copy_fence() {
        let mut a=make(3);let m=map(1);
        a.publish(&m,0,&[7;16],Origin::Producer).unwrap();
        assert_eq!(submit(&mut a,3),Submit::Submitted(point(3)));
        a.publish(&m,16,&[8;8],Origin::Layer).unwrap();
        assert_eq!(submit(&mut a,4),Submit::Busy);
        assert_eq!(a.complete(point(2)),Ok(false));assert_eq!(a.used_slots(),3);
        assert_eq!(a.complete(point(3)),Ok(true));assert_eq!(a.used_slots(),1);
        a.publish(&m,24,&[9;8],Origin::Layer).unwrap();
        assert_eq!(submit(&mut a,4),Submit::Submitted(point(4)));a.complete(point(4)).unwrap();
        assert_eq!(submit(&mut a,5),Submit::Submitted(point(5)));a.complete(point(5)).unwrap();
        assert_eq!(a.used_slots(),0);assert_eq!(Arc::strong_count(&m.owner),1);
    }
    #[test]
    fn permit_blocks_whole_publication_before_record() {
        let mut a=make(4);let m=map(1);
        a.publish(&m,0,&[5;16],Origin::Producer).unwrap();
        assert_eq!(a.submit_next(|p|if p.source_offset==8{Permit::Wait}else{Permit::Ready},
            |_,_|panic!("recorded while blocked"),||panic!("signaled while blocked")),Ok(Submit::Blocked));
        assert_eq!(a.used_slots(),2);
        assert_eq!(a.submit_next(|_|Permit::Stale,|_,_|panic!(),||panic!()),Err(Error::StaleMapping));
    }
    #[test]
    fn heap_four_and_five_not_equivalent() {
        let mut a=make(4);let m4=map(4);let m5=map(5);
        assert_eq!(a.publish(&m4,0,&[5;4],Origin::Producer),Ok(Publication::ExcludedGpu));
        assert_eq!(a.publish(&m5,0,&[5;4],Origin::InstanceLists),Ok(Publication::Owned(1)));
        assert_eq!(a.publish(&m5,4,&[6;4],Origin::Producer),Err(Error::WrongProducer));
    }
    #[test]
    fn signal_failure_holds_owner_even_if_arena_dropped() {
        let mut a=make(2);let m=map(1);
        a.publish(&m,0,&[7;8],Origin::Producer).unwrap();
        assert_eq!(a.submit_next(|_|Permit::Ready,|_,_|Ok(()),||Err(Error::SignalFailed)),Err(Error::SignalFailed));
        assert_eq!(a.complete(point(1)),Err(Error::Poisoned));
        assert_eq!(a.used_slots(),1);drop(a);assert_eq!(Arc::strong_count(&m.owner),2);
    }
    #[test]
    fn removed_device_is_not_completion() {
        let mut a=make(2);let m=map(1);
        a.publish(&m,0,&[7;8],Origin::Producer).unwrap();
        submit(&mut a,1);
        assert_eq!(a.complete(point(u64::MAX)),Err(Error::InvalidCompletion));
        assert_eq!(a.used_slots(),1);
    }
    #[test]
    fn extent_and_destination_overflow_fail_before_copy() {
        let mut a=make(2);let mut m=map(1);m.destination_offset=u64::MAX-1;
        assert_eq!(a.publish(&m,1,&[7;8],Origin::Producer),Err(Error::InvalidRange));
        assert_eq!(a.used_slots(),0);
    }
}
