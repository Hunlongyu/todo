use super::UpdatePanel;
use crate::desktop::{self, DesktopPreferences};
use cpui::Ui;

pub(super) const DIALOG_ID: &str = "desktop-settings";

#[derive(Default)]
pub(super) struct SettingsPanel {
    preferences: Option<DesktopPreferences>,
    error: Option<String>,
}

fn setting_switch(
    ui: &mut Ui<'_>,
    value: &mut bool,
    label: &str,
    hint: &str,
    show_hint: bool,
) -> bool {
    ui.column().w_fill().gap(4).children(|ui| {
        let switch = ui.switch(value, label);
        if !show_hint {
            return switch.tooltip(hint).changed();
        }
        let changed = switch.changed();
        ui.text(hint).text_sm().muted().w_fill();
        changed
    })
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
            if let Some(mut preferences) = self.preferences {
                let compact = ui.window_size().1 <= 400.0;
                let mut result = None;
                ui.column()
                    .w_fill()
                    .gap(if compact { 8 } else { 16 })
                    .children(|ui| {
                        if setting_switch(
                            ui,
                            &mut preferences.minimize_to_tray,
                            "最小化到托盘",
                            "开启后，关闭窗口也会进入托盘。右键托盘图标可退出。",
                            !compact,
                        ) {
                            result =
                                Some(desktop::set_minimize_to_tray(preferences.minimize_to_tray));
                        }
                        if setting_switch(
                            ui,
                            &mut preferences.autostart,
                            "开机自启",
                            "开启自启后，登录 Windows 时应用会进入托盘。",
                            !compact,
                        ) {
                            result = Some(desktop::set_autostart(preferences.autostart));
                        }
                        let hint = match (preferences.portable_active, preferences.portable) {
                            (false, true) => {
                                "下次启动使用程序旁的 data 文件夹。普通模式的任务保留在原处。"
                            }
                            (true, false) => {
                                "下次启动使用普通数据目录。便携任务保留在 data 文件夹。"
                            }
                            _ => "便携任务单独保存在程序旁的 data 文件夹，切换后重启生效。",
                        };
                        if setting_switch(ui, &mut preferences.portable, "便携模式", hint, true)
                        {
                            result = Some(desktop::set_portable(preferences.portable));
                        }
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
