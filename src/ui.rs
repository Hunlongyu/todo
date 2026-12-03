use std::{collections::HashMap, io};

use cpui::{App, Color, IconName as Icon, Place, Response, Side, Theme, Ui};

use crate::model::{INBOX_ID, Store, View};
use crate::{platform, restart::Restart};
use serde::{Deserialize, Serialize};

mod dialogs;
mod reorder;
mod settings;
mod tasks;
mod updates;

use updates::UpdatePanel;

pub const WINDOW_TITLE: &str = env!("CARGO_PKG_NAME");
const NAV: &str = "navigation";
const DIALOG: &str = "edit-dialog";
const RAIL: Color = Color::hex(0xf3f2ef);
const MOTION_SECONDS: f32 = 0.18;

pub fn theme() -> Theme {
    Theme {
        background: Color::hex(0xfcfcfa),
        foreground: Color::hex(0x292927),
        surface: Color::hex(0xffffff),
        muted: Color::hex(0xecece7),
        muted_foreground: Color::hex(0x666660),
        border: Color::hex(0xe4e3dd),
        border_strong: Color::hex(0xbcbcb4),
        secondary: Color::hex(0xe8eae4),
        secondary_foreground: Color::hex(0x37483d),
        accent: Color::hex(0x53675a),
        accent_hover: Color::hex(0x44564a),
        accent_active: Color::hex(0x35453b),
        ring: Color::hex(0x53675a).alpha(0.32),
        selection: Color::hex(0x53675a).alpha(0.22),
        radius: 5.0,
        row_height: 39.0,
        motion: MOTION_SECONDS,
        ..Theme::light().with_font_size(15.0)
    }
}

pub struct TodoApp {
    store: Store,
    screen: Screen,
    restart: Option<Restart>,
    resume_on_first_frame: bool,
}

impl TodoApp {
    pub fn new(store: Store) -> Self {
        Self {
            screen: Screen {
                view: store.last_list().clone(),
                ..Screen::default()
            },
            store,
            restart: None,
            resume_on_first_frame: false,
        }
    }

    #[cfg(test)]
    pub(crate) fn offer_update_for_test(&mut self, version: &str) {
        self.screen.updates.updater.offer_for_test(version);
    }

    pub fn with_restart(mut self, restart: Restart) -> Self {
        self.resume_on_first_frame = true;
        self.restart = Some(restart);
        self
    }
}

