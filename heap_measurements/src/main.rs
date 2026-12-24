//! Measures what libghostty-vt takes from its heap, and prints the figures as Markdown.

extern crate alloc;

mod counting_heap;
mod flood;
#[path = "../../screen_grader/src/recording.rs"]
mod recording;

use counting_heap::CountingHeap;
use flood::Flood;
use ghostty_terminal::{Allocator, Error, Terminal};
use recording::Event;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, exit};
use std::sync::{Mutex, atomic::Ordering::Relaxed};

/// Columns and rows.
const GRIDS: [(u16, u16); 3] = [(80, 24), (240, 40), (64, 150)];
const FLOODS: [(&str, Flood); 3] = [
    ("plain", Flood::Plain),
    ("color", Flood::Color),
    ("marks", Flood::Marks),
];
/// `None` leaves the default of the library.
const SCROLLBACK_LIMITS_BYTES: [Option<usize>; 3] = [None, Some(0), Some(4_194_304)];
const FLOOD_BYTES: usize = 20_000_000;
const WRITE_BYTES: usize = 65_536;
const ARENA_BYTES: usize = 64 << 20;
/// The cap that the column `fits 8 MiB` answers for, in a child process.
const CHILD_ARENA_BYTES: usize = 8 << 20;
/// How a child ends at its first refusal.
const REFUSED_STATUS: i32 = 3;

/// The name of the case that is running, for the line at a refusal.
static CASE: Mutex<String> = Mutex::new(String::new());

enum Work {
    /// One terminal after another on one heap.
    Recordings(Vec<PathBuf>),
    Flood {
        grid: (u16, u16),
        maximum_scrollback_size_bytes: Option<usize>,
        flood: Flood,
    },
}

struct Case {
    /// Names the case in an error, and to the child that runs it again.
    name: String,
    /// The first cells of its row.
    row: String,
    work: Work,
}

fn refused_in_parent() {
    let case = CASE.lock().expect("the name of the case");
    eprintln!("heap_measurements: {case}: the heap refused memory");
    exit(1);
}

fn refused_in_child() {
    exit(REFUSED_STATUS);
}

/// A heap for one case, leaked because `Allocator::new` takes it for `'static`.
fn new_heap(arena_size_bytes: usize, at_refusal: fn()) -> &'static CountingHeap {
    Box::leak(Box::new(CountingHeap::new(arena_size_bytes, at_refusal)))
}

fn library_error(error: Error) -> String {
    format!("the library: {error:?}")
}

fn read_screen(terminal: &mut Terminal<'_>) -> Result<(), String> {
    let mut screen = terminal.screen().map_err(library_error)?;
    screen.walk(|_, _, _| {}).map_err(library_error)
}

fn refuse_unprocessed(terminal: &Terminal<'_>) -> Result<(), String> {
    if terminal.processing_failed() {
        return Err("the library did not process all the output".into());
    }
    Ok(())
}

fn replay(allocator: &Allocator, path: &Path) -> Result<(), String> {
    let bytes = fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let events = recording::events(&bytes)?;
    let mut terminal = Terminal::new(allocator, 80, 24).map_err(library_error)?;
    for event in events {
        match event {
            Event::Output(bytes) => terminal.write(bytes),
            Event::Keystroke => read_screen(&mut terminal)?,
        }
    }
    refuse_unprocessed(&terminal)
}

/// Gives the bytes committed at half of a flood, and whether the library processed all of it.
fn run(case: &Case, heap: &'static CountingHeap) -> Result<(u64, bool), String> {
    *CASE.lock().expect("the name of the case") = case.name.clone();
    let allocator = Allocator::new(heap);
    let (mut committed_at_half_bytes, mut processed) = (0, true);
    match &case.work {
        Work::Recordings(paths) => {
            for path in paths {
                replay(&allocator, path)?;
            }
        }
        &Work::Flood {
            grid: (columns, rows),
            maximum_scrollback_size_bytes,
            flood,
        } => {
            let mut terminal = Terminal::new(&allocator, columns, rows).map_err(library_error)?;
            if let Some(maximum_scrollback_size_bytes) = maximum_scrollback_size_bytes {
                terminal
                    .set_maximum_scrollback_size_bytes(maximum_scrollback_size_bytes)
                    .map_err(library_error)?;
            }
            let mut buffer = vec![0; WRITE_BYTES];
            let (mut next, mut written_bytes) = (0, 0);
            for quarter in 1..=4 {
                while written_bytes < FLOOD_BYTES / 4 * quarter {
                    let length_bytes = flood.fill(&mut next, &mut buffer);
                    terminal.write(&buffer[..length_bytes]);
                    written_bytes += length_bytes;
                }
                read_screen(&mut terminal)?;
                if quarter == 2 {
                    committed_at_half_bytes = heap.committed_size_bytes();
                }
            }
            processed = !terminal.processing_failed();
        }
    }
    Ok((committed_at_half_bytes, processed))
}

