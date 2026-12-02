use super::{Icon, Ui};
use crate::update::{UpdateStatus, Updater};

#[derive(Default)]
pub(super) struct UpdatePanel {
    pub(super) updater: Updater,
    restart_error: Option<String>,
}

impl UpdatePanel {
    pub(super) fn poll(&mut self, ui: &Ui<'_>) {
        self.updater.poll(ui.waker());
    }

    pub(super) fn visible(&self) -> bool {
        matches!(
            self.updater.status(),
            UpdateStatus::Available(_)
                | UpdateStatus::Installing
                | UpdateStatus::Installed(_)
                | UpdateStatus::InstallFailed(_)
        )
    }

    pub(super) fn settings_row(&mut self, ui: &mut Ui<'_>) {
        ui.row().w_fill().items_center().gap(8).children(|ui| {
            ui.column().w_fill().gap(2).children(|ui| {
                ui.text(concat!("当前版本 v", env!("CARGO_PKG_VERSION")));
                match self.updater.status() {
                    UpdateStatus::Current => {
                        ui.text("已是最新版本").text_sm().muted();
                    }
                    UpdateStatus::Available(version) => {
                        ui.text(format_args!("发现新版本 v{version}"))
                            .text_sm()
                            .muted()
                            .w_fill();
                    }
                    UpdateStatus::CheckFailed(error) => {
                        let color = ui.theme().danger;
                        ui.text("检查失败，请重试")
                            .text_sm()
                            .text_color(color)
                            .tooltip(error);
                    }
                    UpdateStatus::InstallFailed(error) => {
                        let color = ui.theme().danger;
                        ui.text("更新失败，请重试")
                            .text_sm()
                            .text_color(color)
                            .tooltip(error);
                    }
                    _ => {}
                }
            });
            if self.visible() {
                ui.key("settings-install", |ui| self.install_button(ui, false));
            } else {
                let checking = matches!(self.updater.status(), UpdateStatus::Checking);
                let label = if checking {
                    "正在检查…"
                } else {
                    "检查更新"
                };
                if ui
                    .button(label)
                    .small()
                    .outline()
                    .loading(checking)
                    .clicked()
                {
                    self.updater.check(ui.waker());
                    ui.request_repaint();
                }
            }
        });
    }

    pub(super) fn install_button(&mut self, ui: &mut Ui<'_>, icon_only: bool) {
        let (icon, label, tip, busy) = match self.updater.status() {
            UpdateStatus::Available(version) => (
                Icon::DownloadLine,
                "更新并重启",
                format!("更新至 v{} 并重启", version.trim_start_matches('v')),
                false,
            ),
            UpdateStatus::Installing => (
                Icon::Loader,
                "正在更新",
                "正在下载并安装更新，完成后重启".into(),
                true,
            ),
            UpdateStatus::InstallFailed(error) => (
                Icon::Refresh,
                "重试更新",
                format!("{error}。点击重试更新"),
                false,
            ),
            UpdateStatus::Installed(_) => match &self.restart_error {
                Some(error) => (
                    Icon::Refresh,
                    "重试重启",
                    format!("无法重启：{error}。点击重试"),
                    false,
                ),
                None => (Icon::Loader, "正在重启", "正在重启应用".into(), true),
            },
            _ => return,
        };
        let button = ui
            .button(label)
            .icon(icon)
            .small()
            .loading(busy)
            .tooltip(tip);
        let button = if icon_only {
            button.icon_only().ghost().aria_label(label)
        } else {
            button.outline()
        };
        if button.clicked() {
            if self.restart_error.is_some() {
                self.restart_error = None;
            } else {
                self.updater.install(ui.waker());
            }
            ui.request_repaint();
        }
    }

    pub(super) fn ready_to_restart(&self) -> bool {
        self.restart_error.is_none() && matches!(self.updater.status(), UpdateStatus::Installed(_))
    }

    pub(super) fn restart_failed(&mut self, error: std::io::Error) {
        self.restart_error = Some(error.to_string());
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        model::{INBOX_ID, Store, View},
        restart::Restart,
        ui::{Prompt, Screen, TitleEdit, TodoApp, theme},
    };
    use cpui::{Context, Offscreen};

    #[test]
    fn first_frame_restores_unsubmitted_edits_after_an_update_restart() {
        for form_open in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let restart = Restart::new(dir.path()).unwrap();
            let mut store = Store::open(dir.path()).unwrap();
            let task = store.add_task("原标题", INBOX_ID, true).unwrap();
            let screen = Screen {
                view: View::Important,
                draft: "未提交的新任务".into(),
                prompt: form_open.then_some(Prompt::NewList),
                form_value: "写到一半的列表".into(),
                edit: (!form_open).then(|| TitleEdit {
                    id: task,
                    text: "正在修改的标题".into(),
                    had_focus: true,
                }),
                ..Default::default()
            };
            restart.request(&screen).unwrap();
            let mut app = TodoApp::new(store).with_restart(restart);
            let mut surface = Offscreen::new(400.0, 680.0, 1.0).unwrap();
            let mut context = Context::new(theme());
            context.frame(&mut surface, &mut app);
            context.frame(&mut surface, &mut app);
            let nodes = context.accessibility().nodes;
            let (label, value) = if form_open {
                ("列表名称", "写到一半的列表")
            } else {
                ("任务标题", "正在修改的标题")
            };
            assert!(
                nodes.iter().any(|(_, node)| {
                    node.label() == Some(label) && node.value() == Some(value)
                })
            );
            assert_eq!(app.screen.draft, "未提交的新任务");
            assert_eq!(app.screen.view, View::Important);
            assert_eq!(app.store.tasks()[0].title, "原标题");
        }
    }
}
