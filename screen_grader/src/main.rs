//! Replays every recording through `ghostty_terminal` at 80x24 and compares each graded screen
//! with the expected one. Exits 0 only when the screens that differ are exactly the known misses.

extern crate alloc;

mod recording;
mod reference;

use ghostty_terminal::{Allocator, Terminal};
use recording::Event;
use reference::{COLUMNS, ROWS, Session};
use std::alloc::System;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

/// The rows of a screen that differ from the expected one: each row number from 0 and the text that
/// the library gave. A screen that matches has none.
type Rows = Vec<(usize, String)>;

/// A screen that is known to differ from the expected one, in exactly these rows.
struct KnownMiss {
    recording: &'static str,
    /// The checkpoint, or the number of the vttest screen.
    checkpoint: &'static str,
    rows: &'static [(usize, &'static str)],
    reason: &'static str,
}

const KNOWN_MISSES: &[KnownMiss] = &[KnownMiss {
    recording: "less",
    checkpoint: "0",
    rows: &[(
        23,
        "/folders/k8/vfxgc_cs5l52g36064xt6n8r0000gn/T/vt-replay-record-56321/vt_sample.r",
    )],
    reason: "less writes 80 characters, then erases to the end of the line while the wrap is \
             pending; the library erases column 80, as xterm does, and the engine that made the \
             reference keeps it",
}];

impl KnownMiss {
    /// Whether this entry lists this screen with exactly these differing rows.
    fn lists(&self, name: &str, label: &str, rows: &Rows) -> bool {
        let got = rows.iter().map(|(row, text)| (*row, text.as_str()));
        self.recording == name && self.checkpoint == label && self.rows.iter().copied().eq(got)
    }
}

/// The rows of the screen at every checkpoint of a recording.
fn replay(recording: &[u8]) -> Result<Vec<Vec<String>>, String> {
    let events = recording::events(recording)?;
    let allocator = Allocator::new(&System);
    let failed = |error| format!("the library: {error:?}");
    let mut terminal = Terminal::new(&allocator, COLUMNS, ROWS).map_err(failed)?;
    let mut screens = Vec::new();
    for event in events {
        match event {
            Event::Output(bytes) => terminal.write(bytes),
            Event::Keystroke => {
                // A recording may switch to 132 columns, so a row takes what the walk gives.
                let mut rows: Vec<String> = Vec::new();
                let mut screen = terminal.screen().map_err(failed)?;
                screen
                    .walk(|_, column, text| {
                        if column == 0 {
                            rows.push(String::new());
                        }
                        if let Some(row) = rows.last_mut() {
                            row.push_str(if text.is_empty() { " " } else { text });
                        }
                    })
                    .map_err(failed)?;
                screens.push(rows.iter().map(|row| reference::normalize(row)).collect());
            }
        }
    }
    if terminal.processing_failed() {
        return Err("the library did not process all the output".into());
    }
    Ok(screens)
}

/// Compares two screens row by row. A row that only one of them has differs.
fn differing_rows(got: &[String], want: &[String]) -> Rows {
    (0..got.len().max(want.len()))
        .filter(|&row| got.get(row) != want.get(row))
        .map(|row| (row, got.get(row).map_or("(no such row)", |r| r).to_string()))
        .collect()
}

/// The labels of the graded screens of one session, each with its differing rows.
fn grade(directory: &Path, session: &Session) -> Result<Vec<(String, Rows)>, String> {
    let name = &session.name;
    let read = |file: String| {
        let path = directory.join(file);
        fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))
    };
    let got = replay(&read(format!("{name}.rec"))?).map_err(|e| format!("{name}: {e}"))?;
    let want = String::from_utf8(read(format!("{name}.expected.txt"))?)
        .map_err(|_| format!("{name}: the expected screens are not UTF-8"))?;
    let want = reference::screens(&want).map_err(|e| format!("{name}: {e}"))?;
    if got.len() != session.checkpoints {
        return Err(format!(
            "{name}: the manifest has {} checkpoints, the recording {}",
            session.checkpoints,
            got.len()
        ));
    }
    let graded: Vec<_> = (0..session.checkpoints)
        .filter_map(|i| session.label(i).map(|label| (i, label)))
        .collect();
    if graded.len() != want.len() {
        return Err(format!(
            "{name}: {} screens are graded, {} are expected",
            graded.len(),
            want.len()
        ));
    }
    Ok(graded
        .into_iter()
        .zip(want)
        .map(|((i, label), want)| (label, differing_rows(&got[i], &want)))
        .collect())
}

/// The lines about the screens that differ, and whether they are exactly the known ones.
fn verdict(known: &[KnownMiss], misses: &[(String, String, Rows)]) -> (Vec<String>, bool) {
    let mut lines = Vec::new();
    let mut exact = true;
    for (name, label, rows) in misses {
        match known.iter().find(|k| k.lists(name, label, rows)) {
            Some(k) => lines.push(format!("known miss: {name} {label}: {}", k.reason)),
            None => {
                lines.push(format!("UNEXPECTED miss: {name} {label}"));
                lines.extend(
                    rows.iter()
                        .map(|(row, text)| format!("  row {row}: {text:?}")),
                );
                exact = false;
            }
        }
    }
    for k in known {
        if !misses
            .iter()
            .any(|(name, label, rows)| k.lists(name, label, rows))
        {
            lines.push(format!(
                "UNEXPECTED: the listed miss {} {} was not seen as listed",
                k.recording, k.checkpoint
            ));
            exact = false;
        }
    }
    (lines, exact)
}

