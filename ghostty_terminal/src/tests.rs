extern crate std;

use super::*;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::{alloc::System, boxed::Box, string::String, vec::Vec};

/// The system allocator, counting the live bytes and the refusals, and refusing when told to.
#[derive(Default)]
struct Counting {
    live: AtomicUsize,
    refuse: AtomicBool,
    /// The allocations to go until one is refused, itself included, or zero.
    countdown: AtomicUsize,
    /// Whether that one starts refusing all of them.
    from_then_on: AtomicBool,
    refusals: AtomicUsize,
}

// SAFETY: every block comes from `System` and goes back to it with the same layout.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let countdown = self.countdown.load(Relaxed);
        self.countdown.store(countdown.saturating_sub(1), Relaxed);
        if countdown == 1 && self.from_then_on.load(Relaxed) {
            self.refuse.store(true, Relaxed);
        }
        if countdown == 1 || self.refuse.load(Relaxed) {
            self.refusals.fetch_add(1, Relaxed);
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

/// The text of every cell of a new screen, by row, after checking the order of the walk.
fn text(terminal: &mut Terminal<'_>) -> Vec<Vec<String>> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    terminal
        .screen()
        .unwrap()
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
    assert_eq!(
        text(&mut terminal),
        [
            ["a", "b", "", ""],
            ["e\u{301}", "f", "", ""],
            ["", "", "", ""]
        ]
    );
    assert!(!terminal.processing_failed());
}

#[test]
fn a_second_screen_shows_the_new_row_and_the_others() {
    let allocator = Allocator::new(heap());
    let mut terminal = Terminal::new(&allocator, 2, 3).unwrap();
    terminal.write(b"ab\r\ncd\r\nef");
    assert_eq!(text(&mut terminal), [["a", "b"], ["c", "d"], ["e", "f"]]);
    terminal.write(b"\x1b[2;1Hxy");
    assert_eq!(text(&mut terminal), [["a", "b"], ["x", "y"], ["e", "f"]]);
}

#[test]
fn a_new_terminal_shows_its_own_blank_screen() {
    let allocator = Allocator::new(heap());
    let mut old = Terminal::new(&allocator, 2, 1).unwrap();
    old.write(b"ab");
    assert_eq!(text(&mut old), [["a", "b"]]);
    drop(old);
    let mut new = Terminal::new(&allocator, 2, 1).unwrap();
    assert_eq!(text(&mut new), [["", ""]]);
}

#[test]
fn a_resize_changes_the_next_walk_and_zero_is_refused() {
    let allocator = Allocator::new(heap());
    let invalid = Some(Error::Other(ffi::INVALID_VALUE));
    assert_eq!(Terminal::new(&allocator, 0, 1).err(), invalid);
    assert_eq!(Terminal::new(&allocator, 1, 0).err(), invalid);
    let mut terminal = Terminal::new(&allocator, 2, 1).unwrap();
    assert_eq!(text(&mut terminal), [["", ""]]);
    assert_eq!(terminal.resize(0, 1).err(), invalid);
    assert_eq!(terminal.resize(1, 0).err(), invalid);
    terminal.resize(3, 2).unwrap();
    assert_eq!(text(&mut terminal), [["", "", ""], ["", "", ""]]);
}

#[test]
fn the_scrollback_limit_reads_back() {
    let allocator = Allocator::new(heap());
    let mut terminal = Terminal::new(&allocator, 2, 1).unwrap();
    terminal.set_maximum_scrollback_size_bytes(1 << 20).unwrap();
    assert_eq!(terminal.maximum_scrollback_size_bytes(), Ok(Some(1 << 20)));
    terminal
        .set_maximum_scrollback_size_bytes(usize::MAX)
        .unwrap();
    assert_eq!(terminal.maximum_scrollback_size_bytes(), Ok(None));
}

#[test]
fn a_refusing_allocator_gives_out_of_memory() {
    let heap = heap();
    let allocator = Allocator::new(heap);
    let mut terminal = Terminal::new(&allocator, 500, 4).unwrap();
    terminal.write(b"\r\n\r\n\r\n0");
    let mut lines: Vec<String> = ["", "", "", "0"].map(String::from).into();
    let refused = Some(Error::OutOfMemory);

    heap.refuse.store(true, Relaxed);
    assert_eq!(Terminal::new(&allocator, 500, 4).err(), refused);
    assert_eq!(terminal.screen().err(), refused);
    heap.refuse.store(false, Relaxed);

    // Lines with ever more clusters, so that later screens have to allocate, and enough of them
    // that the screen comes to lie across two of the pages of the library. Every row is checked,
    // whether or not it changed since the last screen.
    let mut refusals = 0;
    for number in 1..250 {
        let line = std::format!("{number}{}", "e\u{301}".repeat(number / 10));
        terminal.write(std::format!("\r\n{line}").as_bytes());
        lines.push(line);
        heap.refuse.store(true, Relaxed);
        if let Err(error) = terminal.screen() {
            assert_eq!(Some(error), refused);
            refusals += 1;
        }
        heap.refuse.store(false, Relaxed);
        let shown: Vec<String> = text(&mut terminal).iter().map(|row| row.concat()).collect();
        assert_eq!(shown, lines[lines.len() - 4..]);
    }
    assert_ne!(refusals, 0);
}

#[test]
fn every_allocation_is_freed() {
    let heap = heap();
    let allocator = Allocator::new(heap);
    {
        let mut terminal = Terminal::new(&allocator, 80, 24).unwrap();
        for _ in 0..100 {
            terminal.write("e\u{301} and a line\r\n".as_bytes());
        }
        assert_eq!(text(&mut terminal).len(), 24);
        terminal.resize(40, 12).unwrap();
        assert_eq!(text(&mut terminal).len(), 12);
        assert_ne!(heap.live.load(Relaxed), 0);
    }
    assert_eq!(heap.live.load(Relaxed), 0);
}

/// A terminal of 80 by 24 cells that has taken 100 lines and given a screen.
fn busy<'a>(allocator: &'a Allocator) -> Terminal<'a> {
    let mut terminal = Terminal::new(allocator, 80, 24).unwrap();
    for _ in 0..100 {
        terminal.write("e\u{301} and a line\r\n".as_bytes());
    }
    assert_eq!(text(&mut terminal).len(), 24);
    terminal
}

