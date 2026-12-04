//! Daedalus Learn window: tracks and tasks on the left, the task and your
//! code in the middle, results and the skills memory on the right.

use daedalus_learn::grade::{Outcome, Report, Runner};
use daedalus_learn::tasks::TRACKS;
use daedalus_ui::icons::{self, Icon};
use daedalus_ui::theme;
use daedalus_ui::widgets::{self, ButtonKind};
use egui::{Align, Frame, Layout, Margin, Panel, RichText, ScrollArea, Sense, Stroke, Ui, vec2};

use crate::app::{Action, LearnApp};

fn label(ui: &mut Ui, text: &str, size: f32, color: egui::Color32) {
    ui.add(egui::Label::new(RichText::new(text).font(theme::ui_font(size)).color(color)).wrap());
}

pub fn show(ui: &mut Ui, app: &LearnApp, out: &mut Vec<Action>) {
    Panel::top("learn_header")
        .exact_size(52.0)
        .frame(
            Frame::new()
                .fill(theme::bg_bar())
                .inner_margin(Margin::symmetric(16, 0)),
        )
        .show(ui, |ui| header(ui, app, out));
    Panel::bottom("learn_footer")
        .exact_size(28.0)
        .frame(Frame::new().fill(theme::bg_bar()).inner_margin(Margin::symmetric(16, 0)))
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                if let Some((msg, err)) = &app.message {
                    let c = if *err { theme::error() } else { theme::text_secondary() };
                    widgets::text(ui, msg, theme::ui_font(12.0), c);
                } else {
                    widgets::text(
                        ui,
                        "Offline. Your code runs only when you press Check; progress stays on this computer.",
                        theme::ui_font(12.0),
                        theme::text_dim(),
                    );
                }
            });
        });
    Panel::left("learn_tasks")
        .default_size(270.0)
        .size_range(200.0..=420.0)
        .resizable(true)
        .frame(
            Frame::new()
                .fill(theme::bg_bar())
                .inner_margin(Margin::symmetric(10, 10)),
        )
        .show(ui, |ui| task_list(ui, app, out));
    Panel::right("learn_progress")
        .default_size(320.0)
        .size_range(240.0..=520.0)
        .resizable(true)
        .frame(
            Frame::new()
                .fill(theme::bg_bar())
                .inner_margin(Margin::symmetric(14, 12)),
        )
        .show(ui, |ui| progress(ui, app, out));
    egui::CentralPanel::default()
        .frame(
            Frame::new()
                .fill(theme::bg_editor())
                .inner_margin(Margin::symmetric(22, 16)),
        )
        .show(ui, |ui| task_view(ui, app, out));
}

fn header(ui: &mut Ui, app: &LearnApp, out: &mut Vec<Action>) {
    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let (r, _) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::hover());
        icons::paint(ui.painter(), r, Icon::Logo, theme::accent());
        widgets::text(
            ui,
            "Daedalus Learn",
            theme::semibold(16.0),
            theme::text_emphasis(),
        );
        ui.add_space(14.0);
        if widgets::header_tab(ui, "All", app.track.is_none()).clicked() {
            out.push(Action::Track(None));
        }
        for t in TRACKS {
            if widgets::header_tab(ui, t, app.track == Some(t)).clicked() {
                out.push(Action::Track(Some(t)));
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if widgets::icon_button(ui, Icon::Refresh, theme::icon(), "Reload tasks").clicked() {
                out.push(Action::Reload);
            }
            widgets::text(
                ui,
                format!("{}/{} solved", app.solved.len(), app.tasks.len()),
                theme::ui_font(12.5),
                theme::text_secondary(),
            );
        });
    });
}