fn yes_or_no(yes: bool) -> &'static str {
    if yes { "yes" } else { "no" }
}

/// Runs the case again in a child process, under the smaller cap.
fn fits_child_arena(directory: &Path, case: &Case) -> Result<bool, String> {
    let status = std::env::current_exe()
        .and_then(|program| {
            Command::new(program)
                .arg(directory)
                .arg(&case.name)
                .status()
        })
        .map_err(|error| format!("{}: the child: {error}", case.name))?;
    match status.code() {
        Some(0) => Ok(true),
        Some(REFUSED_STATUS) => Ok(false),
        _ => Err(format!("{}: the child ended with {status}", case.name)),
    }
}

/// The paths of the recordings, in the order of their names.
fn recordings(directory: &Path) -> Result<Vec<PathBuf>, String> {
    let failed = |error| format!("{}: {error}", directory.display());
    let mut paths = Vec::new();
    for entry in fs::read_dir(directory).map_err(failed)? {
        let path = entry.map_err(failed)?.path();
        if path.extension().is_some_and(|extension| extension == "rec") {
            paths.push(path);
        }
    }
    if paths.is_empty() {
        return Err(format!("{}: no recording", directory.display()));
    }
    paths.sort_by(|a, b| a.file_stem().cmp(&b.file_stem()));
    Ok(paths)
}

/// The recordings, each alone and then all on one heap.
fn recording_cases(directory: &Path) -> Result<Vec<Case>, String> {
    let paths = recordings(directory)?;
    let mut cases: Vec<Case> = paths
        .iter()
        .map(|path| {
            let name = path.file_stem().unwrap_or_default().to_string_lossy();
            Case {
                name: format!("recording {name}"),
                row: name.into_owned(),
                work: Work::Recordings(vec![path.clone()]),
            }
        })
        .collect();
    cases.push(Case {
        name: "all recordings".into(),
        row: "all".into(),
        work: Work::Recordings(paths),
    });
    Ok(cases)
}

fn flood_cases() -> Vec<Case> {
    let mut cases = Vec::new();
    for (columns, rows) in GRIDS {
        for maximum_scrollback_size_bytes in SCROLLBACK_LIMITS_BYTES {
            let limit =
                maximum_scrollback_size_bytes.map_or("default".into(), |bytes| bytes.to_string());
            for (flood_name, flood) in FLOODS {
                cases.push(Case {
                    name: format!(
                        "{flood_name} flood at {columns}x{rows}, scrollback limit {limit}"
                    ),
                    row: format!("{columns}x{rows} | {limit} | {flood_name}"),
                    work: Work::Flood {
                        grid: (columns, rows),
                        maximum_scrollback_size_bytes,
                        flood,
                    },
                });
            }
        }
    }
    cases
}

