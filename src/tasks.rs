//! Tasks: one TOML file each. Built-in tasks ship in `tasks/`; your own go
//! in `<config>/daedalus-learn/tasks/` (same format, any sub-folder).
//!
//! ```toml
//! id = "py-sum"
//! title = "Add two numbers"
//! track = "Programming"          # see TRACKS
//! language = "python"            # see grade::Runner
//! level = 1                      # 1 easy … 3 hard
//! skills = ["input", "arithmetic"]
//! prompt = """Read two integers, one per line, and print their sum."""
//! hint = "int(input())"
//! starter = """a = int(input())\n"""
//!
//! [[case]]
//! input = "2\n3\n"
//! output = "5"
//! ```

use std::path::{Path, PathBuf};

use serde::Deserialize;

/// Tracks, in display order. Named after the programming-related groups of
/// tutorialspoint.com's top categories (names only, as an index).
pub const TRACKS: [&str; 5] = [
    "Programming",
    "Web Development",
    "Data Science",
    "Cyber Security",
    "IT and Software",
];

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Case {
    #[serde(default)]
    pub input: String,
    pub output: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Task {
    pub id: String,
    pub title: String,
    pub track: String,
    pub language: String,
    #[serde(default = "one")]
    pub level: u8,
    #[serde(default)]
    pub skills: Vec<String>,
    pub prompt: String,
    #[serde(default)]
    pub hint: String,
    #[serde(default)]
    pub starter: String,
    #[serde(rename = "case", default)]
    pub cases: Vec<Case>,
    /// Where it was read from (`None`: built in).
    #[serde(skip)]
    pub source: Option<PathBuf>,
}

fn one() -> u8 {
    1
}

macro_rules! builtin {
    ($($f:literal),* $(,)?) => {
        &[$(($f, include_str!(concat!("../tasks/", $f)))),*]
    };
}

/// (file name, TOML) of every built-in task.
const BUILTIN: &[(&str, &str)] = builtin!(
    "py-sum.toml",
    "py-fizzbuzz.toml",
    "py-reverse-words.toml",
    "py-vowels.toml",
    "py-palindrome.toml",
    "py-mean-median.toml",
    "py-word-frequency.toml",
    "js-max.toml",
    "js-slug.toml",
    "c-factorial.toml",
    "cpp-sort-numbers.toml",
    "rust-fibonacci.toml",
    "go-count-lines.toml",
    "py-caesar.toml",
    "py-password-check.toml",
    "py-status-codes.toml",
    "py-disk-units.toml",
);

impl Task {
    pub fn parse(text: &str) -> Result<Self, String> {
        let t: Task = toml::from_str(text).map_err(|e| e.to_string())?;
        if t.id.trim().is_empty() || t.title.trim().is_empty() {
            return Err("a task needs an id and a title".into());
        }
        if t.cases.is_empty() {
            return Err(format!("{}: a task needs at least one [[case]]", t.id));
        }
        if crate::grade::Runner::for_language(&t.language).is_none() {
            return Err(format!("{}: unknown language {:?}", t.id, t.language));
        }
        Ok(t)
    }

    /// Main file name for the solution (`main.py`, `Main.java`…).
    pub fn file_name(&self) -> String {
        crate::grade::Runner::for_language(&self.language)
            .map_or_else(|| "main.txt".into(), |r| r.file_name().to_string())
    }
}

/// Every task: built in first, then the user's; a user task with the same
/// id replaces the built-in one. Unreadable files are reported, not fatal.
pub fn load_all(user_dir: Option<&Path>) -> (Vec<Task>, Vec<String>) {
    let mut tasks = Vec::new();
    let mut problems = Vec::new();
    for (name, text) in BUILTIN {
        match Task::parse(text) {
            Ok(t) => tasks.push(t),
            Err(e) => problems.push(format!("{name}: {e}")),
        }
    }
    if let Some(dir) = user_dir {
        let mut files = Vec::new();
        collect(dir, 0, &mut files);
        files.sort();
        for f in files {
            let parsed = std::fs::read_to_string(&f)
                .map_err(|e| e.to_string())
                .and_then(|t| Task::parse(&t));
            match parsed {
                Ok(mut t) => {
                    t.source = Some(f);
                    tasks.retain(|o| o.id != t.id);
                    tasks.push(t);
                }
                Err(e) => problems.push(format!("{}: {e}", f.display())),
            }
        }
    }
    tasks.sort_by_key(|t| {
        let track = TRACKS
            .iter()
            .position(|x| *x == t.track)
            .unwrap_or(TRACKS.len());
        (track, t.level, t.title.clone())
    });
    (tasks, problems)
}

fn collect(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > 4 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let Ok(ft) = e.file_type() else { continue };
        let p = e.path();
        if ft.is_dir() {
            collect(&p, depth + 1, out);
        } else if ft.is_file() && p.extension().is_some_and(|x| x == "toml") {
            out.push(p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_tasks_parse_and_are_unique() {
        let (tasks, problems) = load_all(None);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(tasks.len(), BUILTIN.len());
        let mut ids: Vec<_> = tasks.iter().map(|t| &t.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), tasks.len());
        for t in &tasks {
            assert!(
                TRACKS.contains(&t.track.as_str()),
                "{}: track {}",
                t.id,
                t.track
            );
            assert!(!t.skills.is_empty(), "{} has no skills", t.id);
        }
        // Every track has tasks.
        for track in TRACKS {
            assert!(tasks.iter().any(|t| t.track == track), "{track} is empty");
        }
    }

    #[test]
    fn bad_tasks_are_rejected() {
        assert!(
            Task::parse(
                "id = 'x'\ntitle = 'x'\ntrack='Programming'\nlanguage='python'\nprompt='p'"
            )
            .is_err()
        );
        assert!(Task::parse("id = 'x'\ntitle = 'x'\ntrack='Programming'\nlanguage='cobol'\nprompt='p'\n[[case]]\noutput='1'").is_err());
    }
}
