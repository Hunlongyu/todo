use cpui::{CursorIcon, Key, Rect, accesskit::Role};

use super::*;
use crate::model::Task;

fn star_button(ui: &mut Ui<'_>, task: &Task) -> Response {
    const ICON_SIZE: f32 = 19.0;
    const ACTIVATE: [Key; 2] = [Key::Space, Key::Enter];

    let action = if task.starred {
        "取消重要"
    } else {
        "标为重要"
    };
    let theme = ui.theme();
    let side = theme.control_height;
    let mut star = ui
        .canvas(side, side)
        .rounded(theme.radius)
        .keys(&ACTIVATE)
        .aria_role(Role::Button)
        .aria_label(format_args!("{action}：{}", task.title))
        .aria_value(if task.starred { "重要" } else { "普通" })
        .paint(|p| {
            let color = match (task.starred, p.response().hovered()) {
                (true, true) => Color::hex(0x435bc1),
                (true, false) | (false, true) => Color::hex(0x6078d6),
                (false, false) => theme.muted_foreground,
            };
            let inset = (side - ICON_SIZE) / 2.0;
            let rect = Rect::new(inset, inset, ICON_SIZE, ICON_SIZE);
            p.icon(Icon::Star, rect, color);
            if task.starred {
                // CPUI's star is outline-only. Fill its five arms from the optical center.
                let (x, y) = (side / 2.0, side / 2.0 + 0.6);
                for i in 0..5 {
                    let (sin, cos) = (i as f32 * std::f32::consts::TAU / 5.0).sin_cos();
                    p.line((x, y), (x + 4.2 * sin, y - 4.2 * cos), 3.6, color);
                }
            }
        });
    if star.hovered() {
        ui.set_cursor(CursorIcon::Pointer);
    }
    let by_key = ACTIVATE
        .into_iter()
        .any(|key| ui.key_pressed_on(&star, key));
    if star.clicked() || by_key {
        star.mark_changed();
    }
    ui.tooltip(&star, action);
    star
}

impl Screen {
    pub(super) fn tasks(&mut self, ui: &mut Ui<'_>, store: &Store, visible: &[&Task]) {
        let searching = matches!(self.view, View::Search(_));
        self.drag.begin_frame(ui);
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
        let (pending, completed) =
            visible.split_at(visible.partition_point(|task| !task.completed));
        let (_, viewport) = ui.column().fill().children_with_response(|ui| {
            ui.scroll().fill().gap(5).children(|ui| {
                self.task_rows(ui, store, pending, searching);
                if !completed.is_empty() && self.completed_header(ui, completed.len(), searching) {
                    self.task_rows(ui, store, completed, searching);
                }
            });
        });
        if let Some(action) = self.drag.finish_frame(ui, viewport.rect()) {
            self.actions.push(action);
        }
    }

    fn task_rows(&mut self, ui: &mut Ui<'_>, store: &Store, tasks: &[&Task], searching: bool) {
        for task in tasks {
            ui.key(("task", task.id), |ui| {
                self.task(ui, task, store.list_name(task.list_id), searching)
            });
        }
    }

    fn completed_header(&mut self, ui: &mut Ui<'_>, count: usize, searching: bool) -> bool {
        let name = format!("已完成（{count}）");
        if searching {
            ui.text(&name).text_sm().muted();
            return true;
        }
        let arrow = if self.show_completed {
            Icon::ChevronDown
        } else {
            Icon::ChevronRight
        };
        if ui
            .button(&name)
            .icon(arrow)
            .ghost()
            .aria_label("已完成")
            .clicked()
        {
            self.show_completed = !self.show_completed;
        }
        self.show_completed
    }

    fn task(&mut self, ui: &mut Ui<'_>, task: &Task, list: &str, search: bool) {
        let theme = ui.theme();
        let show_source = !matches!(self.view, View::List(_));
        let dragging = self.drag.selected(task.id);
        let editing = self.edit.as_ref().is_some_and(|edit| edit.id == task.id);
        let edge = if dragging || self.highlighted == Some(task.id) {
            theme.accent
        } else {
            theme.border
        };
        let background = if dragging {
            theme.surface.mix(theme.accent, 0.09)
        } else {
            theme.surface
        };
        let ((toggler, label, star), body) = ui
            .row()
            .w_fill()
            .min_h(if show_source { 60 } else { 48 })
            .px(6)
            .py(5)
            .gap(3)
            .items_center()
            .bg(background)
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
                if toggler.clicked() && self.drag.allows_click() {
                    self.actions
                        .push(Action::Complete(task.id, !task.completed));
                }
                if self.locate == Some(task.id) {
                    ui.focus(&toggler);
                    self.locate = None;
                }
                let label = if editing {
                    self.title_editor(ui, task);
                    None
                } else {
                    let label = task_label(ui, task, show_source.then_some(list));
                    if label.hovered() {
                        ui.set_cursor(CursorIcon::Pointer);
                    }
                    if label.clicked() && self.drag.allows_click() {
                        let action = if search {
                            Action::Locate(task.id, task.list_id, task.completed)
                        } else {
                            Action::Edit(task.id, task.title.clone())
                        };
                        self.actions.push(action);
                    }
                    Some(label)
                };
                let star = star_button(ui, task);
                if star.changed() && self.drag.allows_click() {
                    self.actions.push(Action::Star(task.id, !task.starred));
                }
                (toggler, label, star)
            });
        let draggable = !editing && !toggler.pressed() && !star.pressed();
        self.drag.row(ui, task, &body, toggler, draggable);
        if !self.drag.moving() {
            for target in [&body, &toggler, &star].into_iter().chain(label.as_ref()) {
                ui.context_menu(target)
                    .children(|ui| self.task_menu(ui, task, search));
            }
        }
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

fn task_label(ui: &mut Ui<'_>, task: &Task, source: Option<&str>) -> Response {
    let (_, label) = ui
        .column()
        .w_fill()
        .min_h(if source.is_some() { 48 } else { 36 })
        .justify_center()
        .children_with_response(|ui| {
            // Size the text to the space between the buttons, even for a single long word.
            ui.grid_cols(1).overflow_hidden().gap(2).children(|ui| {
                // At 100% Windows scaling, YaHei's 16 px hinting flattens the top of 制.
                ui.text(&task.title)
                    .text_size(17)
                    .when(task.completed, |text| text.muted());
                if let Some(list) = source {
                    ui.text(list).muted().text_size(12);
                }
            });
        });
    label
}
