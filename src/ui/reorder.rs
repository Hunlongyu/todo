use std::time::Duration;

use cpui::{CursorIcon, Key, Place, Rect, Response, Ui};

use super::Action;
use crate::model::Task;

const HOLD: Duration = Duration::from_millis(320);
const SLOP: f32 = 8.0;

#[derive(Default)]
enum Phase {
    #[default]
    Idle,
    Holding {
        at: (f32, f32),
        since: Duration,
    },
    Moving {
        start_y: Option<f32>,
        next_scroll: Duration,
    },
    // Consume the release, even if the pointer comes back to the title.
    Cancelled,
}

struct Row {
    id: u64,
    rect: Rect,
    control: Response,
}

#[derive(Default)]
pub(super) struct TaskDrag {
    phase: Phase,
    id: u64,
    group: (bool, bool),
    rows: Vec<Row>,
}

impl TaskDrag {
    pub fn begin_frame(&mut self, ui: &mut Ui<'_>) {
        self.rows.clear();
        let input = ui.input();
        if input.pressed || !(input.down || input.released) {
            self.phase = Phase::Idle;
            return;
        }
        if matches!(self.phase, Phase::Idle | Phase::Cancelled) {
            return;
        }
        // CPUI signals a touch hold as a secondary press, then cancels the tap on lift.
        let touch_hold = input.touch && input.secondary && input.down;
        let touch_lift = input.touch && input.released && self.moving();
        if ui.key_pressed(Key::Escape)
            || input.pointer.is_none()
            || (input.secondary && !touch_hold)
            || (input.cancel && !touch_hold && !touch_lift)
        {
            self.phase = Phase::Cancelled;
        } else if let Phase::Holding { at, since } = self.phase {
            let now = ui.elapsed();
            if touch_hold || (!input.touch && now.saturating_sub(since) >= HOLD) {
                self.phase = Phase::Moving {
                    start_y: Some(at.1),
                    next_scroll: now,
                };
            } else if let Some((x, y)) = input.pointer {
                if (x - at.0).hypot(y - at.1) > SLOP {
                    self.phase = Phase::Cancelled;
                } else if !input.touch && input.down {
                    ui.request_repaint();
                }
            }
        }
    }

    pub fn moving(&self) -> bool {
        matches!(self.phase, Phase::Moving { .. })
    }

    pub fn selected(&self, id: u64) -> bool {
        self.moving() && self.id == id
    }

    pub fn allows_click(&self) -> bool {
        matches!(self.phase, Phase::Idle | Phase::Holding { .. })
    }

    pub fn row(
        &mut self,
        ui: &mut Ui<'_>,
        task: &Task,
        body: &Response,
        control: Response,
        draggable: bool,
    ) {
        if ui.input().pressed
            && body.pressed()
            && draggable
            && let Some(at) = ui.pointer()
        {
            self.phase = Phase::Holding {
                at,
                since: ui.elapsed(),
            };
            self.id = task.id;
            self.group = task.sort_key();
            ui.request_repaint();
        }
        if self.moving() && task.sort_key() == self.group {
            self.rows.push(Row {
                id: task.id,
                rect: body.rect(),
                control,
            });
        }
    }

    pub fn finish_frame(&mut self, ui: &mut Ui<'_>, viewport: Rect) -> Option<Action> {
        let Phase::Moving {
            ref mut start_y,
            ref mut next_scroll,
        } = self.phase
        else {
            return None;
        };
        let (x, y) = ui.pointer()?;
        if !viewport.contains(x, y) {
            ui.set_cursor(CursorIcon::NotAllowed);
            return None;
        }
        ui.set_cursor(CursorIcon::Grabbing);
        // Holding a row at the viewport edge must not scroll it out from under the pointer.
        if start_y.is_some_and(|start| (y - start).abs() < SLOP) {
            return None;
        }
        *start_y = None;
        let from = self.rows.iter().position(|r| r.id == self.id)?;
        if ui.input().down {
            scroll_at_edge(ui, viewport, y, &self.rows, next_scroll);
        }
        // Keep layout stable until drop. Cross a sibling's midpoint to pass it.
        let above = y < self.rows[from].rect.y;
        let target = if above {
            self.rows[..from]
                .iter()
                .find(|r| y <= r.rect.y + r.rect.h / 2.0)
        } else {
            self.rows[from + 1..]
                .iter()
                .rfind(|r| y >= r.rect.y + r.rect.h / 2.0)
        }?;
        if ui.input().released {
            return Some(Action::Reorder(self.id, target.id));
        }
        let line = if above {
            target.rect.y - 3.5
        } else {
            target.rect.bottom() + 1.5
        };
        let line = line.max(viewport.y).min(viewport.bottom() - 2.0);
        let color = ui.theme().accent;
        ui.overlay(Place::At(viewport.x, line))
            .size(viewport.w, 2)
            .rounded(1)
            .bg(color);
        None
    }
}

fn scroll_at_edge(ui: &mut Ui<'_>, viewport: Rect, y: f32, rows: &[Row], next: &mut Duration) {
    // Focusing the nearest clipped control asks CPUI to reveal just that row.
    let row = if y < viewport.y + 20.0 {
        rows.iter().rfind(|r| r.control.rect().y < viewport.y)
    } else if y > viewport.bottom() - 20.0 {
        rows.iter()
            .find(|r| r.control.rect().bottom() > viewport.bottom())
    } else {
        None
    };
    if let Some(row) = row {
        if ui.elapsed() >= *next {
            ui.focus(&row.control);
            *next = ui.elapsed() + Duration::from_millis(160);
        }
        ui.request_repaint();
    }
}
