use super::{model::Store, ui};
use cpui::accesskit::{Point, Rect, Role};
use cpui::{Context, Key, Offscreen};
use std::path::PathBuf;
use std::time::{Duration, Instant};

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
        // Run the requested redraws before interacting with a settled control.
        for _ in 0..32 {
            if !self.tick() {
                break;
            }
        }
    }

    fn tick(&mut self) -> bool {
        let now = self.context.input.time.get_or_insert_with(Instant::now);
        *now += Duration::from_millis(16);
        self.context.frame(&mut self.surface, &mut self.app).repaint
    }

    fn reopen(&mut self) {
        self.app = ui::TodoApp::new(Store::open(&self.directory).unwrap());
        self.context = Context::new(ui::theme());
        self.frame();
    }

    fn bounds(&self, label: &str) -> Rect {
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
        node.bounds().expect("widget has bounds")
    }

    fn center(&self, label: &str) -> Point {
        let bounds = self.bounds(label);
        Point::new((bounds.x0 + bounds.x1) / 2.0, (bounds.y0 + bounds.y1) / 2.0)
    }

    fn click(&mut self, label: &str) {
        self.click_at(self.center(label));
    }

    fn title_bounds(&self, title: &str) -> Rect {
        self.context
            .accessibility()
            .nodes
            .iter()
            .find(|(_, node)| node.role() == Role::Label && node.value() == Some(title))
            .and_then(|(_, node)| node.bounds())
            .unwrap_or_else(|| panic!("Missing task title {title:?}"))
    }

    fn open_task_menu(&mut self, title: &str) {
        let rect = self.title_bounds(title);
        self.context.input.pointer = Some((rect.x0 as f32 + 5.0, rect.y0 as f32 + 5.0));
        self.context.input.secondary = true;
        self.frame();
    }

    fn click_at(&mut self, point: Point) {
        self.press_at(point);
        self.release_at(point);
    }

    fn press_at(&mut self, point: Point) {
        self.context.input.pointer = Some((point.x as f32, point.y as f32));
        (self.context.input.pressed, self.context.input.down) = (true, true);
        self.tick();
    }

    fn release_at(&mut self, point: Point) {
        self.context.input.pointer = Some((point.x as f32, point.y as f32));
        (self.context.input.released, self.context.input.down) = (true, false);
        self.frame();
        self.frame();
    }

    fn title_point(&self, title: &str) -> Point {
        let r = self.title_bounds(title);
        Point::new(r.x0 + 8.0, (r.y0 + r.y1) / 2.0)
    }

    fn hold_task(&mut self, title: &str) {
        self.press_at(self.title_point(title));
        *self.context.input.time.as_mut().unwrap() += Duration::from_millis(350);
        self.tick();
    }

    fn key(&mut self, key: Key) {
        self.context.input.keys.push(key);
        self.frame();
        self.frame();
    }

    fn visible(&self, label: &str) -> bool {
        self.context
            .accessibility()
            .nodes
            .iter()
            .any(|(_, node)| node.label() == Some(label))
    }

    fn focused_label(&self) -> Option<String> {
        let tree = self.context.accessibility();
        tree.nodes
            .iter()
            .find(|(id, _)| *id == tree.focus)
            .and_then(|(_, node)| node.label())
            .map(str::to_owned)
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
fn starring_fills_only_the_icon_and_keeps_keyboard_activation() {
    let mut screen = Screen::new(375.0, "star");
    screen.click("添加任务");
    screen.submit("整理笔记");
    assert!(!screen.visible("更多操作：整理笔记"));
    let center = screen.center("标为重要：整理笔记");
    let pixel = |screen: &Screen, dx: usize| {
        let image = screen.surface.snapshot();
        image.pixels[center.y as usize * image.width as usize + center.x as usize + dx]
    };
    let surface = pixel(&screen, 12);
    assert_eq!(pixel(&screen, 0), surface);
    screen.context.input.pointer = Some((center.x as f32, center.y as f32));
    screen.frame();
    assert_eq!(pixel(&screen, 0), surface);
    assert_eq!(pixel(&screen, 12), surface);
    screen.click_at(center);
    assert_eq!(screen.center("取消重要：整理笔记"), center);
    assert_ne!(pixel(&screen, 0), surface);
    assert_eq!(pixel(&screen, 12), surface);
    screen.context.input.pointer = None;
    screen.frame();
    assert_ne!(pixel(&screen, 0), surface);
    assert_eq!(pixel(&screen, 12), surface);
    screen.key(Key::Space);
    assert!(screen.visible("标为重要：整理笔记"));
    assert_eq!(pixel(&screen, 0), surface);
    screen.key(Key::Enter);
    assert!(screen.visible("取消重要：整理笔记"));
}

#[test]
fn long_press_reorders_only_on_drop_and_preserves_wrapped_rows_after_restart() {
    let mut screen = Screen::new(320.0, "drag");
    let long = "核对本周的全部会议记录，整理好之后再发给参与讨论的同事确认";
    screen.click("添加任务");
    for task in ["看书", long, "散步"] {
        screen.submit(task);
    }
    let last = screen.title_point("散步");
    screen.hold_task("看书");
    screen.context.input.pointer = Some((last.x as f32, last.y as f32 + 5.0));
    screen.frame();
    assert_eq!(
        Store::open(&screen.directory).unwrap().tasks()[0].title,
        "看书"
    );
    screen.release_at(last);
    assert!(!screen.visible("任务标题"));
    assert!(screen.title_bounds("散步").y1 < screen.title_bounds("看书").y0);
    screen.reopen();
    assert!(screen.title_bounds(long).y1 < screen.title_bounds("散步").y0);
    assert!(screen.title_bounds("散步").y1 < screen.title_bounds("看书").y0);
    screen.hold_task("看书");
    screen.release_at(screen.title_point(long));
    assert!(screen.title_bounds("看书").y1 < screen.title_bounds(long).y0);
}

#[test]
fn starred_tasks_stay_above_normal_tasks_and_can_be_dragged_in_important() {
    let mut screen = Screen::new(960.0, "drag-stars");
    screen.click("添加任务");
    for title in ["看书", "购物", "散步"] {
        screen.submit(title);
    }
    screen.click("标为重要：购物");
    screen.click("标为重要：散步");
    assert!(screen.title_point("散步").y < screen.title_point("看书").y);
    screen.hold_task("看书");
    screen.release_at(screen.title_point("购物"));
    assert!(screen.title_point("散步").y < screen.title_point("看书").y);
    screen.click("重要");
    let top = screen.title_point("购物");
    screen.hold_task("散步");
    screen.release_at(top);
    screen.click("任务");
    assert!(screen.title_point("散步").y < screen.title_point("购物").y);
    screen.click("取消重要：散步");
    assert!(screen.title_point("购物").y < screen.title_point("看书").y);
    assert!(screen.title_point("看书").y < screen.title_point("散步").y);
}

#[test]
fn quick_click_edits_but_cancelled_or_outside_drags_do_not_edit_or_move() {
    let mut screen = Screen::new(400.0, "cancel-drag");
    screen.click("添加任务");
    screen.submit("看书");
    screen.submit("购物");
    let first = screen.title_point("看书");
    let second = screen.title_point("购物");
    screen.press_at(first);
    screen.release_at(second);
    screen.hold_task("看书");
    screen.key(Key::Escape);
    screen.release_at(first);
    assert!(!screen.visible("任务标题"));
    screen.hold_task("看书");
    screen.release_at(screen.center("添加任务"));
    assert!(screen.title_point("看书").y < screen.title_point("购物").y);
    screen.click_at(first);
    assert!(screen.visible("任务标题"));
}

#[test]
fn touch_hold_can_reorder_completed_tasks_without_opening_the_menu() {
    let mut screen = Screen::new(375.0, "drag-touch");
    screen.click("添加任务");
    screen.submit("看书");
    screen.submit("购物");
    screen.click("完成：看书");
    screen.click("完成：购物");
    screen.click("已完成");
    let first = screen.title_point("看书");
    let second = screen.title_point("购物");
    screen.context.input.touch = true;
    screen.press_at(second);
    // CPUI cancels the tap both when the long press fires and when the finger lifts.
    screen.context.input.secondary = true;
    screen.context.input.cancel = true;
    screen.tick();
    assert!(!screen.visible("编辑标题"));
    screen.context.input.cancel = true;
    screen.release_at(first);
    assert!(screen.title_point("购物").y < screen.title_point("看书").y);
    assert!(screen.visible("恢复：购物"));
}

#[test]
fn dragging_to_an_edge_scrolls_but_a_stationary_hold_does_not() {
    let mut screen = Screen::new(375.0, "drag-scroll");
    screen.surface = Offscreen::new(375.0, 320.0, 1.0).unwrap();
    screen.frame();
    screen.click("添加任务");
    for i in 1..=9 {
        screen.submit(&format!("第{i}项"));
    }
    let bottom = Point::new(100.0, screen.bounds("添加任务").y0 - 14.0);
    let top = Point::new(100.0, screen.bounds("打开导航").y1 + 12.0);
    let first = screen.title_point("第1项");
    let edge = Point::new(100.0, bottom.y - 10.0);
    screen.press_at(edge);
    screen.frame();
    screen.release_at(edge);
    assert_eq!(screen.title_point("第1项"), first);
    for (destination, index) in [(bottom, 8), (top, 0)] {
        screen.hold_task("第1项");
        screen.context.input.pointer = Some((destination.x as f32, destination.y as f32));
        for _ in 0..10 {
            *screen.context.input.time.as_mut().unwrap() += Duration::from_millis(180);
            screen.tick();
        }
        screen.release_at(destination);
        let store = Store::open(&screen.directory).unwrap();
        assert_eq!(store.tasks()[index].title, "第1项");
    }
}

#[test]
fn long_task_titles_wrap_between_the_controls_and_reflow_on_resize() {
    let mut screen = Screen::new(320.0, "wrap");
    let titles = [
        "整理本周会议记录和所有待办事项，发给参与讨论的同事确认",
        "todosetup_20261203_x86_64_windows_portable_release.zip",
    ];
    screen.click("添加任务");
    for title in titles {
        screen.submit(title);
    }
    screen.submit("检查邮件");
    let short = screen.title_bounds("检查邮件");
    for title in titles {
        let wrapped = screen.title_bounds(title);
        let check = screen.bounds(&format!("完成：{title}"));
        let star = screen.bounds(&format!("标为重要：{title}"));
        assert!(wrapped.height() >= 2.0 * short.height());
        assert!(check.x1 <= wrapped.x0 && wrapped.x1 <= star.x0 && star.x1 <= 320.0);
        assert!(wrapped.y1 <= short.y0 || short.y1 <= wrapped.y0);
    }
    screen.surface = Offscreen::new(960.0, 680.0, 1.0).unwrap();
    screen.frame();
    for title in titles {
        assert_eq!(screen.title_bounds(title).height(), short.height());
    }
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
fn reopening_restores_the_selected_list_after_creation_rename_or_search() {
    let mut screen = Screen::new(960.0, "remember-list");
    screen.click("添加任务");
    screen.submit("默认列表的任务");
    screen.click("新建列表");
    screen.submit("量子");
    screen.click("添加任务");
    screen.submit("量子的任务");
    screen.reopen();
    assert!(screen.visible("完成：量子的任务") && !screen.visible("完成：默认列表的任务"));

    screen.click("任务");
    screen.reopen();
    assert!(screen.visible("完成：默认列表的任务") && !screen.visible("完成：量子的任务"));
    screen.click("量子");
    screen.click("列表选项：量子");
    screen.click("重命名列表");
    screen.key(Key::SelectAll);
    screen.submit("量子笔记");
    screen.click("搜索任务");
    screen.submit("默认列表");
    assert!(screen.visible("完成：默认列表的任务"));
    screen.reopen();
    assert!(screen.visible("量子笔记") && screen.visible("完成：量子的任务"));
    assert!(!screen.visible("完成：默认列表的任务"));
    screen.click("标为重要：量子的任务");
    screen.click("重要");
    screen.reopen();
    screen.click("添加任务");
    screen.submit("重要列表的任务");
    let store = Store::open(&screen.directory).unwrap();
    assert!(store.tasks().last().unwrap().starred);
}

#[test]
fn drawer_covers_the_left_edge_and_both_corners_of_the_client_area() {
    for (width, panel_width) in [(320, 237), (400, 280), (720, 280)] {
        let mut screen = Screen::new(width as f32, "drawer-edges");
        screen.click("打开导航");
        let image = screen.surface.snapshot();
        let pixel = |x: usize, y: usize| image.pixels[y * image.width as usize + x];
        let middle = image.height as usize / 2;
        let bottom = image.height as usize - 1;
        let right = image.width as usize - 1;
        let rail = pixel(20, middle);
        for y in [0, middle, bottom] {
            assert_eq!(pixel(0, y), rail, "left gutter at ({width}, {y})");
        }
        for x in [20, panel_width - 2] {
            assert_eq!(pixel(x, 0), rail, "top gutter at width {width}");
            assert_eq!(pixel(x, bottom), rail, "bottom gutter at width {width}");
        }
        assert_ne!(pixel(panel_width + 1, 0), rail);
        assert_ne!(pixel(right, middle), rail, "missing outside scrim");
        let search = screen.bounds("搜索任务");
        let footer = screen.bounds("新建列表");
        assert!(search.y0 > 0.0 && search.y1 < footer.y0);
        assert!(footer.y0 > middle as f64 && footer.y1 <= f64::from(image.height));
    }
}

#[test]
fn navigation_slides_from_the_edge_reverses_and_respects_reduced_motion() {
    fn panel_sample(screen: &Screen) -> (usize, u32) {
        let image = screen.surface.snapshot();
        let bottom = (image.height as usize - 1) * image.width as usize;
        // The bottom row contains only the drawer and the uncovered backdrop.
        let row = &image.pixels[bottom..];
        let width = row
            .iter()
            .rposition(|pixel| pixel != row.last().unwrap())
            .map_or(0, |x| x + 1);
        (width, row[0])
    }

    for motion in [0.18, 0.0] {
        let mut screen = Screen::new(400.0, "drawer-motion");
        screen.context.set_theme(cpui::Theme {
            motion,
            ..ui::theme()
        });
        screen.frame();
        assert_eq!(panel_sample(&screen).0, 0);
        let opener = screen.center("打开导航");
        screen.context.input.pointer = Some((opener.x as f32, opener.y as f32));
        (screen.context.input.pressed, screen.context.input.down) = (true, true);
        screen.tick();
        (screen.context.input.released, screen.context.input.down) = (true, false);
        screen.tick();
        screen.tick();
        let (first, opening_color) = panel_sample(&screen);
        screen.tick();
        let next = panel_sample(&screen).0;
        if motion > 0.0 {
            assert!(
                0 < first && first < next && next < 280,
                "opening: {first}, {next}"
            );
        } else {
            assert_eq!((first, next), (280, 280));
        }
        screen.context.input.keys.push(Key::Escape);
        screen.tick();
        let closing = panel_sample(&screen).0;
        screen.tick();
        if motion > 0.0 {
            assert!(closing > 0 && panel_sample(&screen).0 < closing);
        } else {
            assert_eq!(closing, 0);
        }
        screen.frame();
        assert_eq!(panel_sample(&screen).0, 0);
        screen.click("打开导航");
        assert_eq!(panel_sample(&screen), (280, opening_color));
    }
}

#[test]
fn compact_summary_counts_unfinished_tasks_across_lists_at_minimum_window_size() {
    let mut screen = Screen::new(320.0, "drawer-summary");
    screen.surface = Offscreen::new(320.0, 320.0, 1.0).unwrap();
    screen.frame();
    screen.click("添加任务");
    screen.submit("去书店");
    screen.click("打开导航");
    let search = screen.bounds("搜索任务");
    let footer = screen.bounds("新建列表");
    assert!(search.y0 >= 0.0 && search.y1 < footer.y0 && footer.y1 <= 320.0);
    screen.click("新建列表");
    screen.submit("购物");
    screen.click("添加任务");
    screen.submit("买橙子");
    screen.click("标为重要：买橙子");

    for (expected, list, task) in [(2, "任务", "去书店"), (1, "购物", "买橙子")] {
        screen.click("打开导航");
        let tree = screen.context.accessibility();
        let summary = format!("{expected} 项待完成");
        for text in ["本地待办", summary.as_str()] {
            assert!(
                tree.nodes
                    .iter()
                    .any(|(_, n)| n.value() == Some(text) || n.label() == Some(text)),
                "missing {text}"
            );
        }
        // At minimum height a custom row starts below the scroll viewport.
        if screen.bounds(list).y1 > footer.y0 {
            let point = screen.center("任务");
            screen.context.input.pointer = Some((point.x as f32, point.y as f32));
            screen.context.input.scroll = 120.0;
            screen.frame();
            screen.frame();
        }
        assert!(screen.bounds(list).y1 <= footer.y0);
        screen.click(list);
        screen.click(&format!("完成：{task}"));
    }
    screen.click("打开导航");
    assert!(
        screen
            .context
            .accessibility()
            .nodes
            .iter()
            .any(|(_, n)| n.value() == Some("0 项待完成") || n.label() == Some("0 项待完成"))
    );
}

#[test]
fn escape_restores_the_opener_and_scrim_click_never_stars_the_task_behind_it() {
    let mut screen = Screen::new(480.0, "drawer-dismiss");
    screen.click("添加任务");
    screen.submit("保持原状");
    let star = screen.center("标为重要：保持原状");
    screen.click("打开导航");
    for _ in 0..7 {
        screen.key(Key::Tab);
        let focus = screen.focused_label();
        assert!(
            matches!(
                focus.as_deref(),
                Some("收起导航" | "搜索任务" | "任务" | "重要" | "新建列表" | "设置")
            ),
            "focus outside navigation: {focus:?}"
        );
    }
    screen.key(Key::Escape);
    assert!(!screen.visible("收起导航"));
    assert_eq!(screen.focused_label().as_deref(), Some("打开导航"));
    screen.key(Key::Space);
    assert!(screen.visible("收起导航"));
    screen.click_at(Point::new(150.0, 450.0));
    assert!(screen.visible("收起导航"));
    screen.click_at(star);
    assert!(screen.visible("打开导航") && !screen.visible("收起导航"));
    assert!(!Store::open(&screen.directory).unwrap().tasks()[0].starred);
    screen.click("打开导航");
    screen.click("收起导航");
    assert!(screen.visible("打开导航") && !screen.visible("收起导航"));
}

#[test]
fn typing_in_drawer_search_keeps_the_first_character_and_keyboard_focus() {
    let mut screen = Screen::new(400.0, "drawer-search");
    screen.click("添加任务");
    screen.submit("订票");
    screen.submit("读书");
    screen.click("打开导航");
    assert!(
        screen
            .context
            .accessibility()
            .nodes
            .iter()
            .any(|(_, node)| node.role() == Role::TextInput && node.label() == Some("搜索任务"))
    );
    screen.click("搜索任务");
    screen.context.input.text.push('订');
    screen.frame();
    screen.frame();
    assert_eq!(screen.focused_label().as_deref(), Some("搜索任务"));
    assert!(screen.visible("完成：订票") && !screen.visible("完成：读书"));
    screen.context.input.text.push('票');
    screen.frame();
    screen.frame();
    let tree = screen.context.accessibility();
    let input = tree.nodes.iter().find(|(id, _)| *id == tree.focus).unwrap();
    assert_eq!(input.1.value(), Some("订票"));
}

#[test]
fn narrow_drawer_list_dialogs_create_and_rename_the_selected_list() {
    let mut screen = Screen::new(400.0, "drawer-edit");
    screen.click("打开导航");
    screen.click("新建列表");
    screen.submit("读书");
    screen.click("添加任务");
    screen.submit("整理笔记");
    screen.click("打开导航");
    screen.click("列表选项：读书");
    screen.click("重命名列表");
    screen.key(Key::SelectAll);
    screen.submit("阅读");
    let store = Store::open(&screen.directory).unwrap();
    let task = &store.tasks()[0];
    assert_eq!(task.title, "整理笔记");
    assert_eq!(store.list_name(task.list_id), "阅读");
}

#[test]
fn navigating_away_from_a_task_title_editor_preserves_its_edit() {
    let mut screen = Screen::new(400.0, "drawer-edit-task");
    screen.click("添加任务");
    screen.submit("旧标题");
    screen.open_task_menu("旧标题");
    screen.click("编辑标题");
    screen.key(Key::SelectAll);
    screen.context.input.text.push_str("新标题");
    screen.frame();
    screen.click("打开导航");
    screen.click("重要");
    assert_eq!(
        Store::open(&screen.directory).unwrap().tasks()[0].title,
        "新标题"
    );
}

#[test]
fn resizing_an_open_drawer_restores_the_desktop_sidebar_and_a_closed_narrow_view() {
    let mut screen = Screen::new(400.0, "drawer-resize");
    screen.click("打开导航");
    screen.surface = Offscreen::new(960.0, 680.0, 1.0).unwrap();
    screen.frame();
    screen.frame();
    assert!(screen.visible("任务") && screen.visible("新建列表"));
    assert!(!screen.visible("收起导航") && !screen.visible("打开导航"));
    screen.click("重要");
    screen.surface = Offscreen::new(400.0, 680.0, 1.0).unwrap();
    screen.frame();
    screen.frame();
    assert!(screen.visible("打开导航") && !screen.visible("新建列表"));
    screen.click("添加任务");
    screen.submit("宽窄切换后");
    assert!(Store::open(&screen.directory).unwrap().tasks()[0].starred);
}

#[test]
fn custom_list_menus_move_a_task_and_keep_its_identity() {
    let mut screen = Screen::new(1000.0, "lists");
    screen.click("新建列表");
    screen.click("列表名称");
    screen.submit("读书");
    screen.click("添加任务");
    screen.submit("去图书馆");
    screen.open_task_menu("去图书馆");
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
        // The Windows title bar is outside the client area. Only the narrow
        // window has a navigation button between it and the first task.
        let content_top = if width <= 720.0 {
            screen.bounds("打开导航").y1
        } else {
            0.0
        };
        assert!(
            (0.0..24.0).contains(&(bounds.y0 - content_top)),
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
    for (width, height) in [(320.0, 320.0), (960.0, 320.0), (960.0, 680.0)] {
        let mut screen = Screen::new(width, "desktop-settings");
        screen.surface = Offscreen::new(width, height, 1.0).unwrap();
        screen.frame();
        screen.click("添加任务");
        screen.context.input.text.push_str("切换前的草稿");
        screen.frame();

        if width < 720.0 {
            screen.click("打开导航");
        }
        screen.click("设置");
        assert!(
            screen
                .context
                .accessibility()
                .nodes
                .iter()
                .any(|(_, node)| {
                    node.value() == Some(concat!("当前版本 v", env!("CARGO_PKG_VERSION")))
                })
        );
        let check = screen.bounds("检查更新");
        assert!(check.x0 >= 0.0 && check.x1 <= width as f64 && check.y1 <= height as f64);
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
                    && bounds.y1 <= height as f64
            );
            node.toggled()
        };
        for label in ["最小化到托盘", "开机自启", "便携模式"] {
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
        assert!(
            screen
                .context
                .accessibility()
                .nodes
                .iter()
                .any(|(_, node)| {
                    node.value()
                        .is_some_and(|text| text.starts_with("下次启动使用程序旁的 data 文件夹"))
                })
        );
        screen.click("完成");
        screen.click("添加任务");
        screen.submit("");
        assert_eq!(
            Store::open(&screen.directory).unwrap().tasks()[0].title,
            "切换前的草稿"
        );
        if width < 720.0 {
            screen.click("打开导航");
        }
        screen.click("设置");
        for label in ["最小化到托盘", "开机自启", "便携模式"] {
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
