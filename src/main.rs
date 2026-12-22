#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod launch;
mod schedule;

use chrono::{Duration, Local, NaiveDate, NaiveDateTime, Timelike};
use eframe::egui::{self, vec2, Align, Color32, CornerRadius, Layout, Margin, RichText, Stroke};
use schedule::{Outcome, Store, Task, MAX_TASKS};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{mpsc, Arc, Mutex, MutexGuard},
};

const APP: &str = "Click Later";
const BG: Color32 = Color32::from_rgb(243, 245, 248);
const INK: Color32 = Color32::from_rgb(28, 35, 48);
const MUTED: Color32 = Color32::from_rgb(92, 102, 120);
const HINT: Color32 = Color32::from_rgb(128, 137, 153);
const LINE: Color32 = Color32::from_rgb(218, 223, 231);
const ACCENT: Color32 = Color32::from_rgb(35, 92, 201);
const RED: Color32 = Color32::from_rgb(184, 44, 44);
const GREEN: Color32 = Color32::from_rgb(28, 120, 70);
const PASSED: &str = "That time has already passed. Pick a later time or another day.";

fn now() -> NaiveDateTime {
    Local::now().naive_local()
}

// ---------- Saved data, shared by the window and the clock ----------

struct Shared {
    store: Mutex<Store>,
    dir: PathBuf,
    save_error: Mutex<Option<String>>,
}

impl Shared {
    fn load(dir: PathBuf) -> Self {
        let file = dir.join("schedule.json");
        let store = match fs::read_to_string(&file) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_else(|_| {
                // Keep a damaged file instead of overwriting it.
                let _ = fs::rename(&file, dir.join("schedule.damaged.json"));
                Store::default()
            }),
            Err(_) => Store::default(),
        };
        Self { store: Mutex::new(store), dir, save_error: Mutex::new(None) }
    }

    fn lock(&self) -> MutexGuard<'_, Store> {
        self.store.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn save(&self, store: &Store) {
        let tmp = self.dir.join("schedule.tmp");
        let result = serde_json::to_vec_pretty(store)
            .map_err(std::io::Error::other)
            .and_then(|b| fs::write(&tmp, b))
            .and_then(|_| fs::rename(&tmp, self.dir.join("schedule.json")));
        *self.save_error.lock().unwrap() = result.err().map(|e| format!("Could not save: {e}"));
    }

    /// Open a task in the background and record how it went.
    fn open_task(self: &Arc<Self>, id: u64, target: String, ctx: egui::Context) {
        let shared = self.clone();
        std::thread::spawn(move || {
            let result = launch::open(&target);
            let mut store = shared.lock();
            if let Some(t) = store.tasks.iter_mut().find(|t| t.id == id) {
                t.last = Some(match result {
                    Ok(()) => Outcome::Opened(now()),
                    Err(e) => Outcome::Failed(now(), e),
                });
            }
            shared.save(&store);
            ctx.request_repaint();
        });
    }
}

/// The clock. It runs apart from the window, so tasks open even while minimized.
fn start_clock(shared: Arc<Shared>, ctx: egui::Context) {
    std::thread::spawn(move || loop {
        let due = {
            let mut store = shared.lock();
            let (due, changed) = schedule::tick(&mut store.tasks, now());
            if changed {
                shared.save(&store);
                ctx.request_repaint();
            }
            due
        };
        for (id, target) in due {
            shared.open_task(id, target, ctx.clone());
        }
        // A second copy was started: it left this note asking us to show our window.
        if fs::remove_file(shared.dir.join("show")).is_ok() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            ctx.request_repaint();
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    });
}

// ---------- Wording ----------

fn clock_text(t: NaiveDateTime) -> String {
    t.format("%-I:%M %p").to_string()
}

fn day_text(t: NaiveDateTime, now: NaiveDateTime) -> String {
    match (t.date() - now.date()).num_days() {
        0 => "today".into(),
        1 => "tomorrow".into(),
        -1 => "yesterday".into(),
        2..=6 => t.format("on %A, %b %-d").to_string(),
        _ => t.format("on %b %-d").to_string(),
    }
}

