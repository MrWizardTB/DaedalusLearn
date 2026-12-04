//! Daedalus Learn state: tasks, the code typed for each, the last check and
//! the skills memory. Checks run on a thread and arrive as messages.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender};

use daedalus_core::edition::Dirs;
use daedalus_learn::grade::{self, Report};
use daedalus_learn::memory::{Memory, SkillStat};
use daedalus_learn::tasks::{self, Task};

/// Folder name under the OS config / data / cache folders.
pub const DIR_NAME: &str = "daedalus-learn";

/// What the views ask for.
pub enum Action {
    Select(usize),
    Track(Option<&'static str>),
    Edit(String),
    Check,
    Reset,
    ToggleHint,
    CopyContext,
    ExportGraph,
    Reload,
    ForgetProgress,
}

struct Checked {
    task: String,
    report: Report,
}

pub struct LearnApp {
    pub tasks: Vec<Task>,
    pub problems: Vec<String>,
    pub selected: usize,
    pub track: Option<&'static str>,
    /// Code per task id (saved to the work folder as it changes).
    pub code: HashMap<String, String>,
    pub report: Option<(String, Report)>,
    pub checking: Option<String>,
    pub show_hint: bool,
    pub memory: Result<Memory, String>,
    pub solved: Vec<String>,
    pub tried: Vec<String>,
    pub skills: Vec<SkillStat>,
    pub context: String,
    pub message: Option<(String, bool)>,
    pub dirs: Option<Dirs>,
    tx: Sender<Checked>,
    rx: Receiver<Checked>,
    ctx: egui::Context,
}

impl LearnApp {
    pub fn new(ctx: &egui::Context) -> Self {
        daedalus_ui::theme::install(ctx);
        let dirs = Dirs::resolve(DIR_NAME, &|k| std::env::var_os(k));
        let memory = match &dirs {
            Some(d) => Memory::open(&d.data.join("memory.db")),
            None => Memory::in_memory(),
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let mut app = Self {
            tasks: Vec::new(),
            problems: Vec::new(),
            selected: 0,
            track: None,
            code: HashMap::new(),
            report: None,
            checking: None,
            show_hint: false,
            memory,
            solved: Vec::new(),
            tried: Vec::new(),
            skills: Vec::new(),
            context: String::new(),
            message: None,
            dirs,
            tx,
            rx,
            ctx: ctx.clone(),
        };
        app.reload();
        let _ = app.code_for(app.selected);
        app
    }

    pub fn user_tasks_dir(&self) -> Option<PathBuf> {
        self.dirs.as_ref().map(|d| d.config.join("tasks"))
    }

    fn work_dir(&self, task: &Task) -> PathBuf {
        let base = self
            .dirs
            .as_ref()
            .map_or_else(std::env::temp_dir, |d| d.cache.clone());
        base.join("work").join(&task.id)
    }

    fn reload(&mut self) {
        let (tasks, problems) = tasks::load_all(self.user_tasks_dir().as_deref());
        let keep = self.current().map(|t| t.id.clone());
        self.tasks = tasks;
        self.problems = problems;
        self.selected = keep
            .and_then(|id| self.tasks.iter().position(|t| t.id == id))
            .unwrap_or(0);
        self.refresh_memory();
    }

    fn refresh_memory(&mut self) {
        if let Ok(m) = &self.memory {
            self.solved = m.solved();
            self.tried = m.tried();
            self.skills = m.skills();
            self.context = m.context(&self.tasks);
        }
    }

    pub fn current(&self) -> Option<&Task> {
        self.tasks.get(self.selected)
    }

    /// The code for `task`: typed, else saved in its work folder, else the starter.
    pub fn code_for(&mut self, i: usize) -> String {
        let Some(task) = self.tasks.get(i) else {
            return String::new();
        };
        if let Some(c) = self.code.get(&task.id) {
            return c.clone();
        }
        let saved = std::fs::read_to_string(self.work_dir(task).join(task.file_name())).ok();
        let code = saved.unwrap_or_else(|| task.starter.trim_start_matches('\n').to_string());
        self.code.insert(task.id.clone(), code.clone());
        code
    }

    pub fn visible(&self) -> Vec<usize> {
        (0..self.tasks.len())
            .filter(|&i| self.track.is_none_or(|t| self.tasks[i].track == t))
            .collect()
    }

    fn save_code(&self, task: &Task, code: &str) {
        let dir = self.work_dir(task);
        let _ = std::fs::create_dir_all(&dir)
            .and_then(|()| std::fs::write(dir.join(task.file_name()), code));
    }

    pub fn poll(&mut self) {
        while let Ok(c) = self.rx.try_recv() {
            self.checking = None;
            if let (Some(task), Ok(m)) = (self.tasks.iter().find(|t| t.id == c.task), &self.memory)
                && !matches!(c.report, Report::Missing(_))
            {
                let (passed, total) = c.report.score(task.cases.len());
                if let Err(e) = m.record(task, passed, total, c.report.mistake()) {
                    self.message = Some((format!("Cannot save progress: {e}"), true));
                }
            }
            if c.report.passed() {
                self.message = Some(("Solved: every case passes".into(), false));
            }
            self.report = Some((c.task, c.report));
            self.refresh_memory();
        }
    }

    pub fn apply(&mut self, action: Action) {
        match action {
            Action::Select(i) if i < self.tasks.len() => {
                self.selected = i;
                self.show_hint = false;
                let _ = self.code_for(i);
            }
            Action::Select(_) => {}
            Action::Track(t) => {
                self.track = t;
                if let Some(&first) = self.visible().first()
                    && !self.visible().contains(&self.selected)
                {
                    self.apply(Action::Select(first));
                }
            }
            Action::Edit(code) => {
                if let Some(task) = self.current().cloned() {
                    self.save_code(&task, &code);
                    self.code.insert(task.id, code);
                }
            }
            Action::Reset => {
                if let Some(task) = self.current().cloned() {
                    let starter = task.starter.trim_start_matches('\n').to_string();
                    self.save_code(&task, &starter);
                    self.code.insert(task.id.clone(), starter);
                    if self.report.as_ref().is_some_and(|(id, _)| *id == task.id) {
                        self.report = None;
                    }
                }
            }
            Action::Check => {
                // The click is the explicit action that runs the code.
                if self.checking.is_some() {
                    return;
                }
                let Some(task) = self.current().cloned() else {
                    return;
                };
                let code = self.code_for(self.selected);
                let work = self.work_dir(&task);
                self.checking = Some(task.id.clone());
                let tx = self.tx.clone();
                let ctx = self.ctx.clone();
                let started = std::thread::Builder::new()
                    .name("learn-check".into())
                    .spawn(move || {
                        let report = grade::check(&task, &code, &work);
                        let _ = tx.send(Checked {
                            task: task.id.clone(),
                            report,
                        });
                        ctx.request_repaint();
                    });
                if let Err(e) = started {
                    self.checking = None;
                    self.message = Some((format!("Cannot start the check: {e}"), true));
                }
            }
            Action::ToggleHint => self.show_hint = !self.show_hint,
            Action::CopyContext => {
                self.ctx.copy_text(self.context.clone());
                self.message = Some((
                    format!(
                        "Copied your learner profile ({} characters)",
                        self.context.len()
                    ),
                    false,
                ));
            }
            Action::ExportGraph => {
                let Ok(m) = &self.memory else { return };
                let Some(path) = self.dirs.as_ref().map(|d| d.data.join("skills-graph.json"))
                else {
                    return;
                };
                let written = m
                    .export_graph()
                    .and_then(|json| std::fs::write(&path, json).map_err(|e| e.to_string()));
                self.message = Some(match written {
                    Ok(()) => (format!("Skills graph written to {}", path.display()), false),
                    Err(e) => (format!("Cannot write the graph: {e}"), true),
                });
            }
            Action::Reload => {
                self.reload();
                self.message = Some((format!("{} tasks", self.tasks.len()), false));
            }
            Action::ForgetProgress => {
                if let Ok(m) = &self.memory {
                    match m.reset() {
                        Ok(()) => self.message = Some(("Progress forgotten".into(), false)),
                        Err(e) => self.message = Some((e, true)),
                    }
                }
                self.report = None;
                self.refresh_memory();
            }
        }
    }
}

impl eframe::App for LearnApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll();
        let mut actions = Vec::new();
        crate::view::show(ui, self, &mut actions);
        for a in actions {
            self.apply(a);
        }
        if self.checking.is_some() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(200));
        }
    }
}