/// The rows of the creation table, and the default scrollback limit.
fn measure_creation() -> Result<(Vec<String>, Option<usize>), String> {
    let mut table = Vec::new();
    let mut default_limit_bytes = None;
    for (columns, rows) in GRIDS {
        let name = format!("creation at {columns}x{rows}");
        *CASE.lock().expect("the name of the case") = name.clone();
        let named = |error| format!("{name}: {error}");
        let heap = new_heap(ARENA_BYTES, refused_in_parent);
        let allocator = Allocator::new(heap);
        let mut terminal = Terminal::new(&allocator, columns, rows)
            .map_err(library_error)
            .map_err(named)?;
        terminal.screen().map_err(library_error).map_err(named)?;
        refuse_unprocessed(&terminal).map_err(named)?;
        // The host library takes the pages of a terminal from the system, which leaves only small
        // blocks here.
        if heap.peak_live_size_bytes.load(Relaxed) < 1 << 20 {
            return Err(named(
                "the library does not take its pages from the allocator".into(),
            ));
        }
        default_limit_bytes = terminal
            .maximum_scrollback_size_bytes()
            .map_err(library_error)
            .map_err(named)?;
        table.push(format!(
            "| {columns}x{rows} | {} | {} |",
            heap.peak_live_size_bytes.load(Relaxed),
            heap.committed_size_bytes()
        ));
    }
    Ok((table, default_limit_bytes))
}

fn measure(directory: &Path) -> Result<(), String> {
    let (creation, default_limit_bytes) = measure_creation()?;
    let default_limit = default_limit_bytes.map_or("none".into(), |bytes| format!("{bytes} bytes"));
    println!("# Heap measurements\n");
    println!(
        "`heap_measurements` printed this file, with the library that `pins.toml` pins, built with \
         `--target x86_64 --mode ReleaseSafe --features render-state`.\n"
    );
    println!("Default scrollback limit: {default_limit}. Every size is in bytes.\n");
    println!("## Creation\n");
    println!("| grid | peak live | committed |\n|---|---|---|");
    creation.iter().for_each(|row| println!("{row}"));

    println!("\n## Recordings at 80x24\n");
    println!(
        "| recording | allocations | largest request | peak live | committed | fits 8 MiB |\n\
         |---|---|---|---|---|---|"
    );
    for case in recording_cases(directory)? {
        let heap = new_heap(ARENA_BYTES, refused_in_parent);
        run(&case, heap).map_err(|error| format!("{}: {error}", case.name))?;
        println!(
            "| {} | {} | {} | {} | {} | {} |",
            case.row,
            heap.allocations.load(Relaxed),
            heap.largest_request_size_bytes.load(Relaxed),
            heap.peak_live_size_bytes.load(Relaxed),
            heap.committed_size_bytes(),
            yes_or_no(fits_child_arena(directory, &case)?)
        );
    }

    println!("\n## Floods of {FLOOD_BYTES} bytes\n");
    println!("Each write is one fill of a buffer of {WRITE_BYTES} bytes with whole items.\n");
    println!(
        "| grid | scrollback limit | flood | largest request | peak live | committed at half \
         | committed at the end | processed | fits 8 MiB |\n|---|---|---|---|---|---|---|---|---|"
    );
    for case in flood_cases() {
        let heap = new_heap(ARENA_BYTES, refused_in_parent);
        let (committed_at_half_bytes, processed) =
            run(&case, heap).map_err(|error| format!("{}: {error}", case.name))?;
        println!(
            "| {} | {} | {} | {} | {} | {} | {} |",
            case.row,
            heap.largest_request_size_bytes.load(Relaxed),
            heap.peak_live_size_bytes.load(Relaxed),
            committed_at_half_bytes,
            heap.committed_size_bytes(),
            yes_or_no(processed),
            yes_or_no(fits_child_arena(directory, &case)?)
        );
    }
    Ok(())
}

/// What a child does: the one case, under the smaller cap, with nothing printed.
fn run_child(directory: &Path, name: &str) -> Result<(), String> {
    let mut cases = recording_cases(directory)?;
    cases.extend(flood_cases());
    let case = cases
        .iter()
        .find(|case| case.name == name)
        .ok_or_else(|| format!("{name}: no such case"))?;
    let heap = new_heap(CHILD_ARENA_BYTES, refused_in_child);
    run(case, heap).map_err(|error| format!("{name}: {error}"))?;
    Ok(())
}

fn main() -> ExitCode {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    let result = match arguments.as_slice() {
        [directory] => measure(Path::new(directory)),
        [directory, case] => run_child(Path::new(directory), &case.to_string_lossy()),
        _ => {
            eprintln!("usage: heap_measurements <recordings directory>");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("heap_measurements: {message}");
            ExitCode::FAILURE
        }
    }
}