fn task_list(ui: &mut Ui, app: &LearnApp, out: &mut Vec<Action>) {
    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let mut last_track = "";
            for i in app.visible() {
                let t = &app.tasks[i];
                if t.track != last_track {
                    ui.add_space(if last_track.is_empty() { 0.0 } else { 10.0 });
                    widgets::text(
                        ui,
                        t.track.to_uppercase(),
                        theme::semibold(11.0),
                        theme::text_dim(),
                    );
                    ui.add_space(2.0);
                    last_track = &t.track;
                }
                let solved = app.solved.contains(&t.id);
                let tried = app.tried.contains(&t.id);
                let (r, resp) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
                let p = ui.painter();
                if i == app.selected {
                    p.rect_filled(r, 4.0, theme::selection());
                } else if resp.hovered() {
                    p.rect_filled(r, 4.0, theme::hover());
                }
                let (mark, color) = if solved {
                    ("✓", theme::success())
                } else if tried {
                    ("•", theme::warning())
                } else {
                    ("○", theme::text_dim())
                };
                p.text(
                    r.left_center() + vec2(8.0, 0.0),
                    egui::Align2::LEFT_CENTER,
                    mark,
                    theme::ui_font(13.0),
                    color,
                );
                let lang = Runner::for_language(&t.language).map_or("?", Runner::label);
                p.text(
                    r.right_center() - vec2(8.0, 0.0),
                    egui::Align2::RIGHT_CENTER,
                    lang,
                    theme::ui_font(11.0),
                    theme::text_dim(),
                );
                let title = widgets::elide(ui, &t.title, theme::ui_font(13.0), r.width() - 100.0);
                ui.painter().text(
                    r.left_center() + vec2(28.0, 0.0),
                    egui::Align2::LEFT_CENTER,
                    title,
                    theme::ui_font(13.0),
                    theme::text_emphasis(),
                );
                if resp.clicked() {
                    out.push(Action::Select(i));
                }
            }
            if !app.problems.is_empty() {
                ui.add_space(12.0);
                widgets::text(
                    ui,
                    "Tasks with problems",
                    theme::semibold(12.0),
                    theme::error(),
                );
                for p in &app.problems {
                    label(ui, p, 11.5, theme::text_secondary());
                }
            }
            ui.add_space(12.0);
            if let Some(dir) = app.user_tasks_dir() {
                label(
                    ui,
                    &format!("Your own tasks: TOML files in {}", dir.display()),
                    11.5,
                    theme::text_dim(),
                );
            }
        });
}

fn task_view(ui: &mut Ui, app: &LearnApp, out: &mut Vec<Action>) {
    let Some(t) = app.current() else {
        label(ui, "No tasks.", 14.0, theme::text_secondary());
        return;
    };
    let lang = Runner::for_language(&t.language).map_or("?", Runner::label);
    widgets::text(ui, &t.title, theme::semibold(20.0), theme::text_emphasis());
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let level = ["", "Easy", "Medium", "Hard"]
            .get(t.level as usize)
            .copied()
            .unwrap_or("Hard");
        widgets::text(
            ui,
            format!("{} · {lang} · {level}", t.track),
            theme::ui_font(12.5),
            theme::text_secondary(),
        );
        ui.add_space(6.0);
        for s in &t.skills {
            widgets::chip(ui, s);
        }
    });
    ui.add_space(8.0);
    label(ui, t.prompt.trim(), 14.0, theme::text());
    if !t.hint.is_empty() {
        ui.add_space(4.0);
        if app.show_hint {
            label(ui, &format!("Hint: {}", t.hint), 13.0, theme::info());
        } else if widgets::link(ui, "Show a hint").clicked() {
            out.push(Action::ToggleHint);
        }
    }
    if let Some(c) = t.cases.first() {
        ui.add_space(6.0);
        ui.horizontal_top(|ui| {
            example(ui, "Example input", &c.input);
            ui.add_space(12.0);
            example(ui, "Expected output", &c.output);
        });
    }
    ui.add_space(10.0);

    // Buttons under the editor: reserve their row first.
    let code = app
        .code
        .get(&t.id)
        .cloned()
        .unwrap_or_else(|| t.starter.trim_start_matches('\n').to_string());
    let editor_h = (ui.available_height() - 48.0).max(120.0);
    let mut text = code.clone();
    Frame::new()
        .fill(theme::bg_card())
        .stroke(Stroke::new(1.0, theme::border()))
        .corner_radius(6.0)
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            ScrollArea::vertical()
                .id_salt(("learn_code", &t.id))
                .max_height(editor_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add_sized(
                        vec2(ui.available_width(), editor_h - 4.0),
                        egui::TextEdit::multiline(&mut text)
                            .id_salt(("learn_editor", &t.id))
                            .code_editor()
                            .font(theme::mono(13.5))
                            .text_color(theme::text_emphasis())
                            .lock_focus(true)
                            .frame(egui::Frame::NONE),
                    );
                });
        });
    if text != code {
        out.push(Action::Edit(text));
    }
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let checking = app.checking.as_deref() == Some(t.id.as_str());
        let label = if checking { "Checking…" } else { "Check" };
        if ui
            .add_enabled_ui(app.checking.is_none(), |ui| {
                widgets::button_sized(ui, ButtonKind::Accent, label, Some(110.0), 32.0)
            })
            .inner
            .on_hover_text("Compile and run your code against every case (Ctrl+Enter)")
            .clicked()
            || ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter))
        {
            out.push(Action::Check);
        }
        if checking {
            ui.add(egui::Spinner::new().size(16.0).color(theme::accent()));
        }
        if widgets::button_sized(ui, ButtonKind::Secondary, "Reset to starter", None, 32.0)
            .clicked()
        {
            out.push(Action::Reset);
        }
        let (n, best) = app.memory.as_ref().map_or((0, 0), |m| m.attempts(&t.id));
        if n > 0 {
            widgets::text(
                ui,
                format!("{n} checks · best {best}/{}", t.cases.len()),
                theme::ui_font(12.0),
                theme::text_dim(),
            );
        }
    });
}