#[derive(Serialize, Deserialize)]
struct TitleEdit {
    id: u64,
    text: String,
    #[serde(skip)]
    had_focus: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Screen {
    view: View,
    search: String,
    #[serde(skip)]
    focus_search: bool,
    draft: String,
    edit: Option<TitleEdit>,
    #[serde(skip)]
    drag: reorder::TaskDrag,
    show_completed: bool,
    #[serde(skip)]
    locate: Option<u64>,
    highlighted: Option<u64>,
    prompt: Option<Prompt>,
    form_value: String,
    #[serde(skip)]
    error: Option<String>,
    #[serde(skip)]
    updates: UpdatePanel,
    #[serde(skip)]
    settings: settings::SettingsPanel,
    #[serde(skip)]
    actions: Vec<Action>,
}

impl Default for Screen {
    fn default() -> Self {
        Self {
            view: View::List(INBOX_ID),
            search: String::new(),
            focus_search: false,
            draft: String::new(),
            edit: None,
            drag: Default::default(),
            show_completed: false,
            locate: None,
            highlighted: None,
            prompt: None,
            form_value: String::new(),
            error: None,
            updates: UpdatePanel::default(),
            settings: settings::SettingsPanel::default(),
            actions: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Serialize, Deserialize)]
enum Prompt {
    NewList,
    RenameList(u64),
    DeleteList(u64),
    MoveTask(u64),
    DeleteTask(u64),
}

enum Action {
    Navigate(View),
    Locate(u64, u64, bool),
    Add,
    Edit(u64, String),
    SaveEdit(u64),
    Complete(u64, bool),
    Star(u64, bool),
    Reorder(u64, u64),
    Prompt(Prompt),
    Confirm,
    OpenSettings,
    Move(u64, u64),
}

fn icon_button(ui: &mut Ui<'_>, icon: Icon, label: &str) -> Response {
    ui.button(label)
        .icon(icon)
        .icon_only()
        .ghost()
        .tooltip(label)
        .aria_label(label)
        .response()
}

fn drawer_summary(ui: &mut Ui<'_>, pending: usize, short: bool) {
    let accent = ui.theme().accent;
    ui.row()
        .w_fill()
        .h(if short { 36 } else { 96 })
        .pl(4)
        .gap(if short { 8 } else { 12 })
        .items_center()
        .children(|ui| {
            let size = if short { 24 } else { 44 };
            ui.column()
                .size(size, size)
                .rounded_full()
                .bg(accent.alpha(0.12))
                .center()
                .children(|ui| {
                    ui.icon(Icon::SquareCheck)
                        .size(if short { 14 } else { 22 })
                        .text_color(accent);
                });
            let labels = if short {
                ui.row().items_center().gap(6)
            } else {
                ui.column().gap(2)
            };
            labels.children(|ui| {
                ui.text("本地待办").font_semibold();
                ui.text(format_args!("{pending} 项待完成"))
                    .text_size(12)
                    .muted();
            });
        });
}

impl App for TodoApp {
    fn close_requested(&mut self, _: cpui::Window) -> bool {
        match self.screen.finish_edit(&mut self.store) {
            Ok(()) => true,
            Err(error) => {
                self.screen.error = Some(error.to_string());
                false
            }
        }
    }

