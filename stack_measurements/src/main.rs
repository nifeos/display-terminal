//! Measures how much stack each call of libghostty-vt takes, and prints the figures as Markdown.
//! It is a static Linux program built for a bare target, so the library is the one for that target.

#![no_std]
#![no_main]

extern crate alloc;

#[path = "../../heap_measurements/src/flood.rs"]
mod flood;
mod machine;
mod meter;
#[path = "../../screen_grader/src/recording.rs"]
mod recording;

use alloc::vec;
use core::cell::UnsafeCell;
use core::fmt::{self, Debug, Write};
use core::hint::black_box;
use flood::Flood;
use ghostty_terminal::{Allocator, Terminal};
use memory_address_kinds::VirtualCpuAddress;
use memory_region_heap::{MemoryRegionHeap, PageSource, Refusal};
use meter::measure_stack_size_bytes;
use recording::Event;

macro_rules! recordings {
    ($($name:literal),*) => {
        [$(($name, include_bytes!(concat!("../../recordings/", $name, ".rec")).as_slice())),*]
    };
}

/// In the order of their file names, which the hash and the notes depend on.
const RECORDINGS: [(&str, &[u8]); 13] = recordings!(
    "emacs",
    "htop",
    "less",
    "mc",
    "nano",
    "ncurses-test",
    "nvim",
    "tmux",
    "top",
    "vim",
    "vttest-1",
    "vttest-2",
    "vttest-8"
);
const FLOODS: [(&str, Flood); 4] = [
    ("flood plain", Flood::Plain),
    ("flood color", Flood::Color),
    ("flood marks", Flood::Marks),
    ("flood mixed", Flood::Mixed),
];
const ARENA_SIZE_BYTES: usize = 32 << 20;
const FLOOD_SIZE_BYTES: usize = 1 << 20;
/// What the call that checks the meter writes.
const KNOWN_SIZE_BYTES: usize = 40_000;
const HASH_SEED: u64 = 0xcbf2_9ce4_8422_2325;
const TARGET: &str = if cfg!(target_arch = "x86_64") {
    "x86_64"
} else if cfg!(target_arch = "aarch64") {
    "aarch64"
} else {
    "riscv64"
};

/// The arena is there whole, so a page needs no work.
struct MappedPages;

impl PageSource for MappedPages {
    fn map_page(&mut self, _: VirtualCpuAddress) -> Result<(), Refusal> {
        Ok(())
    }
}

#[repr(C, align(4096))]
struct Arena(UnsafeCell<[u8; ARENA_SIZE_BYTES]>);

// SAFETY: there is one thread.
unsafe impl Sync for Arena {}

static ARENA: Arena = Arena(UnsafeCell::new([0; ARENA_SIZE_BYTES]));
// The library takes it through `Allocator`, and `alloc` needs one to be named.
#[global_allocator]
static HEAP: MemoryRegionHeap<MappedPages> = MemoryRegionHeap::with_source(MappedPages);

/// Standard output or standard error.
struct Output(u64);

const STANDARD_OUTPUT: Output = Output(1);
const STANDARD_ERROR: Output = Output(2);

impl Write for Output {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        machine::write(self.0, text.as_bytes());
        Ok(())
    }
}

/// Writes one line to standard error and ends the program with 1.
fn fail(line: fmt::Arguments<'_>) -> ! {
    let mut error = STANDARD_ERROR;
    // The program ends with 1 whether or not the line can be written.
    let _ = writeln!(error, "stack_measurements: {line}");
    machine::exit(1)
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo<'_>) -> ! {
    let (file, line) = info.location().map_or(("", 0), |at| (at.file(), at.line()));
    fail(format_args!("panic at {file}:{line}: {}", info.message()))
}

/// The value, or a line that names the case.
fn or_fail<T, E: Debug>(result: Result<T, E>, case: fmt::Arguments<'_>) -> T {
    result.unwrap_or_else(|error| fail(format_args!("{case}: {error:?}")))
}

/// FNV-1a over one cell, chained from [`HASH_SEED`].
fn hash_cell(hash: u64, row: u16, column: u16, text: &str) -> u64 {
    let position = [row.to_le_bytes(), column.to_le_bytes()];
    position
        .as_flattened()
        .iter()
        .chain(text.as_bytes())
        .fold(hash, |hash, &byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
        })
}

/// One row of the table: the most bytes of stack that one call took.
#[derive(Clone, Copy)]
struct Figure {
    call: &'static str,
    size_bytes: usize,
    note: &'static str,
}

impl Figure {
    fn new(call: &'static str) -> Self {
        Figure {
            call,
            size_bytes: 0,
            note: "",
        }
    }

    /// Keeps the deeper call, and the first one on a tie.
    fn add(&mut self, size_bytes: usize, note: &'static str) {
        if size_bytes > self.size_bytes {
            self.size_bytes = size_bytes;
            self.note = note;
        }
    }
}

type Grid = (u16, u16);

fn new_terminal(allocator: &Allocator, (columns, rows): Grid) -> Terminal<'_> {
    or_fail(
        Terminal::new(allocator, columns, rows),
        format_args!("create at {columns}x{rows}"),
    )
}