fn wait_text(d: Duration) -> String {
    let mins = (d.num_seconds() + 59) / 60;
    match (mins / 60, mins % 60) {
        (0, m) => format!("in {m} min"),
        (h, _) if h > 48 => format!("in {} days", (h + 12) / 24),
        (h, 0) => format!("in {h} h"),
        (h, m) => format!("in {h} h {m} min"),
    }
}

fn waiting(store: &Store) -> usize {
    store.tasks.iter().filter(|t| t.enabled).count()
}

fn clean_target(s: &str) -> String {
    s.trim().trim_matches('"').to_string() // Windows "Copy as path" adds quotes
}

fn default_name(target: &str) -> String {
    if launch::is_link(target) {
        return target.split('/').nth(2).unwrap_or(target).to_string();
    }
    Path::new(target).file_stem().map_or_else(|| target.into(), |s| s.to_string_lossy().into())
}

// ---------- The window ----------

struct Form {
    id: Option<u64>,
    name: String,
    target: String,
    hour12: u32,
    minute: u32,
    pm: bool,
    date: NaiveDate,
    error: Option<String>,
}

impl Form {
    fn new() -> Self {
        let t = now() + Duration::minutes(5);
        Self { date: t.date(), ..Self::with_time(t.hour(), t.minute()) }
    }
    fn with_time(hour: u32, minute: u32) -> Self {
        Self {
            id: None, name: String::new(), target: String::new(),
            hour12: (hour + 11) % 12 + 1, minute, pm: hour >= 12,
            date: now().date(), error: None,
        }
    }
    fn edit(t: &Task) -> Self {
        let mut f = Self::with_time(t.hour, t.minute);
        f.id = Some(t.id);
        f.name = t.name.clone();
        f.target = t.target.clone();
        f.date = t.date.max(f.date);
        f
    }
    fn to_task(&self) -> Result<Task, String> {
        let target = clean_target(&self.target);
        if target.is_empty() {
            return Err("Choose a file or program first.".into());
        }
        if !launch::is_link(&target) && !Path::new(&target).is_absolute() {
            return Err("Use “Choose file…” so the full location is filled in.".into());
        }
        if !launch::is_link(&target) && !Path::new(&target).exists() {
            return Err("That file was not found. Please choose it again.".into());
        }
        let t = self.build(target);
        if t.next.is_none() {
            return Err(PASSED.into());
        }
        Ok(t)
    }
    /// When it would open with what is chosen now.
    fn next(&self) -> Option<NaiveDateTime> {
        self.build(String::new()).next
    }
    fn build(&self, target: String) -> Task {
        let name = self.name.trim();
        let mut t = Task {
            id: self.id.unwrap_or(0),
            name: if name.is_empty() { default_name(&target) } else { name.into() },
            target,
            hour: self.hour12 % 12 + if self.pm { 12 } else { 0 },
            minute: self.minute,
            date: self.date,
            enabled: true,
            next: None,
            last: None,
        };
        t.set_enabled(true, now());
        t
    }
}