/// Checks every call on a terminal that refused memory has ended, and drops it, which leaves the
/// memory of the library's terminal taken.
fn only_the_drop_is_left(heap: &Counting, mut terminal: Terminal<'_>) {
    let refused = Error::OutOfMemory;
    assert_eq!(terminal.resize(80, 24), Err(refused));
    assert_eq!(terminal.resize(0, 1), Err(refused));
    assert_eq!(terminal.screen().err(), Some(refused));
    assert_eq!(
        terminal.set_maximum_scrollback_size_bytes(1 << 20),
        Err(refused)
    );
    assert_eq!(terminal.maximum_scrollback_size_bytes(), Err(refused));
    terminal.write(b"more\r\n");
    assert!(terminal.processing_failed());
    drop(terminal);
    assert_ne!(heap.live.load(Relaxed), 0);
}

#[test]
fn a_refused_resize_leaves_only_the_drop() {
    for from_then_on in [false, true] {
        for nth in 1.. {
            let heap = heap();
            let allocator = Allocator::new(heap);
            let mut terminal = busy(&allocator);
            heap.from_then_on.store(from_then_on, Relaxed);
            heap.countdown.store(nth, Relaxed);
            let result = terminal.resize(60, 24);
            heap.countdown.store(0, Relaxed);
            heap.refuse.store(false, Relaxed);
            if heap.refusals.load(Relaxed) == 0 {
                assert_eq!(result, Ok(()));
                assert!(nth > 1, "the resize met no refusal");
                break;
            }
            assert_eq!(result, Err(Error::OutOfMemory), "allocation {nth}");
            only_the_drop_is_left(heap, terminal);
        }
    }
}

#[test]
fn a_refused_write_leaves_only_the_drop() {
    let heap = heap();
    let allocator = Allocator::new(heap);
    let mut terminal = busy(&allocator);
    heap.refuse.store(true, Relaxed);
    // A write that takes memory: a switch to the alternate screen.
    terminal.write(b"\x1b[?1049h");
    heap.refuse.store(false, Relaxed);
    only_the_drop_is_left(heap, terminal);
}

#[test]
fn other_refusals_end_nothing() {
    let heap = heap();
    let allocator = Allocator::new(heap);
    let mut terminal = Terminal::new(&allocator, 2, 1).unwrap();
    let mut other = Terminal::new(&allocator, 2, 1).unwrap();

    heap.refuse.store(true, Relaxed);
    assert_eq!(terminal.screen().err(), Some(Error::OutOfMemory));
    heap.refuse.store(false, Relaxed);
    terminal.write(b"a");
    assert_eq!(text(&mut terminal), [["a", ""]]);

    heap.refuse.store(true, Relaxed);
    other.write(b"\x1b[?1049h");
    heap.refuse.store(false, Relaxed);
    assert_eq!(other.screen().err(), Some(Error::OutOfMemory));
    terminal.write(b"b");
    assert_eq!(text(&mut terminal), [["a", "b"]]);
}

#[test]
fn the_column_after_a_wide_character_is_empty() {
    let allocator = Allocator::new(heap());
    let mut terminal = Terminal::new(&allocator, 5, 1).unwrap();
    terminal.write("a\u{4e2d}b".as_bytes());
    assert_eq!(text(&mut terminal), [["a", "\u{4e2d}", "x", "b", ""]]);
}
