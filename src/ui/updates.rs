use super::{Icon, Ui, icon_button};
use crate::update::{UpdateStatus, Updater};

pub(super) const DIALOG_ID: &str = "software-update";
const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Default)]
pub(super) struct UpdatePanel {
    updater: Updater,
    dismissed: Option<String>,
    setting_error: Option<String>,
}

impl UpdatePanel {
    pub(super) fn poll(&mut self, ui: &Ui<'_>) {
        self.updater.poll(ui.waker());
    }

    pub(super) fn open(&mut self, ui: &mut Ui<'_>) {
        self.setting_error = None;
        if matches!(
            self.updater.status(),
            UpdateStatus::Idle
                | UpdateStatus::Checking
                | UpdateStatus::Current
                | UpdateStatus::Failed(_)
        ) {
            self.updater.check(ui.waker());
        }
        ui.open_dialog(DIALOG_ID);
    }

    pub(super) fn notice(&mut self, ui: &mut Ui<'_>) {
        let (version, installed) = match self.updater.status() {
            UpdateStatus::Available(version) => (version.as_str(), false),
            UpdateStatus::Installed(version) => (version.as_str(), true),
            _ => return,
        };
        if self.dismissed.as_deref() == Some(version) || ui.is_dialog_open(DIALOG_ID) {
            return;
        }
        let display_version = version.trim_start_matches('v');
        ui.row().w_fill().items_center().gap(4).children(|ui| {
            if installed {
                ui.text(format_args!("v{display_version} 已安装，下次启动生效。"))
                    .text_sm()
                    .w_fill();
            } else {
                ui.text(format_args!("有新版本 v{display_version}"))
                    .text_sm()
                    .w_fill();
                if ui.button("查看更新").small().ghost().clicked() {
                    ui.open_dialog(DIALOG_ID);
                }
            }
            if icon_button(ui, Icon::Close, "关闭更新提示").clicked() {
                self.dismissed = Some(version.to_owned());
            }
        });
    }

    pub(super) fn dialog(&mut self, ui: &mut Ui<'_>) {
        ui.dialog(DIALOG_ID).title("软件更新").children(|ui| {
            match self.updater.status() {
                UpdateStatus::Idle => {
                    ui.text(format_args!("当前版本 v{CURRENT_VERSION}。"));
                }
                UpdateStatus::Checking => {
                    ui.text("正在检查新版本…");
                }
                UpdateStatus::Current => {
                    ui.text(format_args!("当前已是最新版本 v{CURRENT_VERSION}。"));
                }
                UpdateStatus::Available(version) => {
                    let version = version.trim_start_matches('v');
                    ui.text(format_args!("可从 v{CURRENT_VERSION} 更新到 v{version}。"))
                        .w_fill();
                }
                UpdateStatus::Installing => {
                    ui.text("正在下载并安装更新…");
                }
                UpdateStatus::Installed(version) => {
                    let version = version.trim_start_matches('v');
                    ui.text(format_args!("v{version} 已安装，下次启动时生效。"))
                        .w_fill();
                }
                UpdateStatus::Failed(message) => {
                    ui.text(message).w_fill();
                }
            }
            let mut automatic = self.updater.automatic();
            if ui.switch(&mut automatic, "自动更新").changed() {
                self.setting_error = self
                    .updater
                    .set_automatic(automatic)
                    .err()
                    .map(|error| format!("无法保存更新设置：{error}"));
            }
            ui.text("开启后在后台下载并安装新版，下次启动生效。")
                .text_sm()
                .muted()
                .w_fill();
            if let Some(error) = &self.setting_error {
                let danger = ui.theme().danger;
                ui.text(error).text_color(danger).text_sm().w_fill();
            }
            ui.row().w_fill().justify_end().gap(8).children(|ui| {
                if ui.button("关闭").ghost().clicked() {
                    ui.close_dialog(DIALOG_ID);
                }
                match self.updater.status() {
                    UpdateStatus::Available(_) => {
                        if ui.button("安装更新").primary().clicked() {
                            self.dismissed = None;
                            self.updater.install(ui.waker());
                        }
                    }
                    UpdateStatus::Idle | UpdateStatus::Failed(_)
                        if ui.button("重新检查").primary().clicked() =>
                    {
                        self.updater.check(ui.waker());
                    }
                    _ => {}
                }
            });
        });
    }
}