fn example(ui: &mut Ui, title: &str, text: &str) {
    ui.vertical(|ui| {
        widgets::text(ui, title, theme::ui_font(11.5), theme::text_dim());
        Frame::new()
            .fill(theme::bg_card())
            .corner_radius(4.0)
            .inner_margin(Margin::symmetric(8, 5))
            .show(ui, |ui| {
                let shown = text.trim_end();
                let shown = if shown.is_empty() { "(nothing)" } else { shown };
                widgets::text(ui, shown, theme::mono(12.5), theme::text());
            });
    });
}

fn progress(ui: &mut Ui, app: &LearnApp, out: &mut Vec<Action>) {
    ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        if let Some(t) = app.current()
            && let Some((id, report)) = &app.report
            && *id == t.id
        {
            results(ui, report, t.cases.len());
            ui.add_space(10.0);
            widgets::hairline(ui);
            ui.add_space(6.0);
        }
        widgets::text(ui, "Skills", theme::semibold(14.0), theme::text_emphasis());
        match &app.memory {
            Err(e) => label(ui, &format!("The skills memory is unavailable: {e}"), 12.0, theme::error()),
            Ok(_) if app.skills.is_empty() => label(
                ui,
                "Check a task and the skills it trains appear here, weakest first.",
                12.5,
                theme::text_secondary(),
            ),
            Ok(_) => {
                for s in &app.skills {
                    ui.horizontal(|ui| {
                        widgets::text(ui, &s.name, theme::ui_font(12.5), theme::text());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            widgets::text(ui, format!("{}/{}", s.solved, s.tried), theme::ui_font(11.5), theme::text_dim());
                        });
                    });
                    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 5.0), Sense::hover());
                    ui.painter().rect_filled(r, 2.5, theme::hover());
                    let mut fill = r;
                    fill.set_width(r.width() * s.mastery());
                    let c = if s.mastery() >= 0.75 { theme::success() } else { theme::accent() };
                    ui.painter().rect_filled(fill, 2.5, c);
                    if let Some((m, n)) = &s.mistake {
                        widgets::text(ui, format!("usually: {m} ×{n}"), theme::ui_font(11.0), theme::text_dim());
                    }
                }
            }
        }
        ui.add_space(10.0);
        widgets::hairline(ui);
        ui.add_space(6.0);
        widgets::text(ui, "Compact context", theme::semibold(14.0), theme::text_emphasis());
        label(
            ui,
            "A short profile of what you know and where you stumble. Paste it into any assistant instead of explaining it again.",
            11.5,
            theme::text_dim(),
        );
        Frame::new()
            .fill(theme::bg_card())
            .corner_radius(4.0)
            .inner_margin(Margin::symmetric(8, 6))
            .show(ui, |ui| label(ui, &app.context, 12.0, theme::text_secondary()));
        ui.horizontal(|ui| {
            if widgets::button(ui, ButtonKind::Secondary, "Copy").clicked() {
                out.push(Action::CopyContext);
            }
            if widgets::button(ui, ButtonKind::Secondary, "Export graph")
                .on_hover_text("Write skills-graph.json (node-link JSON, readable by graphify and networkx)")
                .clicked()
            {
                out.push(Action::ExportGraph);
            }
        });
        ui.add_space(14.0);
        if widgets::link(ui, "Forget my progress").clicked() {
            out.push(Action::ForgetProgress);
        }
    });
}

