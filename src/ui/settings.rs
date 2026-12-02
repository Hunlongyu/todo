use super::UpdatePanel;
use crate::desktop::{self, DesktopPreferences};
use cpui::Ui;

pub(super) const DIALOG_ID: &str = "desktop-settings";

#[derive(Default)]
pub(super) struct SettingsPanel {
    preferences: Option<DesktopPreferences>,
    error: Option<String>,
}

impl SettingsPanel {
    pub(super) fn open(&mut self, ui: &mut Ui<'_>) {
        self.reload();
        ui.open_dialog(DIALOG_ID);
    }

    fn reload(&mut self) {
        match desktop::preferences() {
            Ok(preferences) => {
                self.preferences = Some(preferences);
                self.error = None;
            }
            Err(error) => {
                self.preferences = None;
                self.error = Some(format!("无法读取设置：{error}"));
            }
        }
    }

    pub(super) fn dialog(&mut self, ui: &mut Ui<'_>, updates: &mut UpdatePanel) {
        ui.dialog(DIALOG_ID).title("设置").children(|ui| {
            if let Some(preferences) = &self.preferences {
                let mut minimize = preferences.minimize_to_tray;
                let mut autostart = preferences.autostart;
                let mut result = None;
                ui.column().w_fill().gap(4).children(|ui| {
                    if ui.switch(&mut minimize, "最小化到托盘").changed() {
                        result = Some(desktop::set_minimize_to_tray(minimize));
                    }
                    ui.text("开启后，关闭窗口也会进入托盘。右键托盘图标可退出。")
                        .text_sm()
                        .muted()
                        .w_fill();
                });
                ui.column().w_fill().gap(4).children(|ui| {
                    if ui.switch(&mut autostart, "开机自启").changed() {
                        result = Some(desktop::set_autostart(autostart));
                    }
                    ui.text("开启自启后，登录 Windows 时应用会进入托盘。")
                        .text_sm()
                        .muted()
                        .w_fill();
                });

                if let Some(saved) = result {
                    self.reload();
                    if let Err(error) = saved {
                        self.error = Some(format!("无法保存设置：{error}"));
                    }
                    ui.request_repaint();
                }
            }
            if let Some(error) = &self.error {
                let color = ui.theme().danger;
                ui.text(error).text_sm().text_color(color).w_fill();
            }
            updates.settings_row(ui);
            ui.row().w_fill().justify_end().gap(8).children(|ui| {
                if self.preferences.is_none() && ui.button("重试").small().ghost().clicked() {
                    self.reload();
                }
                if ui.button("完成").primary().clicked() {
                    ui.close_dialog(DIALOG_ID);
                }
            });
        });
    }
}
