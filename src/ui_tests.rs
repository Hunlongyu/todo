use super::{model::Store, ui};
use cpui::accesskit::Role;
use cpui::{Context, Key, Offscreen};
use std::path::PathBuf;

struct Screen {
    app: ui::TodoApp,
    context: Context,
    surface: Offscreen,
    directory: PathBuf,
}

impl Screen {
    fn new(width: f32, test: &str) -> Self {
        let directory = std::env::temp_dir().join(format!(
            "todo-ui-{test}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let store = Store::open(&directory).unwrap();
        let mut screen = Self {
            app: ui::TodoApp::new(store),
            context: Context::new(ui::theme()),
            surface: Offscreen::new(width, 680.0, 1.0).unwrap(),
            directory,
        };
        screen.frame();
        screen
    }

    fn frame(&mut self) {
        self.context.frame(&mut self.surface, &mut self.app);
    }

    fn click(&mut self, label: &str) {
        let nodes = self.context.accessibility().nodes;
        let node = nodes
            .iter()
            .rev()
            .map(|(_, node)| node)
            .find(|node| {
                matches!(
                    node.role(),
                    Role::TextInput
                        | Role::Switch
                        | Role::Button
                        | Role::CheckBox
                        | Role::ListBoxOption
                        | Role::MenuItem
                        | Role::RadioButton
                        | Role::Link
                ) && (node.label() == Some(label) || node.placeholder() == Some(label))
            })
            .unwrap_or_else(|| {
                panic!(
                    "Missing widget {label:?}: {:?}",
                    nodes
                        .iter()
                        .map(|(_, n)| (n.role(), n.label(), n.placeholder()))
                        .collect::<Vec<_>>()
                )
            });
        let bounds = node.bounds().expect("widget has bounds");
        let center = (
            ((bounds.x1 + bounds.x0) * 0.5) as f32,
            ((bounds.y1 + bounds.y0) * 0.5) as f32,
        );
        self.context.input.pointer = Some(center);
        (self.context.input.pressed, self.context.input.down) = (true, true);
        self.frame();
        (self.context.input.released, self.context.input.down) = (true, false);
        self.frame();
        self.frame();
    }

    fn submit(&mut self, text: &str) {
        self.context.input.text.push_str(text);
        self.frame();
        self.context.input.keys.push(Key::Enter);
        self.frame();
        self.frame();
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

#[test]
fn keyboard_adds_consecutive_tasks_and_row_actions_persist() {
    let mut screen = Screen::new(960.0, "edit");
    screen.click("添加任务");
    screen.submit("归还借来的书");
    screen.submit("寄出明信片");
    screen.click("标为重要：归还借来的书");
    screen.click("完成：归还借来的书");
    let reopened = Store::open(&screen.directory).unwrap();
    assert_eq!(reopened.tasks().len(), 2);
    let first = reopened
        .tasks()
        .iter()
        .find(|t| t.title == "归还借来的书")
        .unwrap();
    assert!(first.starred && first.completed);
    assert_eq!(first.list_id, crate::model::INBOX_ID);
}

#[test]
fn narrow_navigation_returns_to_single_list() {
    let mut screen = Screen::new(400.0, "narrow");
    screen.click("打开导航");
    screen.click("重要");
    screen.click("添加任务");
    screen.submit("只有一列");
    let reopened = Store::open(&screen.directory).unwrap();
    assert_eq!(reopened.tasks()[0].title, "只有一列");
    assert!(reopened.tasks()[0].starred);
}

#[test]
fn custom_list_menus_move_a_task_and_keep_its_identity() {
    let mut screen = Screen::new(1000.0, "lists");
    screen.click("新建列表");
    screen.click("列表名称");
    screen.submit("读书");
    screen.click("添加任务");
    screen.submit("去图书馆");
    screen.click("更多操作：去图书馆");
    screen.click("移动到列表");
    screen.click("任务");
    let reopened = Store::open(&screen.directory).unwrap();
    assert_eq!(reopened.tasks().len(), 1);
    assert_eq!(reopened.tasks()[0].list_id, crate::model::INBOX_ID);
    screen.click("任务");
    screen.click("完成：去图书馆");
    let reopened = Store::open(&screen.directory).unwrap();
    assert!(reopened.tasks()[0].completed);
}

#[test]
fn first_task_sits_directly_below_window_controls_at_both_widths() {
    for width in [400.0, 960.0] {
        let mut screen = Screen::new(width, "top");
        screen.click("添加任务");
        screen.submit("确认稿件");
        let nodes = screen.context.accessibility().nodes;
        // Offscreen contains only the CPUI tree. Caption buttons belong to Windows.
        assert!(nodes.iter().all(|(_, node)| {
            node.role() != Role::Button
                || !matches!(
                    node.label(),
                    Some("最小化" | "最大化" | "还原" | "关闭窗口")
                )
        }));
        assert!(nodes.iter().all(|(_, node)| {
            [node.label(), node.value()]
                .into_iter()
                .flatten()
                .all(|text| !text.contains("我的一天") && !text.contains("星期"))
        }));
        let checkbox = nodes
            .iter()
            .find(|(_, node)| node.label() == Some("完成：确认稿件"))
            .unwrap();
        let bounds = checkbox.1.bounds().unwrap();
        assert!(
            (32.0..80.0).contains(&bounds.y0),
            "first task at y={}",
            bounds.y0
        );
        assert_eq!(
            Store::open(&screen.directory).unwrap().tasks()[0].list_id,
            crate::model::INBOX_ID
        );
    }
}

#[test]
fn only_an_available_update_shows_an_icon_and_the_draft_survives_its_click() {
    for width in [320.0, 960.0] {
        let mut screen = Screen::new(width, "quiet-update");
        let visible = |screen: &Screen, name: &str| {
            screen
                .context
                .accessibility()
                .nodes
                .iter()
                .any(|(_, node)| node.label() == Some(name))
        };
        assert!(!visible(&screen, "检查更新"));
        assert!(!visible(&screen, "更新并重启"));
        screen.click("添加任务");
        screen.context.input.text.push_str("写到一半的任务");
        screen.frame();
        screen.app.offer_update_for_test("9.0.0");
        screen.frame();
        let nodes = screen.context.accessibility().nodes;
        let button = nodes
            .iter()
            .map(|(_, node)| node)
            .find(|node| node.label() == Some("更新并重启"))
            .unwrap();
        assert_eq!(button.role(), Role::Button);
        let rect = button.bounds().unwrap();
        assert!(
            rect.width() >= 20.0
                && rect.width() <= 44.0
                && rect.x0 >= 0.0
                && rect.x1 <= width as f64
        );
        if width < 720.0 {
            assert!(rect.x1 <= 110.0, "update icon in the native drag region");
        }
        screen.click("更新并重启");
        assert!(!visible(&screen, "软件更新"));
        screen.click("添加任务");
        screen.submit("");
        let store = Store::open(&screen.directory).unwrap();
        assert_eq!(store.tasks()[0].title, "写到一半的任务");
    }
}

#[test]
fn desktop_preferences_are_reachable_in_sidebar_and_narrow_drawer() {
    for width in [320.0, 960.0] {
        let mut screen = Screen::new(width, "desktop-settings");
        screen.surface = Offscreen::new(width, 320.0, 1.0).unwrap();
        screen.frame();

        if width < 720.0 {
            screen.click("打开导航");
        }
        screen.click("设置");
        let toggled = |screen: &Screen, label: &str| {
            let tree = screen.context.accessibility();
            let node = tree
                .nodes
                .iter()
                .map(|(_, node)| node)
                .find(|node| node.role() == Role::Switch && node.label() == Some(label))
                .unwrap();
            let bounds = node.bounds().unwrap();
            assert!(
                bounds.x0 >= 0.0
                    && bounds.y0 >= 0.0
                    && bounds.x1 <= width as f64
                    && bounds.y1 <= 320.0
            );
            node.toggled()
        };
        for label in ["最小化到托盘", "开机自启"] {
            assert_eq!(
                toggled(&screen, label),
                Some(cpui::accesskit::Toggled::False)
            );
            screen.click(label);
            assert_eq!(
                toggled(&screen, label),
                Some(cpui::accesskit::Toggled::True)
            );
        }
        screen.click("完成");
        if width < 720.0 {
            screen.click("打开导航");
        }
        screen.click("设置");
        for label in ["最小化到托盘", "开机自启"] {
            assert_eq!(
                toggled(&screen, label),
                Some(cpui::accesskit::Toggled::True)
            );
            screen.click(label);
            assert_eq!(
                toggled(&screen, label),
                Some(cpui::accesskit::Toggled::False)
            );
        }
        screen.click("完成");
    }
}
