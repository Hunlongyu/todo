use cpui::{CursorIcon, Key};

use super::*;
use crate::model::Task;

impl Screen {
    pub(super) fn tasks(&mut self, ui: &mut Ui<'_>, store: &Store, visible: &[&Task]) {
        let searching = matches!(self.view, View::Search(_));
        if visible.is_empty() {
            let message = match &self.view {
                View::Important => "标为重要的任务会显示在这里。",
                View::Search(query) if query.trim().is_empty() => "输入任务标题，查找所有列表。",
                View::Search(_) => "没有找到匹配的任务。",
                View::List(_) => "从下方添加第一项任务。",
            };
            ui.column().fill().center().children(|ui| {
                ui.text(message).muted().text_size(14);
            });
            return;
        }
        let completed = visible.iter().filter(|task| task.completed).count();
        ui.scroll().fill().gap(5).children(|ui| {
            for task in visible.iter().filter(|task| !task.completed) {
                ui.key(("task", task.id), |ui| {
                    self.task(ui, task, store.list_name(task.list_id), searching)
                });
            }
            if completed > 0 {
                let name = format!("已完成（{completed}）");
                let expanded = self.show_completed || searching;
                let arrow = if expanded {
                    Icon::ChevronDown
                } else {
                    Icon::ChevronRight
                };
                if searching {
                    ui.text(&name).text_sm().muted();
                } else if ui
                    .button(&name)
                    .icon(arrow)
                    .ghost()
                    .aria_label("已完成")
                    .clicked()
                {
                    self.show_completed = !self.show_completed;
                }
                if expanded {
                    for task in visible.iter().filter(|task| task.completed) {
                        ui.key(("task", task.id), |ui| {
                            self.task(ui, task, store.list_name(task.list_id), searching)
                        });
                    }
                }
            }
        });
    }

    fn task(&mut self, ui: &mut Ui<'_>, task: &Task, list: &str, search: bool) {
        let theme = ui.theme();
        let show_source = !matches!(self.view, View::List(_));
        let located = self.highlighted == Some(task.id);
        let edge = if located { theme.accent } else { theme.border };
        let (_, body) = ui
            .row()
            .w_fill()
            .min_h(if show_source { 60 } else { 48 })
            .px(6)
            .py(5)
            .gap(3)
            .items_center()
            .bg(theme.surface)
            .border(1, edge)
            .rounded(6)
            .children_with_response(|ui| {
                let status = if task.completed { "恢复" } else { "完成" };
                let icon = if task.completed {
                    Icon::SquareCheck
                } else {
                    Icon::Circle
                };
                let toggler = icon_button(ui, icon, &format!("{status}：{}", task.title));
                if toggler.clicked() {
                    self.actions
                        .push(Action::Complete(task.id, !task.completed));
                }
                if self.locate == Some(task.id) {
                    ui.focus(&toggler);
                    self.locate = None;
                }
                if self.edit.as_ref().is_some_and(|edit| edit.id == task.id) {
                    self.title_editor(ui, task);
                } else {
                    let (_, label) = ui
                        .column()
                        .w_fill()
                        .min_h(if show_source { 48 } else { 36 })
                        .gap(2)
                        .justify_center()
                        .children_with_response(|ui| {
                            ui.text(&task.title)
                                .text_size(16)
                                .when(task.completed, |text| text.muted())
                                .truncate()
                                .w_fill();
                            if show_source {
                                ui.text(list).muted().text_size(12).truncate().w_fill();
                            }
                        });
                    if label.hovered() {
                        ui.set_cursor(CursorIcon::Pointer);
                    }
                    if label.clicked() {
                        let action = if search {
                            Action::Locate(task.id, task.list_id, task.completed)
                        } else {
                            Action::Edit(task.id, task.title.clone())
                        };
                        self.actions.push(action);
                    }
                    ui.context_menu(&label)
                        .children(|ui| self.task_menu(ui, task, search));
                }
                let star = if task.starred {
                    "取消重要"
                } else {
                    "标为重要"
                };
                let label = format!("{star}：{}", task.title);
                let mut selected = task.starred;
                if ui
                    .toggle(&mut selected, &label)
                    .icon(Icon::Star)
                    .icon_only()
                    .tooltip(star)
                    .aria_label(&label)
                    .changed()
                {
                    self.actions.push(Action::Star(task.id, selected));
                }
                let more = icon_button(ui, Icon::More, &format!("更多操作：{}", task.title));
                ui.dropdown_menu(&more)
                    .children(|ui| self.task_menu(ui, task, search));
            });
        ui.context_menu(&body)
            .children(|ui| self.task_menu(ui, task, search));
    }

    fn title_editor(&mut self, ui: &mut Ui<'_>, task: &Task) {
        let Some(edit) = self.edit.as_mut() else {
            return;
        };
        let field = ui
            .text_input(&mut edit.text)
            .w_fill()
            .autofocus()
            .aria_label("任务标题")
            .response();
        if ui.input().preedit.is_empty()
            && (ui.key_pressed_on(&field, Key::Escape)
                || (self.error.is_some() && ui.key_pressed(Key::Escape)))
        {
            self.edit = None;
            self.error = None;
            ui.request_repaint();
        } else if field.submitted() || (edit.had_focus && !field.focused()) {
            edit.had_focus = false;
            self.actions.push(Action::SaveEdit(task.id));
        } else {
            edit.had_focus |= field.focused();
        }
    }

    fn task_menu(&mut self, ui: &mut Ui<'_>, task: &Task, search: bool) {
        if search && ui.menu_item("前往所属列表").icon(Icon::List).clicked() {
            self.actions
                .push(Action::Locate(task.id, task.list_id, task.completed));
        }
        if ui.menu_item("编辑标题").icon(Icon::Edit).clicked() {
            self.actions.push(Action::Edit(task.id, task.title.clone()));
        }
        if ui.menu_item("移动到列表").icon(Icon::Folder).clicked() {
            self.actions.push(Action::Prompt(Prompt::MoveTask(task.id)));
        }
        ui.menu_separator();
        if ui
            .menu_item("删除任务")
            .icon(Icon::Trash)
            .danger()
            .clicked()
        {
            self.actions
                .push(Action::Prompt(Prompt::DeleteTask(task.id)));
        }
    }
}
