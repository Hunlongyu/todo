use std::io;

use cpui::{App, Color, IconName as Icon, Response, Side, Theme, Ui};

use crate::model::{INBOX_ID, Store, View};
use crate::platform;

mod dialogs;
mod tasks;
mod updates;

use updates::UpdatePanel;

pub const WINDOW_TITLE: &str = env!("CARGO_PKG_NAME");
const NAV: &str = "navigation";
const DIALOG: &str = "edit-dialog";
const RAIL: Color = Color::hex(0xf3f2ef);
pub const PAPER_RGB: u32 = 0xfcfcfa;

pub fn theme() -> Theme {
    Theme {
        background: Color::hex(PAPER_RGB),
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
        motion: 0.0,
        ..Theme::light().with_font_size(15.0)
    }
}

pub struct TodoApp {
    store: Store,
    screen: Screen,
}

impl TodoApp {
    pub fn new(store: Store) -> Self {
        Self {
            store,
            screen: Screen::default(),
        }
    }
}

struct TitleEdit {
    id: u64,
    text: String,
    had_focus: bool,
}

struct Screen {
    view: View,
    search: String,
    focus_search: bool,
    draft: String,
    edit: Option<TitleEdit>,
    show_completed: bool,
    locate: Option<u64>,
    highlighted: Option<u64>,
    prompt: Option<Prompt>,
    form_value: String,
    error: Option<String>,
    updates: UpdatePanel,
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
            show_completed: false,
            locate: None,
            highlighted: None,
            prompt: None,
            form_value: String::new(),
            error: None,
            updates: UpdatePanel::default(),
            actions: Vec::new(),
        }
    }
}

#[derive(Clone, Copy)]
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
    Prompt(Prompt),
    Confirm,
    Move(u64, u64),
    OpenUpdates,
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
        self.screen.updates.poll(ui);
        let (width, height) = ui.window_size();
        let narrow = width <= 720.0;
        let bar = if height <= 480.0 {
            36.0
        } else if narrow {
            46.0
        } else {
            42.0
        };
        if !narrow && ui.is_dialog_open(NAV) {
            ui.close_dialog(NAV);
        }
        let hidden_top = platform::window_chrome(
            WINDOW_TITLE,
            if narrow { 64.0 } else { 244.0 },
            bar,
            ui.is_dialog_open(NAV)
                || ui.is_dialog_open(DIALOG)
                || ui.is_dialog_open(updates::DIALOG_ID),
        );
        let screen = &mut self.screen;
        let store = &self.store;
        ui.row().fill().pt(hidden_top).children(|ui| {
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
                screen.window_bar(ui, store, narrow, bar);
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
            ui.sheet(NAV)
                .side(Side::Left)
                .size((width - 80.0).clamp(175.0, 274.0))
                .children(|ui| {
                    screen.navigation(ui, store, true);
                });
        }
        screen.dialog(ui, store);
        screen.updates.dialog(ui);
        let actions = std::mem::take(&mut screen.actions);
        for action in actions {
            if let Err(error) = screen.apply(action, &mut self.store, ui) {
                screen.error = Some(error.to_string());
                ui.request_repaint();
                break;
            }
            ui.request_repaint();
        }
    }
}

impl Screen {
    fn window_bar(&mut self, ui: &mut Ui<'_>, store: &Store, narrow: bool, height: f32) {
        ui.row()
            .w_fill()
            .h(height)
            .items_center()
            .pl(if narrow { 14 } else { 0 })
            .children(|ui| {
                if narrow {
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
                        .tooltip(format_args!("打开导航 · 当前列表：{location}"))
                        .aria_label("打开导航")
                        .clicked()
                    {
                        ui.open_dialog(NAV);
                    }
                }
            });
    }

    fn navigation(&mut self, ui: &mut Ui<'_>, store: &Store, compact: bool) {
        if compact {
            if icon_button(ui, Icon::Menu, "收起导航").clicked() {
                ui.close_dialog(NAV);
            }
            if ui
                .button("搜索任务")
                .icon(Icon::Search)
                .outline()
                .w_fill()
                .clicked()
            {
                self.focus_search = true;
                self.actions
                    .push(Action::Navigate(View::Search(self.search.clone())));
            }
        } else {
            self.search_input(ui);
        }
        ui.column().h(10);
        ui.scroll().fill().gap(2).children(|ui| {
            self.nav_item(ui, View::List(INBOX_ID), "任务", Icon::Inbox);
            self.nav_item(ui, View::Important, "重要", Icon::Star);
            let custom = store.lists().iter().filter(|list| list.id != INBOX_ID);
            if store.lists().iter().any(|list| list.id != INBOX_ID) {
                ui.column().w_fill().py(10).children(|ui| ui.separator());
            }
            for list in custom {
                ui.key(("nav-list", list.id), |ui| {
                    ui.row().w_fill().items_center().gap(2).children(|ui| {
                        let target = ui.column().w_fill().children(|ui| {
                            self.nav_item(ui, View::List(list.id), &list.name, Icon::List)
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
                if ui.button("检查更新").small().ghost().clicked() {
                    self.actions.push(Action::OpenUpdates);
                }
            });
    }

    fn nav_item(&mut self, ui: &mut Ui<'_>, dest: View, label: &str, icon: Icon) -> Response {
        let mut selection = self.view.clone();
        let response = ui
            .sidebar_item(&mut selection, dest.clone(), label)
            .icon(icon)
            .response();
        if response.changed() || response.clicked() {
            self.actions.push(Action::Navigate(dest));
        }
        response
    }

    fn search_input(&mut self, ui: &mut Ui<'_>) {
        let field = ui
            .text_input(&mut self.search)
            .icon(Icon::Search)
            .clearable()
            .placeholder("搜索任务")
            .aria_label("搜索任务")
            .w_fill()
            .response();
        if self.focus_search {
            ui.focus(&field);
            self.focus_search = false;
        }
        if field.changed()
            || field.submitted()
            || (field.focused() && !matches!(self.view, View::Search(_)))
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
            self.search_input(ui);
            ui.column().h(8);
        }
        self.tasks(ui, store, &visible);
        if self.prompt.is_none() {
            self.show_error(ui);
        }
        self.updates.notice(ui);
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
            Action::OpenUpdates => {
                ui.close_dialog(NAV);
                self.updates.open(ui);
            }
            Action::Move(task, list) => {
                store.move_task(task, list)?;
                ui.close_dialog(DIALOG);
                self.prompt = None;
            }
        }
        self.error = None;
        Ok(())
    }
}