    fn ui(&mut self, ui: &mut Ui<'_>) {
        platform::attach_window(WINDOW_TITLE);
        if let Some(enabled) = platform::take_motion_preference() {
            ui.set_theme(Theme {
                motion: if enabled { MOTION_SECONDS } else { 0.0 },
                ..ui.theme()
            });
        }
        if std::mem::take(&mut self.resume_on_first_frame)
            && let Some(restart) = &self.restart
        {
            match restart.recover::<Screen>() {
                Ok(Some(screen)) => {
                    self.screen = screen;
                    if let View::List(id) = &self.screen.view
                        && self.store.list_name(*id).is_empty()
                    {
                        self.screen.view = self.store.last_list().clone();
                    }
                    if let Err(error) = self.store.remember_list(&self.screen.view) {
                        self.screen.error = Some(error.to_string());
                    }
                    if self.screen.prompt.is_some() {
                        ui.open_dialog(DIALOG);
                    }
                }
                Ok(None) => {}
                Err(err) => self.screen.error = Some(format!("无法恢复更新前的窗口：{err}")),
            }
        }
        self.screen.updates.poll(ui);
        let (width, height) = ui.window_size();
        let narrow = width <= 720.0;
        if !narrow && ui.is_dialog_open(NAV) {
            ui.close_dialog(NAV);
        }
        let screen = &mut self.screen;
        let store = &self.store;
        ui.row().fill().children(|ui| {
            if !narrow {
                ui.column()
                    .w(243)
                    .h_fill()
                    .px(12)
                    .pt(10)
                    .pb(15)
                    .bg(RAIL)
                    .children(|ui| {
                        screen.navigation(ui, store, false);
                    });
                let edge = ui.theme().border;
                ui.column().w(1).h_fill().bg(edge);
            }
            ui.column().fill().children(|ui| {
                if narrow {
                    screen.navigation_bar(ui, store);
                }
                let pad = if narrow {
                    (width * 0.0445).clamp(16.0, 25.0)
                } else {
                    28.0
                };
                let bottom = if height <= 480.0 { 12.0 } else { 20.0 };
                ui.column().fill().px(pad).pt(6).pb(bottom).children(|ui| {
                    screen.content(ui, store, narrow);
                });
            });
        });
        if narrow {
            // The sheet owns the fading scrim, focus trap, Escape and outside clicks.
            // Its panel fades too, so place the opaque navigation above it on its own layer.
            ui.key("navigation-modal", |ui| {
                ui.sheet(NAV).side(Side::Left).size(0).children(|_| {});
            });
            let panel_width = (width * 0.74).min(280.0);
            let open = ui.is_dialog_open(NAV);
            // Keep the transition declared while closed so the first opening starts offscreen.
            let shown = ui.animate("navigation-slide", if open { 1.0 } else { 0.0 });
            if shown > 0.0 {
                ui.overlay(Place::Edge(Side::Left))
                    .offset((shown - 1.0) * panel_width, 0)
                    .w(panel_width)
                    .h(height)
                    .disabled(!open)
                    .bg(RAIL)
                    .px(12)
                    .pb(8)
                    .children(|ui| screen.navigation(ui, store, true));
            }
        }
        screen.dialog(ui, store);
        screen.settings.dialog(ui, &mut screen.updates);
        let actions = std::mem::take(&mut screen.actions);
        for action in actions {
            if let Err(error) = screen.apply(action, &mut self.store, ui) {
                screen.error = Some(error.to_string());
                ui.request_repaint();
                break;
            }
            ui.request_repaint();
        }
        // Complete any edit/input events in this frame before capturing the session.
        if screen.updates.ready_to_restart()
            && ui.input().preedit.is_empty()
            && let Some(restart) = &self.restart
        {
            match restart.request(screen) {
                Ok(()) => {
                    self.restart = None;
                    ui.close_window();
                }
                Err(err) => {
                    screen.updates.restart_failed(err);
                    ui.request_repaint();
                }
            }
        }
    }
}

impl Screen {
    fn navigation_bar(&mut self, ui: &mut Ui<'_>, store: &Store) {
        ui.row()
            .w_fill()
            .h(32)
            .items_center()
            .pl(14)
            .children(|ui| {
                let location = match &self.view {
                    View::Important => "重要",
                    View::List(id) => store.list_name(*id),
                    View::Search(_) => "搜索",
                };
                if ui
                    .button("打开导航")
                    .icon(Icon::Menu)
                    .icon_only()
                    .ghost()
                    .small()
                    .tooltip(format_args!("打开导航 · 当前列表：{location}"))
                    .aria_label("打开导航")
                    .clicked()
                {
                    ui.open_dialog(NAV);
                }
                if self.updates.visible() && !ui.is_dialog_open(NAV) {
                    self.updates.install_button(ui, true);
                }
            });
    }

    fn navigation(&mut self, ui: &mut Ui<'_>, store: &Store, compact: bool) {
        let short = compact && ui.window_size().1 <= 480.0;
        let mut counts = HashMap::new();
        let mut important = 0;
        if compact {
            for task in store.tasks().iter().filter(|task| !task.completed) {
                *counts.entry(task.list_id).or_insert(0usize) += 1;
                important += usize::from(task.starred);
            }
            ui.row()
                .w_fill()
                .h(if short { 32 } else { 40 })
                .items_center()
                .children(|ui| {
                    if icon_button(ui, Icon::Menu, "收起导航").clicked() {
                        ui.close_dialog(NAV);
                    }
                });
            drawer_summary(ui, counts.values().sum(), short);
        }
        self.search_input(ui, compact);
        ui.column().h(if short { 6 } else { 10 });
        let count = |id| compact.then(|| counts.get(&id).copied().unwrap_or(0));
        ui.scroll().fill().gap(2).children(|ui| {
            self.nav_item(
                ui,
                View::List(INBOX_ID),
                "任务",
                Icon::Inbox,
                count(INBOX_ID),
            );
            self.nav_item(
                ui,
                View::Important,
                "重要",
                Icon::Star,
                compact.then_some(important),
            );
            let custom = store.lists().iter().filter(|list| list.id != INBOX_ID);
            if store.lists().iter().any(|list| list.id != INBOX_ID) {
                ui.column()
                    .w_fill()
                    .py(if short { 6 } else { 10 })
                    .children(|ui| ui.separator());
            }
            for list in custom {
                ui.key(("nav-list", list.id), |ui| {
                    ui.row().w_fill().items_center().gap(2).children(|ui| {
                        let target = ui.column().w_fill().children(|ui| {
                            self.nav_item(
                                ui,
                                View::List(list.id),
                                &list.name,
                                Icon::List,
                                count(list.id),
                            )
                        });
                        ui.context_menu(&target)
                            .children(|ui| self.list_menu(ui, list.id));
                        let more = icon_button(ui, Icon::More, &format!("列表选项：{}", list.name));
                        ui.dropdown_menu(&more)
                            .children(|ui| self.list_menu(ui, list.id));
                    });
                });
            }
        });
        ui.row()
            .w_fill()
            .items_center()
            .justify_between()
            .children(|ui| {
                if ui.button("新建列表").icon(Icon::Plus).ghost().clicked() {
                    self.actions.push(Action::Prompt(Prompt::NewList));
                }
                ui.row().items_center().gap(2).children(|ui| {
                    self.updates.install_button(ui, true);
                    if ui
                        .button("设置")
                        .icon(Icon::Gear)
                        .icon_only()
                        .small()
                        .ghost()
                        .aria_label("设置")
                        .tooltip("设置")
                        .clicked()
                    {
                        self.actions.push(Action::OpenSettings);
                    }
                });
            });
    }