struct App {
    shared: Arc<Shared>,
    form: Option<Form>,
    deleting: Option<u64>,
    asking_to_close: bool,
    quitting: bool,
    autostart: Option<auto_launch::AutoLaunch>,
    starts_with_computer: bool,
    awake: Option<keepawake::KeepAwake>,
    notice: Option<String>,
    picked: (mpsc::Sender<Option<String>>, mpsc::Receiver<Option<String>>),
    picking: bool,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, shared: Arc<Shared>) -> Self {
        style(&cc.egui_ctx);
        start_clock(shared.clone(), cc.egui_ctx.clone());
        let autostart = make_autostart();
        let starts_with_computer = autostart.as_ref().is_some_and(|a| a.is_enabled().unwrap_or(false));
        let keep = shared.lock().keep_awake;
        let mut app = Self {
            shared, form: None, deleting: None, asking_to_close: false, quitting: false,
            autostart, starts_with_computer, awake: None, notice: None,
            picked: mpsc::channel(), picking: false,
        };
        if keep {
            app.set_awake(true);
        }
        app
    }

    fn set_awake(&mut self, on: bool) {
        self.awake = None;
        if on {
            match keepawake::Builder::default().idle(true).reason("Waiting for scheduled tasks")
                .app_name(APP).app_reverse_domain("app.clicklater").create()
            {
                Ok(k) => self.awake = Some(k),
                Err(_) => self.notice = Some("This computer did not allow the app to keep it awake.".into()),
            }
        }
        let mut store = self.shared.lock();
        store.keep_awake = self.awake.is_some();
        self.shared.save(&store);
    }

    fn pick_file(&mut self, _frame: &eframe::Frame, _ctx: &egui::Context) {
        let to_text = |p: PathBuf| p.to_string_lossy().into_owned();
        let dialog = rfd::FileDialog::new().set_title("Choose a file or program");
        // On Linux the file window is a separate program, so wait for it without freezing ours.
        #[cfg(target_os = "linux")]
        {
            let (tx, ctx) = (self.picked.0.clone(), _ctx.clone());
            std::thread::spawn(move || {
                let _ = tx.send(dialog.pick_file().map(to_text));
                ctx.request_repaint();
            });
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = self.picked.0.send(dialog.set_parent(_frame).pick_file().map(to_text));
        }
        self.picking = true;
    }

    fn header(&mut self, ui: &mut egui::Ui, count: usize) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new(APP).size(24.0).strong());
                ui.label(RichText::new(format!("{count} of {MAX_TASKS} scheduled")).color(MUTED));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let add = ui.add_enabled(count < MAX_TASKS, primary("+  Add"));
                if add.on_disabled_hover_text("You already have 10 waiting. Delete one to add another.").clicked() {
                    self.form = Some(Form::new());
                    self.deleting = None;
                }
            });
        });
    }

    fn list(&mut self, ui: &mut egui::Ui) {
        let mut store = self.shared.lock();
        let now = now();
        let mut changed = false;
        let (mut run, mut edit, mut delete) = (None, None, None);
        // Soonest first; switched-off tasks at the bottom.
        let mut order: Vec<usize> = (0..store.tasks.len()).collect();
        order.sort_by_key(|&i| {
            let t = &store.tasks[i];
            (t.next.is_none(), t.next, t.hour, t.minute, t.id)
        });
        for i in order {
            let t = &mut store.tasks[i];
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let mut on = t.enabled;
                    if toggle(ui, &mut on, &t.name).changed() {
                        if on && t.next_after(now).is_none() {
                            edit = Some(Form::edit(t)); // its date has passed: ask for a new one
                        } else {
                            t.set_enabled(on, now);
                            changed = true;
                        }
                    }
                    ui.add_space(6.0);
                    let time = now.date().and_hms_opt(t.hour, t.minute, 0).unwrap_or(now);
                    let color = if t.enabled { INK } else { MUTED };
                    ui.label(RichText::new(clock_text(time)).size(21.0).strong().color(color));
                    ui.add_space(6.0);
                    ui.add(egui::Label::new(RichText::new(&t.name).size(16.0).color(color)).truncate())
                        .on_hover_text(&t.target);
                });
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if self.deleting == Some(t.id) {
                            if ui.button("Keep").clicked() {
                                self.deleting = None;
                            }
                            if ui.button(RichText::new("Yes, delete").color(RED).strong()).clicked() {
                                delete = Some(t.id);
                            }
                        } else {
                            if ui.button("Delete").clicked() {
                                self.deleting = Some(t.id);
                            }
                            if ui.button("Edit").clicked() {
                                edit = Some(Form::edit(t));
                            }
                            if ui.button("Open now").on_hover_text("Try it without waiting").clicked() {
                                run = Some((t.id, t.target.clone()));
                            }
                        }
                        ui.with_layout(Layout::top_down(Align::Min), |ui| {
                            let when = match t.next {
                                Some(n) => format!("Opens {} ({})", day_text(n, now), wait_text(n - now)),
                                None if t.last.is_some() => "Finished".into(),
                                None => "Switched off".into(),
                            };
                            ui.add(egui::Label::new(RichText::new(when).color(MUTED)).truncate());
                            let line = |t: &NaiveDateTime| format!("{} at {}", day_text(*t, now), clock_text(*t));
                            let (text, color) = match &t.last {
                                None => return,
                                Some(Outcome::Opened(t)) => (format!("Opened {}", line(t)), GREEN),
                                Some(Outcome::Missed(t)) => (format!("Missed {} (was off)", line(t)), RED),
                                Some(Outcome::Failed(t, e)) => (format!("Did not open {}: {e}", line(t)), RED),
                            };
                            ui.add(egui::Label::new(RichText::new(&text).color(color)).truncate()).on_hover_text(&text);
                        });
                    });
                });
                if t.enabled {
                    unblock_help(ui, &t.target);
                }
            });
            ui.add_space(8.0);
        }
        if let Some(id) = delete {
            store.tasks.retain(|t| t.id != id);
            self.deleting = None;
            changed = true;
        }
        if changed {
            self.shared.save(&store);
        }
        drop(store);
        if let Some((id, target)) = run {
            self.shared.open_task(id, target, ui.ctx().clone());
        }
        if edit.is_some() {
            self.form = edit;
            self.deleting = None;
        }
    }

    fn form_screen(&mut self, ui: &mut egui::Ui, frame: &eframe::Frame) {
        let Some(mut f) = self.form.take() else { return };
        let (mut save, mut cancel, mut pick) = (false, false, false);
        ui.label(RichText::new(if f.id.is_some() { "Edit" } else { "Add to schedule" }).size(24.0).strong());
        ui.add_space(12.0);
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("What should open?").strong());
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    pick = ui.add_enabled(!self.picking, egui::Button::new("Choose file…")).clicked();
                    ui.add(egui::TextEdit::singleline(&mut f.target).desired_width(f32::INFINITY)
                        .margin(Margin::symmetric(8, 6)).hint_text(RichText::new("File, program or web link").color(HINT)));
                });
            });
            unblock_help(ui, &clean_target(&f.target));
            ui.add_space(14.0);

            ui.label(RichText::new("Which day?").strong());
            ui.horizontal(|ui| {
                // Today, tomorrow and the day after: always at least 48 hours ahead.
                let today = now().date();
                for (i, word) in ["Today, ", "Tomorrow, ", ""].into_iter().enumerate() {
                    let day = today + Duration::days(i as i64);
                    choice(ui, &mut f.date, day, &format!("{word}{}", day.format("%a %b %-d")));
                }
            });
            ui.add_space(14.0);

            ui.label(RichText::new("At what time?").strong());
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("hour").width(64.0).selected_text(f.hour12.to_string()).show_ui(ui, |ui| {
                    for h in 1..=12 {
                        ui.selectable_value(&mut f.hour12, h, h.to_string());
                    }
                });
                ui.label(":");
                egui::ComboBox::from_id_salt("minute").width(64.0).selected_text(format!("{:02}", f.minute)).show_ui(ui, |ui| {
                    for m in 0..60 {
                        ui.selectable_value(&mut f.minute, m, format!("{m:02}"));
                    }
                });
                ui.add_space(4.0);
                choice(ui, &mut f.pm, false, "AM");
                choice(ui, &mut f.pm, true, "PM");
            });
            ui.add_space(14.0);

            ui.label(RichText::new("Name (optional)").strong());
            let hint = match clean_target(&f.target) { t if t.is_empty() => "For example: Backup".into(), t => default_name(&t) };
            ui.add(egui::TextEdit::singleline(&mut f.name).desired_width(f32::INFINITY)
                .margin(Margin::symmetric(8, 6)).hint_text(RichText::new(hint).color(HINT)));
        });
        ui.add_space(8.0);
        match f.next() {
            Some(t) => ui.label(format!("Opens {} at {}  ({})", t.format("%A, %B %-d"), clock_text(t), wait_text(t - now()))),
            None => ui.label(RichText::new(PASSED).color(RED)),
        };
        if let Some(e) = f.error.as_ref().filter(|e| *e != PASSED) {
            ui.label(RichText::new(e).color(RED));
        }
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            save = ui.add(primary("Save")).clicked();
            cancel = ui.add(egui::Button::new("Cancel").min_size(vec2(84.0, 36.0))).clicked();
        });

        if pick {
            self.pick_file(frame, ui.ctx());
        }
        if save {
            match f.to_task() {
                Err(e) => f.error = Some(e),
                Ok(mut t) => {
                    let mut store = self.shared.lock();
                    if let Some(old) = store.tasks.iter_mut().find(|o| Some(o.id) == f.id) {
                        *old = t;
                    } else {
                        // Full: make room by clearing the oldest task that is no longer waiting.
                        if store.tasks.len() >= MAX_TASKS {
                            let old = (0..store.tasks.len()).filter(|&i| !store.tasks[i].enabled)
                                .min_by_key(|&i| (store.tasks[i].date, store.tasks[i].hour, store.tasks[i].minute));
                            match old {
                                Some(i) => drop(store.tasks.remove(i)),
                                None => return,
                            }
                        }
                        t.id = store.tasks.iter().map(|t| t.id).max().unwrap_or(0) + 1;
                        store.tasks.push(t);
                    }
                    self.shared.save(&store);
                    return;
                }
            }
        }
        if !cancel {
            self.form = Some(f);
        }
    }

    fn settings(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        let mut start = self.starts_with_computer;
        if ui.add_enabled(self.autostart.is_some(), egui::Checkbox::new(&mut start, "Start when I turn on the computer")).changed() {
            if let Some(a) = &self.autostart {
                match if start { a.enable() } else { a.disable() } {
                    Ok(()) => self.starts_with_computer = start,
                    Err(e) => self.notice = Some(format!("Could not change this: {e}")),
                }
            }
        }
        let mut awake = self.awake.is_some();
        if ui.checkbox(&mut awake, "Don’t let the computer go to sleep").changed() {
            self.notice = None;
            self.set_awake(awake);
        }
        let error = self.shared.save_error.lock().unwrap().clone().or(self.notice.clone());
        match error {
            Some(e) => ui.label(RichText::new(e).color(RED)),
            None => ui.label(RichText::new("Keep this app open. Minimized is fine.").color(MUTED)),
        };
        ui.add_space(6.0);
    }

    fn close_question(&mut self, ctx: &egui::Context) {
        egui::Modal::new("close".into()).frame(card().inner_margin(20)).show(ctx, |ui| {
            ui.set_width(330.0);
            ui.label(RichText::new("Keep the schedule running?").size(18.0).strong());
            ui.add_space(4.0);
            ui.label("If you quit, nothing will open until you start the app again.");
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if ui.add(primary("Minimize")).clicked() {
                    self.asking_to_close = false;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }
                if ui.add(egui::Button::new("Quit").min_size(vec2(76.0, 36.0))).clicked() {
                    self.quitting = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                if ui.add(egui::Button::new("Cancel").min_size(vec2(76.0, 36.0))).clicked() {
                    self.asking_to_close = false;
                }
            });
        });
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        // Closing would stop the schedule, so ask first when something is waiting.
        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting
            && self.shared.lock().tasks.iter().any(|t| t.enabled)
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.asking_to_close = true;
        }
        while let Ok(p) = self.picked.1.try_recv() {
            self.picking = false;
            if let (Some(p), Some(f)) = (p, &mut self.form) {
                f.target = p;
                f.error = None;
            }
        }
        // A file dropped on the window fills in the form.
        let dropped = ctx.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone()));
        if let Some(p) = dropped {
            if self.form.is_some() || waiting(&self.shared.lock()) < MAX_TASKS {
                self.form.get_or_insert_with(Form::new).target = p.to_string_lossy().into();
            }
        }

        let panel = egui::Frame::new().fill(BG).inner_margin(Margin::symmetric(20, 8));
        if self.form.is_none() {
            egui::TopBottomPanel::bottom("settings").frame(panel).show(ctx, |ui| self.settings(ui));
        }
        egui::CentralPanel::default().frame(panel.inner_margin(20)).show(ctx, |ui| {
            if self.form.is_some() {
                egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| self.form_screen(ui, frame));
                return;
            }
            let (count, waiting) = {
                let store = self.shared.lock();
                (store.tasks.len(), waiting(&store))
            };
            self.header(ui, waiting);
            ui.add_space(14.0);
            if count == 0 {
                ui.add_space(70.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("Nothing scheduled yet").size(18.0).strong());
                    ui.label(RichText::new("Press Add, or drop a file here, then pick a time.").color(MUTED));
                });
            } else {
                egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| self.list(ui));
            }
        });
        if self.asking_to_close {
            self.close_question(ctx);
        }
        ctx.request_repaint_after(std::time::Duration::from_secs(5)); // keeps "in 5 min" fresh
    }
}