/// The figures of `write`, `screen` and `walk` over every recording, and the hash of the screens.
fn replay(allocator: &Allocator, grid: Grid) -> ([Figure; 3], u64) {
    let mut figures = ["write", "screen", "walk"].map(Figure::new);
    let [write, screen, walk] = &mut figures;
    let mut hash = HASH_SEED;
    for (name, bytes) in RECORDINGS {
        let (columns, rows) = grid;
        let case = format_args!("recording {name} at {columns}x{rows}");
        let events = or_fail(recording::events(bytes), case);
        let mut terminal = new_terminal(allocator, grid);
        for event in events {
            match event {
                Event::Output(bytes) => {
                    write.add(measure_stack_size_bytes(|| terminal.write(bytes)), name);
                }
                Event::Keystroke => {
                    let mut read = None;
                    let size_bytes = measure_stack_size_bytes(|| read = Some(terminal.screen()));
                    screen.add(size_bytes, name);
                    // The call ran, so there is a result.
                    let mut read = or_fail(read.unwrap(), case);
                    let mut walked = Ok(());
                    let size_bytes = measure_stack_size_bytes(|| {
                        walked = read.walk(|row, column, text| {
                            hash = hash_cell(hash, row, column, text);
                        });
                    });
                    walk.add(size_bytes, name);
                    or_fail(walked, case);
                }
            }
        }
        if terminal.processing_failed() {
            fail(format_args!("{case}: processing failed"));
        }
    }
    (figures, hash)
}

/// Writes one fill of the flood to the terminal, and gives the bytes of stack that the write took.
fn write_flood(terminal: &mut Terminal<'_>, flood: Flood, case: fmt::Arguments<'_>) -> usize {
    let mut buffer = vec![0; FLOOD_SIZE_BYTES];
    let length_bytes = flood.fill(&mut 0, &mut buffer);
    let size_bytes = measure_stack_size_bytes(|| terminal.write(&buffer[..length_bytes]));
    // Gives the error that ended the terminal, so that a full heap is not printed as a figure.
    or_fail(terminal.maximum_scrollback_size_bytes(), case);
    size_bytes
}

/// The rows of one grid, in the order of the table, and the hash of its screens.
fn measure_grid(allocator: &Allocator, grid: Grid, other: Grid) -> ([Figure; 9], u64) {
    let (columns, rows) = grid;
    let mut create = Figure::new("create");
    let mut terminal = None;
    let size_bytes = measure_stack_size_bytes(|| {
        terminal = Some(Terminal::new(allocator, columns, rows));
    });
    create.add(size_bytes, "");
    // The call ran, so there is a result.
    let terminal = or_fail(
        terminal.unwrap(),
        format_args!("create at {columns}x{rows}"),
    );
    drop(terminal);

    let ([write, screen, walk], hash) = replay(allocator, grid);

    let case = format_args!("resize and back at {columns}x{rows}");
    let mut terminal = new_terminal(allocator, grid);
    write_flood(&mut terminal, Flood::Plain, case);
    let mut resized = Ok(());
    let size_bytes = measure_stack_size_bytes(|| {
        resized = terminal
            .resize(other.0, other.1)
            .and_then(|()| terminal.resize(columns, rows));
    });
    or_fail(resized, case);
    let mut resize = Figure::new("resize and back");
    resize.add(size_bytes, "");
    drop(terminal);

    let floods = FLOODS.map(|(call, flood)| {
        let mut terminal = new_terminal(allocator, grid);
        let case = format_args!("{call} at {columns}x{rows}");
        let size_bytes = write_flood(&mut terminal, flood, case);
        let mut figure = Figure::new(call);
        figure.add(size_bytes, "");
        if terminal.processing_failed() {
            figure.note = "not processed";
        }
        figure
    });
    let [plain, color, marks, mixed] = floods;
    let figures = [
        create, write, screen, walk, resize, plain, color, marks, mixed,
    ];
    (figures, hash)
}

fn print(grid: Grid, figures: &[Figure]) {
    let mut output = STANDARD_OUTPUT;
    for figure in figures {
        // `write_str` never gives an error.
        let _ = writeln!(
            output,
            "| {}x{} | {} | {} | {} |",
            grid.0, grid.1, figure.call, figure.size_bytes, figure.note
        );
    }
}

extern "C" fn main() -> ! {
    meter::prepare();
    let size_bytes = measure_stack_size_bytes(|| {
        let mut known = [0u8; KNOWN_SIZE_BYTES];
        black_box(&mut known);
    });
    if !(KNOWN_SIZE_BYTES..=KNOWN_SIZE_BYTES + 1000).contains(&size_bytes) {
        fail(format_args!(
            "meter: a call that writes {KNOWN_SIZE_BYTES} bytes measured {size_bytes}"
        ));
    }

    let base = VirtualCpuAddress::new(ARENA.0.get().expose_provenance() as u64);
    or_fail(
        HEAP.initialize_source(base, ARENA_SIZE_BYTES as u64),
        format_args!("wiring the heap"),
    );
    let allocator = Allocator::new(&HEAP);
    let (small, large) = ((80, 24), (240, 40));
    let (small_figures, hash) = measure_grid(&allocator, small, large);
    let (large_figures, _) = measure_grid(&allocator, large, small);

    let mut output = STANDARD_OUTPUT;
    // `write_str` never gives an error.
    let _ = writeln!(
        output,
        "# Stack measurements for {TARGET}\n\n\
         `stack_measurements` printed this file, with the library that `pins.toml` pins, built with \
         `--target {TARGET} --mode ReleaseSafe --features render-state`; the figure of `walk` holds \
         the frames of the closure that hashes the cells.\n\n\
         Hash of the screens at 80x24: `{hash:016x}`.\n\n\
         | grid | call | stack in bytes | note |\n|---|---|---|---|"
    );
    print(small, &small_figures);
    print(large, &large_figures);
    machine::exit(0)
}