    fn nav_item(
        &mut self,
        ui: &mut Ui<'_>,
        dest: View,
        label: &str,
        icon: Icon,
        count: Option<usize>,
    ) -> Response {
        let mut selection = self.view.clone();
        let response = ui.row().w_fill().items_center().children(|ui| {
            if count.is_some() {
                let accent = ui.theme().accent;
                let mark = ui.column().w(3).h(18).rounded(2);
                if selection == dest {
                    mark.bg(accent);
                }
            }
            let mut item = ui
                .sidebar_item(&mut selection, dest.clone(), label)
                .icon(icon);
            if let Some(n) = count.filter(|n| *n > 0) {
                item = item.badge(n);
            }
            item.response()
        });
        if response.changed() || response.clicked() {
            self.actions.push(Action::Navigate(dest));
        }
        response
    }

    fn search_input(&mut self, ui: &mut Ui<'_>, in_drawer: bool) {
        let field = ui
            .text_input(&mut self.search)
            .icon(Icon::Search)
            .clearable()
            .placeholder("搜索任务")
            .aria_label("搜索任务")
            .w_fill()
            .response();
        if self.focus_search && !in_drawer {
            ui.focus(&field);
            self.focus_search = false;
        }
        if in_drawer && (field.changed() || field.submitted()) {
            self.focus_search = true;
            self.actions
                .push(Action::Navigate(View::Search(self.search.clone())));
        } else if !in_drawer
            && (field.changed()
                || field.submitted()
                || (field.focused() && !matches!(self.view, View::Search(_))))
        {
            let next = View::Search(self.search.clone());
            if self.view != next {
                self.actions.push(Action::Navigate(next));
            }
        }
    }

    fn content(&mut self, ui: &mut Ui<'_>, store: &Store, narrow: bool) {
        let blank_search = matches!(&self.view, View::Search(query) if query.trim().is_empty());
        let visible = if blank_search {
            Vec::new()
        } else {
            store.visible(&self.view)
        };
        if narrow && matches!(self.view, View::Search(_)) {
            self.search_input(ui, false);
            ui.column().h(8);
        }
        self.tasks(ui, store, &visible);
        if self.prompt.is_none() {
            self.show_error(ui);
        }
        ui.column().h(8);
        ui.key("quick-add", |ui| {
            let field = ui
                .text_input(&mut self.draft)
                .large()
                .icon(Icon::Plus)
                .w_fill()
                .placeholder("添加任务")
                .aria_label("添加任务")
                .response();
            if field.submitted() && !self.draft.trim().is_empty() {
                self.actions.push(Action::Add);
                ui.focus(&field);
            }
        });
    }