fn results(ui: &mut Ui, report: &Report, total: usize) {
    match report {
        Report::Missing(msg) => {
            widgets::text(
                ui,
                "Cannot check yet",
                theme::semibold(14.0),
                theme::warning(),
            );
            label(ui, msg, 12.5, theme::text_secondary());
        }
        Report::BuildFailed(msg) => {
            widgets::text(
                ui,
                "Does not compile",
                theme::semibold(14.0),
                theme::error(),
            );
            mono_box(ui, msg);
        }
        Report::Ran(cases) => {
            let (passed, _) = report.score(total);
            let (title, color) = if report.passed() {
                ("All cases pass", theme::success())
            } else {
                ("Not yet", theme::error())
            };
            widgets::text(
                ui,
                format!("{title} · {passed}/{total}"),
                theme::semibold(14.0),
                color,
            );
            for (i, c) in cases.iter().enumerate() {
                let (mark, color, what) = match c.outcome {
                    Outcome::Passed => ("✓", theme::success(), "passed"),
                    Outcome::Wrong => ("✗", theme::error(), "wrong output"),
                    Outcome::Crashed => ("✗", theme::error(), "stopped with an error"),
                    Outcome::TimedOut => ("✗", theme::error(), "took too long"),
                };
                widgets::text(
                    ui,
                    format!("{mark} Case {}: {what} · {} ms", i + 1, c.millis),
                    theme::ui_font(12.5),
                    color,
                );
            }
            // Details of the first failing case.
            if let Some(c) = cases.iter().find(|c| c.outcome != Outcome::Passed) {
                ui.add_space(4.0);
                widgets::text(ui, "Input", theme::ui_font(11.5), theme::text_dim());
                mono_box(
                    ui,
                    if c.input.trim().is_empty() {
                        "(nothing)"
                    } else {
                        c.input.trim_end()
                    },
                );
                widgets::text(ui, "Expected", theme::ui_font(11.5), theme::text_dim());
                mono_box(ui, &c.expected);
                widgets::text(ui, "Your output", theme::ui_font(11.5), theme::text_dim());
                mono_box(
                    ui,
                    if c.got.is_empty() {
                        "(nothing)"
                    } else {
                        &c.got
                    },
                );
                if !c.stderr.is_empty() {
                    widgets::text(ui, "Errors", theme::ui_font(11.5), theme::text_dim());
                    mono_box(ui, &c.stderr);
                }
            }
        }
    }
}

fn mono_box(ui: &mut Ui, text: &str) {
    let shown: String = text.lines().take(30).collect::<Vec<_>>().join("\n");
    Frame::new()
        .fill(theme::bg_card())
        .corner_radius(4.0)
        .inner_margin(Margin::symmetric(8, 5))
        .show(ui, |ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(shown)
                        .font(theme::mono(12.0))
                        .color(theme::text()),
                )
                .wrap(),
            );
        });
}
