use super::*;

impl Screen {
    pub(super) fn dialog(&mut self, ui: &mut Ui<'_>, store: &Store) {
        let Some(prompt) = self.prompt else {
            return;
        };
        let title = match prompt {
            Prompt::NewList => "新建列表",
            Prompt::RenameList(_) => "重命名列表",
            Prompt::DeleteList(_) => "删除列表",
            Prompt::MoveTask(_) => "移动到列表",
            Prompt::DeleteTask(_) => "删除任务",
        };
        ui.dialog(DIALOG).title(title).children(|ui| {
            let mut submit = false;
            match prompt {
                Prompt::NewList | Prompt::RenameList(_) => {
                    submit = ui
                        .text_input(&mut self.form_value)
                        .aria_label("列表名称")
                        .w_fill()
                        .placeholder("列表名称")
                        .autofocus()
                        .submitted();
                }
                Prompt::DeleteList(id) => {
                    ui.text(format_args!(
                        "删除「{}」后，其中的任务会移入默认「任务」列表。",
                        store.list_name(id)
                    ))
                    .w_fill();
                }
                Prompt::DeleteTask(id) => {
                    if let Some(task) = store.tasks().iter().find(|t| t.id == id) {
                        ui.text(format_args!("删除「{}」？", task.title)).w_fill();
                    }
                }
                Prompt::MoveTask(id) => {
                    let current = store
                        .tasks()
                        .iter()
                        .find(|task| task.id == id)
                        .map(|task| task.list_id);
                    ui.scroll()
                        .w_fill()
                        .h((store.lists().len() as f32 * 38.0).clamp(38.0, 180.0))
                        .children(|ui| {
                            for list in store.lists() {
                                let mut selected = current;
                                let row = ui
                                    .sidebar_item(&mut selected, Some(list.id), &list.name)
                                    .icon(Icon::List)
                                    .disabled(current == Some(list.id))
                                    .response();
                                if row.changed() {
                                    self.actions.push(Action::Move(id, list.id));
                                }
                            }
                        });
                }
            }
            self.show_error(ui);
            ui.row().w_fill().justify_end().gap(8).children(|ui| {
                if ui.button("取消").ghost().clicked() {
                    ui.close_dialog(DIALOG);
                }
                match prompt {
                    Prompt::MoveTask(_) => {}
                    Prompt::DeleteList(_) | Prompt::DeleteTask(_) => {
                        submit |= ui.button("删除").danger().clicked()
                    }
                    _ => {
                        let blank = self.form_value.trim().is_empty();
                        submit |= ui.button("保存").primary().disabled(blank).clicked();
                        submit &= !blank;
                    }
                }
            });
            if submit {
                self.actions.push(Action::Confirm);
            }
        });
        if !ui.is_dialog_open(DIALOG) {
            self.prompt = None;
            self.error = None;
        }
    }

    pub(super) fn confirm_dialog(&mut self, ui: &mut Ui<'_>, store: &mut Store) -> io::Result<()> {
        match self.prompt {
            Some(Prompt::NewList) => {
                let id = store.add_list(&self.form_value)?;
                self.view = View::List(id);
                self.search.clear();
                self.show_completed = false;
            }
            Some(Prompt::RenameList(id)) => store.rename_list(id, &self.form_value)?,
            Some(Prompt::DeleteList(id)) => {
                store.delete_list(id)?;
                if self.view == View::List(id) {
                    self.view = View::List(INBOX_ID);
                }
            }
            Some(Prompt::DeleteTask(id)) => store.delete_task(id)?,
            Some(Prompt::MoveTask(_)) | None => return Ok(()),
        }
        ui.close_dialog(DIALOG);
        self.prompt = None;
        Ok(())
    }
}