/// The first recording by name, among these files, that no session names.
fn first_unnamed(files: impl IntoIterator<Item = String>, sessions: &[Session]) -> Option<String> {
    files
        .into_iter()
        .filter(|file| {
            file.strip_suffix(".rec")
                .is_some_and(|name| !sessions.iter().any(|session| session.name == name))
        })
        .min()
}

/// Refuses a recording in the directory that no session names.
fn refuse_unnamed(directory: &Path, sessions: &[Session]) -> Result<(), String> {
    let failed = |error| format!("{}: {error}", directory.display());
    let mut files = Vec::new();
    for entry in fs::read_dir(directory).map_err(failed)? {
        files.push(
            entry
                .map_err(failed)?
                .file_name()
                .to_string_lossy()
                .into_owned(),
        );
    }
    match first_unnamed(files, sessions) {
        Some(file) => Err(format!("{file}: no row in the manifest")),
        None => Ok(()),
    }
}

/// Grades every session and prints the report.
fn run(directory: &Path) -> Result<bool, String> {
    let path = directory.join("manifest.toml");
    let manifest =
        fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut misses = Vec::new();
    // Right and graded, for the census sessions and then the vttest sessions.
    let mut totals = [(0, 0); 2];
    let sessions = reference::sessions(&manifest)?;
    refuse_unnamed(directory, &sessions)?;
    println!("| recording | right | graded | missed |\n|---|---|---|---|");
    for session in sessions {
        let screens = grade(directory, &session)?;
        let graded = screens.len();
        let missed: Vec<_> = screens
            .into_iter()
            .filter(|(_, rows)| !rows.is_empty())
            .collect();
        let right = graded - missed.len();
        let name = session.name;
        let labels: Vec<&str> = missed.iter().map(|(label, _)| label.as_str()).collect();
        println!("| {name} | {right} | {graded} | {} |", labels.join(", "));
        let total = &mut totals[usize::from(session.vttest)];
        *total = (total.0 + right, total.1 + graded);
        misses.extend(
            missed
                .into_iter()
                .map(|(label, rows)| (name.clone(), label, rows)),
        );
    }
    println!("\ncensus {} of {}", totals[0].0, totals[0].1);
    println!("vttest {} of {}", totals[1].0, totals[1].1);
    let (lines, exact) = verdict(KNOWN_MISSES, &misses);
    for line in lines {
        println!("{line}");
    }
    Ok(exact)
}

fn main() -> ExitCode {
    let mut arguments = std::env::args_os().skip(1);
    let (Some(directory), None) = (arguments.next(), arguments.next()) else {
        eprintln!("usage: screen_grader <recordings directory>");
        return ExitCode::from(2);
    };
    match run(Path::new(&directory)) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(message) => {
            eprintln!("screen_grader: {message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passes_only_with_exactly_the_known_misses() {
        let known = &[KnownMiss {
            recording: "a",
            checkpoint: "0",
            rows: &[(1, "x")],
            reason: "why",
        }];
        let miss = |name: &str, row, text: &str| {
            (
                name.to_string(),
                "0".to_string(),
                vec![(row, text.to_string())],
            )
        };
        assert!(verdict(known, &[miss("a", 1, "x")]).1);
        for other in [miss("a", 2, "x"), miss("a", 1, "y")] {
            assert!(!verdict(known, &[other]).1);
        }
        let (lines, exact) = verdict(known, &[miss("a", 1, "x"), miss("b", 1, "x")]);
        assert!(!exact);
        assert_eq!(lines[1..], ["UNEXPECTED miss: b 0", "  row 1: \"x\""]);
        let unseen = "UNEXPECTED: the listed miss a 0 was not seen as listed";
        let (lines, exact) = verdict(known, &[]);
        assert!(!exact);
        assert_eq!(lines, [unseen]);
        let entry = |rows| KnownMiss {
            recording: "a",
            checkpoint: "0",
            rows,
            reason: "why",
        };
        let stale = &[entry(&[(2, "stale")]), entry(&[(1, "x")])];
        let (lines, exact) = verdict(stale, &[miss("a", 1, "x")]);
        assert!(!exact);
        assert_eq!(lines[1..], [unseen]);
    }

    #[test]
    fn a_row_that_only_one_screen_has_differs() {
        let one = ["a".to_string()];
        let two = ["a".to_string(), String::new()];
        assert_eq!(differing_rows(&two, &two), []);
        assert_eq!(differing_rows(&two, &one), [(1, String::new())]);
        assert_eq!(differing_rows(&one, &two), [(1, "(no such row)".into())]);
    }

    #[test]
    fn finds_a_recording_without_a_row() {
        let sessions = reference::sessions("[sessions.a]\nkind = \"census\"\n").unwrap();
        let files = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        let named = files(&["a.rec", "a.expected.txt", "manifest.toml"]);
        assert_eq!(first_unnamed(named, &sessions), None);
        let unnamed = files(&["c.rec", "a.rec", "b.rec"]);
        assert_eq!(first_unnamed(unnamed, &sessions), Some("b.rec".into()));
    }
}