// ---------- Look ----------

fn style(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Light);
    ctx.all_styles_mut(|s| {
        s.visuals = egui::Visuals::light();
        s.visuals.override_text_color = Some(INK);
        s.visuals.selection.bg_fill = Color32::from_rgb(205, 220, 250);
        s.visuals.selection.stroke = Stroke::new(1.0_f32, INK);
        let w = &mut s.visuals.widgets;
        for v in [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
            v.corner_radius = CornerRadius::same(7);
        }
        w.inactive.weak_bg_fill = Color32::WHITE;
        w.inactive.bg_fill = Color32::WHITE;
        w.inactive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(178, 186, 200));
        w.hovered.weak_bg_fill = Color32::from_rgb(236, 241, 250);
        w.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT);
        s.spacing.item_spacing = vec2(8.0, 6.0);
        s.spacing.button_padding = vec2(12.0, 6.0);
        s.spacing.interact_size.y = 30.0;
        s.spacing.icon_width = 18.0;
        for (kind, font) in s.text_styles.iter_mut() {
            font.size = if *kind == egui::TextStyle::Small { 12.0 } else { 14.5 };
        }
    });
    // Borrow fonts from the computer so file names in other scripts are readable.
    let mut fonts = egui::FontDefinitions::default();
    for p in [
        "C:/Windows/Fonts/Nirmala.ttc", "C:/Windows/Fonts/Nirmala.ttf", "C:/Windows/Fonts/segoeui.ttf",
        "C:/Windows/Fonts/msyh.ttc", "/System/Library/Fonts/Kohinoor.ttc",
        "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
        "/usr/share/fonts/truetype/noto/NotoSansDevanagari-Regular.ttf",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ] {
        if let Ok(bytes) = fs::read(p) {
            fonts.font_data.insert(p.into(), Arc::new(egui::FontData::from_owned(bytes)));
            fonts.families.entry(egui::FontFamily::Proportional).or_default().push(p.into());
        }
    }
    ctx.set_fonts(fonts);
}

