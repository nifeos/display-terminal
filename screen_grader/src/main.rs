//! Replays every recording through `ghostty_terminal` at 80x24 and compares each graded screen
//! with the expected one. Exits 0 only when the screens that differ are exactly the known misses.

mod recording;
mod reference;

use ghostty_terminal::{Allocator, Terminal};
use recording::Event;
use reference::{COLUMNS, ROWS, Session};
use std::alloc::System;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

/// A screen that differs from the expected one: recording, checkpoint or vttest screen, reason.
type KnownMiss = (&'static str, &'static str, &'static str);

const KNOWN_MISSES: &[KnownMiss] = &[(
    "less",
    "0",
    "less writes 80 characters, then erases to the end of the line while the wrap is pending; \
     the library erases column 80, as xterm does, and the engine that made the reference keeps it",
)];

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

/// The labels of the graded screens of one session, each with whether it matches.
fn grade(directory: &Path, session: &Session) -> Result<Vec<(String, bool)>, String> {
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
        .map(|((i, label), want)| (label, got[i] == want))
        .collect())
}

/// The lines about the screens that differ, and whether they are exactly the known ones.
fn verdict(known: &[KnownMiss], misses: &[(String, String)]) -> (Vec<String>, bool) {
    let mut lines = Vec::new();
    let mut exact = true;
    for (name, label) in misses {
        match known.iter().find(|k| k.0 == name && k.1 == label) {
            Some((.., reason)) => lines.push(format!("known miss: {name} {label}: {reason}")),
            None => {
                lines.push(format!("UNEXPECTED miss: {name} {label}"));
                exact = false;
            }
        }
    }
    for &(name, label, _) in known {
        if !misses.iter().any(|(n, l)| n == name && l == label) {
            lines.push(format!(
                "UNEXPECTED match: {name} {label} is listed as a miss"
            ));
            exact = false;
        }
    }
    (lines, exact)
}

/// Refuses a recording that no session names, the first by name when there are several.
fn refuse_unnamed(directory: &Path, sessions: &[Session]) -> Result<(), String> {
    let failed = |error| format!("{}: {error}", directory.display());
    let mut unnamed = Vec::new();
    for entry in fs::read_dir(directory).map_err(failed)? {
        let file = entry.map_err(failed)?.file_name();
        let file = file.to_string_lossy();
        if let Some(name) = file.strip_suffix(".rec")
            && !sessions.iter().any(|session| session.name == name)
        {
            unnamed.push(file.into_owned());
        }
    }
    match unnamed.into_iter().min() {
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
        let missed: Vec<String> = screens
            .into_iter()
            .filter_map(|(label, matches)| (!matches).then_some(label))
            .collect();
        let right = graded - missed.len();
        let name = session.name;
        println!("| {name} | {right} | {graded} | {} |", missed.join(", "));
        let total = &mut totals[usize::from(session.vttest)];
        *total = (total.0 + right, total.1 + graded);
        misses.extend(missed.into_iter().map(|label| (name.clone(), label)));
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
        let known: &[KnownMiss] = &[("a", "0", "why")];
        let miss = |name: &str| (name.to_string(), "0".to_string());
        assert!(verdict(known, &[miss("a")]).1);
        let (lines, exact) = verdict(known, &[miss("a"), miss("b")]);
        assert!(!exact);
        assert_eq!(lines[1], "UNEXPECTED miss: b 0");
        let (lines, exact) = verdict(known, &[]);
        assert!(!exact);
        assert_eq!(lines, ["UNEXPECTED match: a 0 is listed as a miss"]);
    }
}
