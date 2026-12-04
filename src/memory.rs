//! Skills memory: a small graph in SQLite (`<data>/daedalus-learn/memory.db`).
//!
//! - nodes: `task`, `skill`, `mistake` (unique by kind + name);
//! - edges: `task —practises→ skill`, `skill —stumbled_on→ mistake`
//!   (weight counts how often), `task —solved→ skill` is implied by attempts;
//! - attempts: every Check, with its score.
//!
//! [`Memory::context`] turns it into a few hundred characters a person can
//! paste into any assistant instead of re-explaining what they know, and
//! [`Memory::export_graph`] writes it as node-link JSON (`nodes` + `links`),
//! the format graphify and networkx read.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};
use serde_json::json;

use crate::tasks::Task;

pub struct Memory {
    db: Connection,
}

/// What the memory knows about one skill.
#[derive(Clone, Debug, PartialEq)]
pub struct SkillStat {
    pub name: String,
    /// Distinct tasks with this skill solved / tried.
    pub solved: u32,
    pub tried: u32,
    /// Most frequent mistake on tasks with this skill, and how often.
    pub mistake: Option<(String, u32)>,
}

impl SkillStat {
    /// 0.0 … 1.0.
    pub fn mastery(&self) -> f32 {
        if self.tried == 0 {
            0.0
        } else {
            self.solved as f32 / self.tried as f32
        }
    }
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

impl Memory {
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        Self::init(Connection::open(path).map_err(|e| e.to_string())?)
    }

    pub fn in_memory() -> Result<Self, String> {
        Self::init(Connection::open_in_memory().map_err(|e| e.to_string())?)
    }

    fn init(db: Connection) -> Result<Self, String> {
        db.execute_batch(
            "PRAGMA journal_mode = WAL;
             CREATE TABLE IF NOT EXISTS nodes (
                 id INTEGER PRIMARY KEY,
                 kind TEXT NOT NULL,
                 name TEXT NOT NULL,
                 UNIQUE (kind, name));
             CREATE TABLE IF NOT EXISTS edges (
                 src INTEGER NOT NULL REFERENCES nodes(id),
                 dst INTEGER NOT NULL REFERENCES nodes(id),
                 rel TEXT NOT NULL,
                 weight INTEGER NOT NULL DEFAULT 1,
                 PRIMARY KEY (src, dst, rel));
             CREATE TABLE IF NOT EXISTS attempts (
                 id INTEGER PRIMARY KEY,
                 task TEXT NOT NULL,
                 at INTEGER NOT NULL,
                 passed INTEGER NOT NULL,
                 cases_passed INTEGER NOT NULL,
                 cases_total INTEGER NOT NULL,
                 mistake TEXT);
             CREATE INDEX IF NOT EXISTS attempts_task ON attempts (task);",
        )
        .map_err(|e| e.to_string())?;
        Ok(Self { db })
    }

    fn node(&self, kind: &str, name: &str) -> rusqlite::Result<i64> {
        self.db.execute(
            "INSERT OR IGNORE INTO nodes (kind, name) VALUES (?1, ?2)",
            params![kind, name],
        )?;
        self.db.query_row(
            "SELECT id FROM nodes WHERE kind = ?1 AND name = ?2",
            params![kind, name],
            |r| r.get(0),
        )
    }

    fn edge(&self, src: i64, dst: i64, rel: &str, add: bool) -> rusqlite::Result<()> {
        let bump = if add { "weight + 1" } else { "weight" };
        self.db.execute(
            &format!(
                "INSERT INTO edges (src, dst, rel) VALUES (?1, ?2, ?3)
                 ON CONFLICT (src, dst, rel) DO UPDATE SET weight = {bump}"
            ),
            params![src, dst, rel],
        )?;
        Ok(())
    }