/// If Windows would stop and ask before opening this file, say so now, while someone is here to fix it.
fn unblock_help(ui: &mut egui::Ui, target: &str) {
    // Look at the file at most every 2 seconds, not on every redraw.
    let key = egui::Id::new(("will ask", target));
    let time = ui.input(|i| i.time);
    let asks = match ui.data(|d| d.get_temp::<(f64, bool)>(key)) {
        Some((seen, asks)) if time - seen < 2.0 => asks,
        _ => {
            let asks = launch::windows_will_ask(target);
            ui.data_mut(|d| d.insert_temp(key, (time, asks)));
            asks
        }
    };
    if !asks {
        return;
    }
    ui.ctx().request_repaint_after(std::time::Duration::from_secs(2)); // notice when it is fixed
    ui.add_space(4.0);
    egui::Frame::new().fill(Color32::from_rgb(255, 246, 224)).corner_radius(7).inner_margin(10).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new("Windows will ask before opening this file").strong());
        ui.label("It would wait for you to press Run. If you trust this file, open its Properties, tick Unblock and press OK.");
        if ui.button("Open Properties").clicked() {
            launch::show_properties(target);
        }
    });
}

fn card() -> egui::Frame {
    egui::Frame::new().fill(Color32::WHITE).stroke(Stroke::new(1.0_f32, LINE)).corner_radius(10).inner_margin(14)
}

