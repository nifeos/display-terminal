//! The heap under measurement: `memory_region_heap` over an arena from the system, with a count
//! of what passes through it.

use core::alloc::{GlobalAlloc, Layout};
use core::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use memory_address_kinds::VirtualCpuAddress;
use memory_region_heap::{MemoryRegionHeap, PageSource, Refusal};
use std::alloc::System;

const PAGE_BYTES: usize = 4096;

/// The arena is there whole, so a page needs no work.
struct MappedPages;

impl PageSource for MappedPages {
    fn map_page(&mut self, _: VirtualCpuAddress) -> Result<(), Refusal> {
        Ok(())
    }
}

/// A heap that counts. A size counts as the caller gave it.
pub struct CountingHeap {
    heap: MemoryRegionHeap<MappedPages>,
    at_refusal: fn(),
    pub allocations: AtomicUsize,
    live_size_bytes: AtomicUsize,
    pub peak_live_size_bytes: AtomicUsize,
    pub largest_request_size_bytes: AtomicUsize,
    refusals: AtomicUsize,
}

impl CountingHeap {
    /// A heap capped at `arena_size_bytes`, which calls `at_refusal` before it returns null. The
    /// arena is never freed, because the heap must live as long as what is allocated from it.
    pub fn new(arena_size_bytes: usize, at_refusal: fn()) -> Self {
        let layout =
            Layout::from_size_align(arena_size_bytes, PAGE_BYTES).expect("the arena layout");
        // SAFETY: the layout is not empty, because no caller asks for an empty arena.
        let arena = unsafe { System.alloc(layout) };
        assert!(!arena.is_null(), "no arena of {arena_size_bytes} bytes");
        let heap = MemoryRegionHeap::with_source(MappedPages);
        let base = VirtualCpuAddress::new(arena.expose_provenance() as u64);
        heap.initialize_source(base, arena_size_bytes as u64)
            .expect("wiring the heap");
        CountingHeap {
            heap,
            at_refusal,
            allocations: AtomicUsize::new(0),
            live_size_bytes: AtomicUsize::new(0),
            peak_live_size_bytes: AtomicUsize::new(0),
            largest_request_size_bytes: AtomicUsize::new(0),
            refusals: AtomicUsize::new(0),
        }
    }

    pub fn committed_size_bytes(&self) -> u64 {
        self.heap.committed_size_bytes()
    }
}

// SAFETY: every block comes from `heap`, with the caller's layout, or is null.
unsafe impl GlobalAlloc for CountingHeap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        self.allocations.fetch_add(1, Relaxed);
        self.largest_request_size_bytes
            .fetch_max(layout.size(), Relaxed);
        // SAFETY: the caller's contract.
        let block = unsafe { self.heap.alloc(layout) };
        if block.is_null() {
            self.refusals.fetch_add(1, Relaxed);
            (self.at_refusal)();
        } else {
            let live_size_bytes =
                self.live_size_bytes.fetch_add(layout.size(), Relaxed) + layout.size();
            self.peak_live_size_bytes
                .fetch_max(live_size_bytes, Relaxed);
        }
        block
    }

    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        self.live_size_bytes.fetch_sub(layout.size(), Relaxed);
        // SAFETY: the caller's contract.
        unsafe { self.heap.dealloc(block, layout) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_what_passes_through_and_what_it_refuses() {
        let heap = CountingHeap::new(1 << 16, || {});
        let small = Layout::from_size_align(100, 8).unwrap();
        let large = Layout::from_size_align(1000, 8).unwrap();
        // SAFETY: neither layout is empty.
        let (first, second) = unsafe { (heap.alloc(small), heap.alloc(large)) };
        assert!(!first.is_null() && !second.is_null());
        // SAFETY: `second` came from this heap with this layout.
        unsafe { heap.dealloc(second, large) };
        assert_eq!(heap.peak_live_size_bytes.load(Relaxed), 1100);
        assert_eq!(heap.live_size_bytes.load(Relaxed), 100);
        assert_eq!(heap.largest_request_size_bytes.load(Relaxed), 1000);
        assert_eq!(heap.allocations.load(Relaxed), 2);
        let over = Layout::from_size_align(1 << 20, 8).unwrap();
        // SAFETY: the layout is not empty.
        assert!(unsafe { heap.alloc(over) }.is_null());
        assert_eq!(heap.refusals.load(Relaxed), 1);
    }
}