    /// Store one Check of `task`.
    pub fn record(
        &self,
        task: &Task,
        cases_passed: usize,
        cases_total: usize,
        mistake: Option<&str>,
    ) -> Result<(), String> {
        let go = || -> rusqlite::Result<()> {
            let tx = self.db.unchecked_transaction()?;
            let t = self.node("task", &task.id)?;
            for skill in &task.skills {
                let s = self.node("skill", skill)?;
                self.edge(t, s, "practises", false)?;
                if let Some(m) = mistake {
                    let m = self.node("mistake", m)?;
                    self.edge(s, m, "stumbled_on", true)?;
                }
            }
            self.db.execute(
                "INSERT INTO attempts (task, at, passed, cases_passed, cases_total, mistake)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    task.id,
                    now(),
                    cases_passed == cases_total,
                    cases_passed as i64,
                    cases_total as i64,
                    mistake
                ],
            )?;
            tx.commit()
        };
        go().map_err(|e| e.to_string())
    }

    /// Ids of tasks solved at least once.
    pub fn solved(&self) -> Vec<String> {
        let q = || -> rusqlite::Result<Vec<String>> {
            let mut st = self
                .db
                .prepare("SELECT DISTINCT task FROM attempts WHERE passed = 1 ORDER BY task")?;
            st.query_map([], |r| r.get(0))?.collect()
        };
        q().unwrap_or_default()
    }

    /// Ids of tasks tried at least once.
    pub fn tried(&self) -> Vec<String> {
        let q = || -> rusqlite::Result<Vec<String>> {
            let mut st = self
                .db
                .prepare("SELECT DISTINCT task FROM attempts ORDER BY task")?;
            st.query_map([], |r| r.get(0))?.collect()
        };
        q().unwrap_or_default()
    }

    /// Attempts on `task` (total, best cases passed).
    pub fn attempts(&self, task: &str) -> (u32, u32) {
        self.db
            .query_row(
                "SELECT COUNT(*), COALESCE(MAX(cases_passed), 0) FROM attempts WHERE task = ?1",
                params![task],
                |r| Ok((r.get::<_, i64>(0)? as u32, r.get::<_, i64>(1)? as u32)),
            )
            .unwrap_or((0, 0))
    }

    /// Every skill with attempts, weakest first.
    pub fn skills(&self) -> Vec<SkillStat> {
        let q = || -> rusqlite::Result<Vec<SkillStat>> {
            let mut st = self.db.prepare(
                "SELECT s.name,
                        COUNT(DISTINCT CASE WHEN a.passed = 1 THEN a.task END),
                        COUNT(DISTINCT a.task)
                 FROM nodes s
                 JOIN edges e ON e.dst = s.id AND e.rel = 'practises'
                 JOIN nodes t ON t.id = e.src
                 JOIN attempts a ON a.task = t.name
                 WHERE s.kind = 'skill'
                 GROUP BY s.name",
            )?;
            let mut out: Vec<SkillStat> = st
                .query_map([], |r| {
                    Ok(SkillStat {
                        name: r.get(0)?,
                        solved: r.get::<_, i64>(1)? as u32,
                        tried: r.get::<_, i64>(2)? as u32,
                        mistake: None,
                    })
                })?
                .collect::<rusqlite::Result<_>>()?;
            for s in &mut out {
                s.mistake = self
                    .db
                    .query_row(
                        "SELECT m.name, e.weight FROM nodes s
                         JOIN edges e ON e.src = s.id AND e.rel = 'stumbled_on'
                         JOIN nodes m ON m.id = e.dst
                         WHERE s.kind = 'skill' AND s.name = ?1
                         ORDER BY e.weight DESC, m.name LIMIT 1",
                        params![s.name],
                        |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as u32)),
                    )
                    .optional()?;
            }
            out.sort_by(|a, b| {
                a.mastery()
                    .total_cmp(&b.mastery())
                    .then(b.tried.cmp(&a.tried))
                    .then(a.name.cmp(&b.name))
            });
            Ok(out)
        };
        q().unwrap_or_default()
    }

    /// A compact learner profile (a few hundred characters) to paste into an
    /// assistant: progress, strong and weak skills with their usual mistake,
    /// and the next tasks that train the weak ones.
    pub fn context(&self, tasks: &[Task]) -> String {
        let solved = self.solved();
        let skills = self.skills();
        let mut out = format!(
            "Learner profile (Daedalus Learn, local): solved {}/{} tasks.",
            solved.len(),
            tasks.len()
        );
        let strong: Vec<String> = skills
            .iter()
            .rev()
            .filter(|s| s.mastery() >= 0.75 && s.solved > 0)
            .take(6)
            .map(|s| format!("{} {}/{}", s.name, s.solved, s.tried))
            .collect();
        if !strong.is_empty() {
            out += &format!(" Strong: {}.", strong.join(", "));
        }
        let weak: Vec<&SkillStat> = skills
            .iter()
            .filter(|s| s.mastery() < 0.75)
            .take(5)
            .collect();
        if !weak.is_empty() {
            let w: Vec<String> = weak
                .iter()
                .map(|s| match &s.mistake {
                    Some((m, n)) => format!("{} {}/{} ({m} ×{n})", s.name, s.solved, s.tried),
                    None => format!("{} {}/{}", s.name, s.solved, s.tried),
                })
                .collect();
            out += &format!(" Weak: {}.", w.join(", "));
        }
        let weak_names: Vec<&str> = weak.iter().map(|s| s.name.as_str()).collect();
        let mut next: Vec<&Task> = tasks
            .iter()
            .filter(|t| !solved.contains(&t.id))
            .filter(|t| {
                weak_names.is_empty() || t.skills.iter().any(|s| weak_names.contains(&s.as_str()))
            })
            .collect();
        next.sort_by_key(|t| t.level);
        if !next.is_empty() {
            let n: Vec<String> = next
                .iter()
                .take(3)
                .map(|t| format!("{} ({}, {})", t.title, t.language, t.skills.join("/")))
                .collect();
            out += &format!(" Next: {}.", n.join("; "));
        }
        out
    }

    /// The graph as node-link JSON (`{"directed", "nodes": [{id, label, kind}],
    /// "links": [{source, target, relation, weight}]}`).
    pub fn export_graph(&self) -> Result<String, String> {
        let q = || -> rusqlite::Result<serde_json::Value> {
            let mut st = self
                .db
                .prepare("SELECT id, kind, name FROM nodes ORDER BY id")?;
            let nodes: Vec<serde_json::Value> = st
                .query_map([], |r| {
                    let (id, kind, name): (i64, String, String) = (r.get(0)?, r.get(1)?, r.get(2)?);
                    Ok(json!({"id": format!("{kind}:{name}"), "label": name, "kind": kind, "n": id}))
                })?
                .collect::<rusqlite::Result<_>>()?;
            let mut st = self.db.prepare(
                "SELECT a.kind || ':' || a.name, b.kind || ':' || b.name, e.rel, e.weight
                 FROM edges e JOIN nodes a ON a.id = e.src JOIN nodes b ON b.id = e.dst",
            )?;
            let links: Vec<serde_json::Value> = st
                .query_map([], |r| {
                    Ok(json!({
                        "source": r.get::<_, String>(0)?,
                        "target": r.get::<_, String>(1)?,
                        "relation": r.get::<_, String>(2)?,
                        "weight": r.get::<_, i64>(3)?,
                    }))
                })?
                .collect::<rusqlite::Result<_>>()?;
            let nodes: Vec<serde_json::Value> = nodes
                .into_iter()
                .map(|mut n| {
                    n.as_object_mut().map(|o| o.remove("n"));
                    n
                })
                .collect();
            Ok(
                json!({"directed": true, "multigraph": false, "graph": {"source": "daedalus-learn"}, "nodes": nodes, "links": links}),
            )
        };
        let v = q().map_err(|e| e.to_string())?;
        serde_json::to_string_pretty(&v).map_err(|e| e.to_string())
    }

    /// Forget everything.
    pub fn reset(&self) -> Result<(), String> {
        self.db
            .execute_batch("DELETE FROM attempts; DELETE FROM edges; DELETE FROM nodes;")
            .map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(id: &str, skills: &[&str], level: u8) -> Task {
        Task {
            id: id.into(),
            title: format!("Task {id}"),
            track: "Programming".into(),
            language: "python".into(),
            level,
            skills: skills.iter().map(|s| s.to_string()).collect(),
            prompt: String::new(),
            hint: String::new(),
            starter: String::new(),
            cases: Vec::new(),
            source: None,
        }
    }

    #[test]
    fn records_skills_mistakes_and_context() {
        let m = Memory::in_memory().unwrap();
        let tasks = vec![
            task("a", &["loops", "strings"], 1),
            task("b", &["recursion"], 2),
            task("c", &["recursion", "lists"], 1),
        ];
        m.record(&tasks[0], 3, 3, None).unwrap();
        m.record(&tasks[1], 0, 2, Some("wrong output")).unwrap();
        m.record(&tasks[1], 1, 2, Some("wrong output")).unwrap();
        m.record(&tasks[1], 0, 2, Some("too slow")).unwrap();

        assert_eq!(m.solved(), ["a"]);
        assert_eq!(m.tried(), ["a", "b"]);
        assert_eq!(m.attempts("b"), (3, 1));
        let skills = m.skills();
        assert_eq!(skills[0].name, "recursion", "weakest first");
        assert_eq!(skills[0].mistake, Some(("wrong output".into(), 2)));
        assert!(
            skills
                .iter()
                .any(|s| s.name == "loops" && s.mastery() == 1.0)
        );

        let ctx = m.context(&tasks);
        assert!(ctx.contains("solved 1/3"), "{ctx}");
        assert!(ctx.contains("Strong: "), "{ctx}");
        assert!(ctx.contains("recursion 0/1 (wrong output ×2)"), "{ctx}");
        // Next: unsolved tasks on weak skills, easiest first.
        assert!(ctx.contains("Next: Task c"), "{ctx}");
        assert!(ctx.len() < 600);

        let g: serde_json::Value = serde_json::from_str(&m.export_graph().unwrap()).unwrap();
        assert!(
            g["nodes"]
                .as_array()
                .unwrap()
                .iter()
                .any(|n| n["id"] == "skill:recursion")
        );
        assert!(
            g["links"]
                .as_array()
                .unwrap()
                .iter()
                .any(|l| l["relation"] == "stumbled_on"
                    && l["source"] == "skill:recursion"
                    && l["weight"] == 2)
        );

        m.reset().unwrap();
        assert!(m.solved().is_empty());
    }
}
