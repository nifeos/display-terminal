//! The manifest and the expected screens.

pub const COLUMNS: u16 = 80;
pub const ROWS: u16 = 24;

/// The keys of one session's row in the manifest that grading needs.
pub struct Session {
    pub name: String,
    pub checkpoints: usize,
    /// For a vttest session, what each checkpoint shows. Empty for a census session.
    screens: Vec<String>,
    pub vttest: bool,
}

impl Session {
    /// The label of a checkpoint if it is graded. A vttest session grades only numbered screens.
    pub fn label(&self, checkpoint: usize) -> Option<String> {
        if !self.vttest {
            return Some(checkpoint.to_string());
        }
        let label = self.screens.get(checkpoint)?;
        (label.starts_with(|c: char| c.is_ascii_digit()) && label.contains('.'))
            .then(|| label.clone())
    }
}

/// Every session of the manifest, at least one.
pub fn sessions(manifest: &str) -> Result<Vec<Session>, String> {
    let mut rows: Vec<(Session, &str)> = Vec::new();
    for line in manifest.lines() {
        if let Some(name) = line.strip_prefix("[sessions.") {
            let session = Session {
                name: name.trim_end_matches(']').into(),
                checkpoints: 0,
                screens: Vec::new(),
                vttest: false,
            };
            rows.push((session, ""));
        } else if let (Some((session, kind)), Some((key, value))) =
            (rows.last_mut(), line.split_once(" = "))
        {
            match key {
                "kind" => *kind = value,
                "checkpoints" => {
                    session.checkpoints = value
                        .parse()
                        .map_err(|_| format!("{}: bad checkpoints", session.name))?;
                }
                "screens" => {
                    let quoted = value.split('"').skip(1).step_by(2);
                    session.screens = quoted.map(Into::into).collect();
                }
                _ => {}
            }
        }
    }
    if rows.is_empty() {
        return Err("the manifest has no session".into());
    }
    rows.into_iter()
        .map(|(mut session, kind)| {
            session.vttest = match kind {
                "\"census\"" => false,
                "\"vttest\"" => true,
                _ => return Err(format!("{}: unknown kind", session.name)),
            };
            if session.vttest && session.screens.len() != session.checkpoints {
                return Err(format!("{}: screens and checkpoints differ", session.name));
            }
            Ok(session)
        })
        .collect()
}

/// A row as it is compared: control characters as blanks, no trailing blanks.
pub fn normalize(row: &str) -> String {
    let row: String = row
        .chars()
        .map(|c| if c.is_ascii_control() { ' ' } else { c })
        .collect();
    row.trim_end().into()
}

/// The screens of an expected file, each of [`ROWS`] rows. Refuses text below the last row.
pub fn screens(text: &str) -> Result<Vec<Vec<String>>, &'static str> {
    let mut screens: Vec<Vec<String>> = Vec::new();
    for line in text.split('\n') {
        if line.starts_with("@ checkpoint ") {
            screens.push(Vec::new());
        } else if let Some(screen) = screens.last_mut() {
            let row = normalize(line);
            if screen.len() < usize::from(ROWS) {
                screen.push(row);
            } else if !row.is_empty() {
                return Err("an expected screen has text below its last row");
            }
        }
    }
    for screen in &mut screens {
        screen.resize(ROWS.into(), String::new());
    }
    Ok(screens)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_three_kinds_of_row() {
        let manifest = "[sessions.a]\nkind = \"census\"\ncheckpoints = 2\n\
            [sessions.b]\nkind = \"vttest\"\ncheckpoints = 3\n\
            screens = [\"menu\", \"1.1\", \"skip\"]\n";
        let sessions = sessions(manifest).unwrap();
        let labels = |s: &Session| (0..s.checkpoints).map(|i| s.label(i)).collect::<Vec<_>>();
        assert_eq!(labels(&sessions[0]), [Some("0".into()), Some("1".into())]);
        assert_eq!(labels(&sessions[1]), [None, Some("1.1".into()), None]);
    }

    #[test]
    fn refuses_text_below_the_last_row() {
        let full = format!("@ checkpoint 0\n{}", "row\n".repeat(ROWS.into()));
        assert!(screens(&format!("{full}\n")).is_ok());
        assert!(screens(&format!("{full}more\n")).is_err());
    }

    #[test]
    fn refuses_a_manifest_that_could_grade_nothing() {
        assert!(sessions("# no session\n").is_err());
        assert!(sessions("[sessions.a]\ncheckpoints = 1\n").is_err());
        assert!(sessions("[sessions.a]\nkind = \"vttest\"\ncheckpoints = 1\n").is_err());
    }
}
