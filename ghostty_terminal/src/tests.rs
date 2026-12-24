extern crate std;

use super::*;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::{alloc::System, boxed::Box, string::String, vec::Vec};

/// The system allocator, counting the live bytes, and refusing when told to.
#[derive(Default)]
struct Counting {
    live: AtomicUsize,
    refuse: AtomicBool,
}

// SAFETY: every block comes from `System` and goes back to it with the same layout.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if self.refuse.load(Relaxed) {
            return null_mut();
        }
        self.live.fetch_add(layout.size(), Relaxed);
        // SAFETY: the caller keeps the contract of `GlobalAlloc::alloc`.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, memory: *mut u8, layout: Layout) {
        self.live.fetch_sub(layout.size(), Relaxed);
        // SAFETY: the caller keeps the contract of `GlobalAlloc::dealloc`.
        unsafe { System.dealloc(memory, layout) }
    }
}

/// One for each test, so that tests in parallel do not share it.
fn heap() -> &'static Counting {
    Box::leak(Box::default())
}

/// The text of every cell of the last update, by row, after checking the order of the walk.
fn screen(state: &mut RenderState<'_>) -> Vec<Vec<String>> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    state
        .walk(|row, column, text| {
            if column == 0 {
                rows.push(Vec::new());
            }
            assert_eq!(usize::from(row) + 1, rows.len());
            let cells = rows.last_mut().unwrap();
            assert_eq!(usize::from(column), cells.len());
            cells.push(text.into());
        })
        .unwrap();
    rows
}

#[test]
fn text_is_walked_back() {
    let allocator = Allocator::new(heap());
    let mut terminal = Terminal::new(&allocator, 4, 3).unwrap();
    terminal.write("ab\r\ne\u{301}f".as_bytes());
    let mut state = RenderState::new(&allocator).unwrap();
    state.update(&mut terminal).unwrap();
    assert_eq!(
        screen(&mut state),
        [
            ["a", "b", "", ""],
            ["e\u{301}", "f", "", ""],
            ["", "", "", ""]
        ]
    );
    assert!(!terminal.processing_failed());
}

#[test]
fn a_walk_before_the_first_update_gives_no_cells() {
    let allocator = Allocator::new(heap());
    let mut state = RenderState::new(&allocator).unwrap();
    assert!(screen(&mut state).is_empty());
}

#[test]
fn the_copy_outlasts_writes_and_the_terminal() {
    let allocator = Allocator::new(heap());
    let mut terminal = Terminal::new(&allocator, 2, 1).unwrap();
    let mut state = RenderState::new(&allocator).unwrap();
    terminal.write(b"ab");
    state.update(&mut terminal).unwrap();
    terminal.write(b"\rcd");
    assert_eq!(screen(&mut state), [["a", "b"]]);
    drop(terminal);
    assert_eq!(screen(&mut state), [["a", "b"]]);
}

#[test]
fn a_resize_changes_the_next_walk_and_zero_is_refused() {
    let allocator = Allocator::new(heap());
    let invalid = Some(Error::Other(ffi::INVALID_VALUE));
    assert_eq!(Terminal::new(&allocator, 0, 1).err(), invalid);
    assert_eq!(Terminal::new(&allocator, 1, 0).err(), invalid);
    let mut terminal = Terminal::new(&allocator, 2, 1).unwrap();
    assert_eq!(terminal.resize(0, 1).err(), invalid);
    assert_eq!(terminal.resize(1, 0).err(), invalid);
    terminal.resize(3, 2).unwrap();
    let mut state = RenderState::new(&allocator).unwrap();
    state.update(&mut terminal).unwrap();
    assert_eq!(screen(&mut state), [["", "", ""], ["", "", ""]]);
}

#[test]
fn the_scrollback_limit_reads_back() {
    let allocator = Allocator::new(heap());
    let mut terminal = Terminal::new(&allocator, 2, 1).unwrap();
    terminal.set_scrollback_limit_bytes(1 << 20).unwrap();
    assert_eq!(terminal.scrollback_limit_bytes(), Ok(Some(1 << 20)));
    terminal.set_scrollback_limit_bytes(usize::MAX).unwrap();
    assert_eq!(terminal.scrollback_limit_bytes(), Ok(None));
}

#[test]
fn a_refusing_allocator_gives_out_of_memory() {
    let heap = heap();
    let allocator = Allocator::new(heap);
    let mut terminal = Terminal::new(&allocator, 2, 1).unwrap();
    let mut state = RenderState::new(&allocator).unwrap();
    heap.refuse.store(true, Relaxed);
    let refused = Some(Error::OutOfMemory);
    assert_eq!(Terminal::new(&allocator, 2, 1).err(), refused);
    assert_eq!(RenderState::new(&allocator).err(), refused);
    assert_eq!(state.update(&mut terminal).err(), refused);
    heap.refuse.store(false, Relaxed);
    assert_eq!(state.update(&mut terminal).err(), refused);
    assert_eq!(state.walk(|_, _, _| {}).err(), refused);
}

#[test]
fn every_allocation_is_freed() {
    let heap = heap();
    let allocator = Allocator::new(heap);
    {
        let mut terminal = Terminal::new(&allocator, 80, 24).unwrap();
        let mut state = RenderState::new(&allocator).unwrap();
        for _ in 0..100 {
            terminal.write("e\u{301} and a line\r\n".as_bytes());
        }
        terminal.resize(40, 12).unwrap();
        state.update(&mut terminal).unwrap();
        assert_eq!(screen(&mut state).len(), 12);
        assert_ne!(heap.live.load(Relaxed), 0);
    }
    assert_eq!(heap.live.load(Relaxed), 0);
}