    fn list_menu(&mut self, ui: &mut Ui<'_>, id: u64) {
        if ui.menu_item("重命名列表").icon(Icon::Edit).clicked() {
            self.actions.push(Action::Prompt(Prompt::RenameList(id)));
        }
        if ui
            .menu_item("删除列表")
            .icon(Icon::Trash)
            .danger()
            .clicked()
        {
            self.actions.push(Action::Prompt(Prompt::DeleteList(id)));
        }
    }

    fn show_error(&mut self, ui: &mut Ui<'_>) {
        if let Some(error) = self.error.as_deref() {
            let warning = ui.theme().danger;
            let dismiss = ui.row().w_fill().items_center().gap(5).children(|ui| {
                ui.text(error).w_fill().text_sm().text_color(warning);
                icon_button(ui, Icon::Close, "关闭提示").clicked()
            });
            if dismiss {
                self.error = None;
            }
        }
    }

    fn finish_edit(&mut self, store: &mut Store) -> io::Result<()> {
        if let Some(edit) = self.edit.as_ref() {
            let original = store.tasks().iter().find(|task| task.id == edit.id);
            if original.is_some_and(|task| edit.text.trim() != task.title) {
                store.rename_task(edit.id, &edit.text)?;
            }
            self.edit = None;
        }
        Ok(())
    }

    fn apply(&mut self, action: Action, store: &mut Store, ui: &mut Ui<'_>) -> io::Result<()> {
        match action {
            Action::Navigate(view) => {
                self.finish_edit(store)?;
                if self.view != view {
                    self.show_completed = false;
                    self.highlighted = None;
                }
                if !matches!(&view, View::Search(_)) {
                    self.search.clear();
                }
                self.view = view;
                ui.close_dialog(NAV);
            }
            Action::Locate(id, list, completed) => {
                self.finish_edit(store)?;
                self.view = View::List(list);
                self.search.clear();
                self.locate = Some(id);
                self.highlighted = Some(id);
                self.show_completed |= completed;
            }
            Action::Add => {
                let list = if let View::List(id) = self.view {
                    id
                } else {
                    INBOX_ID
                };
                store.add_task(&self.draft, list, self.view == View::Important)?;
                self.draft.clear();
                if matches!(self.view, View::Search(_)) {
                    self.view = View::List(list);
                    self.search.clear();
                }
            }
            Action::Edit(id, text) => {
                self.finish_edit(store)?;
                self.edit = Some(TitleEdit {
                    id,
                    text,
                    had_focus: false,
                });
                self.highlighted = None;
            }
            Action::SaveEdit(id) => {
                if self.edit.as_ref().is_some_and(|edit| edit.id == id) {
                    self.finish_edit(store)?;
                }
            }
            Action::Complete(id, value) => {
                self.finish_edit(store)?;
                store.set_completed(id, value)?;
            }
            Action::Star(id, value) => {
                self.finish_edit(store)?;
                store.set_starred(id, value)?;
            }
            Action::Reorder(id, target) => {
                self.finish_edit(store)?;
                store.reorder_task(&self.view, id, target)?;
                self.locate = Some(id);
            }
            Action::Prompt(prompt) => {
                self.finish_edit(store)?;
                self.form_value = match prompt {
                    Prompt::RenameList(id) => store.list_name(id).to_owned(),
                    _ => String::new(),
                };
                self.prompt = Some(prompt);
                ui.close_dialog(NAV);
                ui.open_dialog(DIALOG);
            }
            Action::Confirm => self.confirm_dialog(ui, store)?,
            Action::OpenSettings => {
                ui.close_dialog(NAV);
                self.settings.open(ui);
            }
            Action::Move(task, list) => {
                store.move_task(task, list)?;
                ui.close_dialog(DIALOG);
                self.prompt = None;
            }
        }
        self.error = None;
        store.remember_list(&self.view)
    }
}