fn primary(text: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text).color(Color32::WHITE).strong())
        .fill(ACCENT).stroke(Stroke::NONE).min_size(vec2(84.0, 36.0))
}

fn pill(ui: &mut egui::Ui, on: bool, text: &str) -> egui::Response {
    let button = if on {
        egui::Button::new(RichText::new(text).color(Color32::WHITE)).fill(ACCENT)
    } else {
        egui::Button::new(text)
    };
    ui.add(button)
}

fn choice<T: PartialEq>(ui: &mut egui::Ui, value: &mut T, this: T, text: &str) {
    if pill(ui, *value == this, text).clicked() {
        *value = this;
    }
}

fn toggle(ui: &mut egui::Ui, on: &mut bool, name: &str) -> egui::Response {
    let (rect, mut r) = ui.allocate_exact_size(vec2(40.0, 22.0), egui::Sense::click());
    if r.clicked() {
        *on = !*on;
        r.mark_changed();
    }
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, *on, name));
    let t = ui.ctx().animate_bool(r.id, *on);
    let fill = if *on { ACCENT } else { Color32::from_rgb(150, 159, 175) };
    ui.painter().rect_filled(rect, 11.0, fill);
    let x = egui::lerp(rect.left() + 11.0..=rect.right() - 11.0, t);
    ui.painter().circle_filled(egui::pos2(x, rect.center().y), 8.0, Color32::WHITE);
    if r.has_focus() {
        ui.painter().rect_stroke(rect.expand(2.0), 13.0, Stroke::new(1.5_f32, INK), egui::StrokeKind::Outside);
    }
    r.on_hover_text(if *on { "On" } else { "Off" })
}

// ---------- Start ----------

fn make_autostart() -> Option<auto_launch::AutoLaunch> {
    let exe = std::env::current_exe().ok()?;
    auto_launch::AutoLaunchBuilder::new()
        .set_app_name("ClickLater").set_app_path(exe.to_str()?).set_args(&["--minimized"])
        .set_macos_launch_mode(auto_launch::MacOSLaunchMode::LaunchAgent)
        .build().ok()
}

fn main() -> eframe::Result {
    let dir = dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("ClickLater");
    let _ = fs::create_dir_all(&dir);

    // Only one copy may run, or every task would open twice.
    let lock = fs::OpenOptions::new().create(true).truncate(false).write(true).open(dir.join("lock"));
    if let Ok(file) = &lock {
        if let Err(fs::TryLockError::WouldBlock) = file.try_lock() {
            let _ = fs::write(dir.join("show"), "");
            return Ok(());
        }
    }
    let _ = fs::remove_file(dir.join("show"));

    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).unwrap_or_default();
    let minimized = std::env::args().any(|a| a == "--minimized");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title(APP).with_app_id("click-later")
            .with_inner_size([600.0, 620.0]).with_min_inner_size([500.0, 420.0]).with_icon(icon),
        centered: true,
        ..Default::default()
    };
    let shared = Arc::new(Shared::load(dir));
    eframe::run_native(APP, options, Box::new(move |cc| {
        if minimized {
            cc.egui_ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
        Ok(Box::new(App::new(cc, shared)))
    }))
}
