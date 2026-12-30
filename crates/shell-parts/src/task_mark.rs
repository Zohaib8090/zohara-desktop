//! The marks on a task button: a count in its top corner, a thin progress line along its foot, and the attention mark
//! (an accent line under the button, from the button's own style). They lie over the button's picture and take no
//! clicks, so the button works as before. Each mark is changed only when it changes, and `show` says what changed, so
//! that the shell can log it.
//!
//! The running pill is a short bar on the screen-edge side of a button that has a window: 6 by 3 points, 16 by 3 for the
//! window in use, turned on a vertical bar. The progress line stands above it on a bottom bar. `[taskbar] indicator` can
//! make it a dot (4 points, 6 in use) or a line as long as the button (2 thick, 3 in use), or leave it out.

use std::cell::RefCell;

use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, Label, Overlay, ProgressBar};
use shell_model::choices::Indicator;
use shell_model::marks::{Badge, count_text};
use shell_model::preset::Edge;

/// The thickness of the running pill, and its length for a background window and for the window in use.
const RUN_THICK: i32 = 3;
const RUN_SHORT: i32 = 6;
const RUN_LONG: i32 = 16;

/// The size of the running pill for a button with a window: its width and height. A vertical bar turns it.
pub fn run_size(style: Indicator, active: bool, vertical: bool) -> (i32, i32) {
    let (length, thick) = match style {
        Indicator::Pill => (if active { RUN_LONG } else { RUN_SHORT }, RUN_THICK),
        Indicator::Dot => {
            let side = if active { 6 } else { 4 };
            (side, side)
        }
        // no length of its own: it is stretched over the button
        Indicator::Line => (0, if active { RUN_THICK } else { 2 }),
        Indicator::None => (0, 0),
    };
    if vertical { (thick, length) } else { (length, thick) }
}

/// The style classes of a task button for what it shows: running (it has a window), the window in use, and grouped (the
/// windows of one program). A pinned program that is not running has none: no pill, no class.
pub fn task_classes(running: bool, active: bool, grouped: bool) -> Vec<&'static str> {
    let mut out = Vec::new();
    if running {
        out.push("zohara-task-running");
        if active {
            out.push("zohara-task-active");
        }
    }
    if grouped {
        out.push("zohara-task-grouped");
    }
    out
}

/// All the classes `task_classes` can give, so that a change removes the ones no longer wanted.
const TASK_CLASSES: [&str; 3] = ["zohara-task-running", "zohara-task-active", "zohara-task-grouped"];

/// Where the pill of a button stands: the edge of the screen the bar sits on, which is the bottom of a button when
/// nothing says otherwise.
fn pill_align(edge: Option<Edge>) -> (Align, Align) {
    match edge.unwrap_or(Edge::Bottom) {
        Edge::Bottom => (Align::Center, Align::End),
        Edge::Top => (Align::Center, Align::Start),
        Edge::Left => (Align::Start, Align::Center),
        Edge::Right => (Align::End, Align::Center),
    }
}

/// The marks as they are drawn: the count text, the progress in per cent, and the attention mark.
type Shown = (Option<String>, Option<u32>, bool);

pub struct Mark {
    button: Button,
    count: Label,
    progress: ProgressBar,
    run: GtkBox,
    shown: RefCell<Shown>,
    /// the pill as it is drawn, so that it is changed only when it must be
    shown_run: RefCell<Option<Run>>,
}

/// What the pill of a button shows: whether there is a window, whether it is the one in use, the bar, and its edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Run {
    running: bool,
    active: bool,
    vertical: bool,
    edge: Option<Edge>,
    grouped: bool,
    style: Indicator,
}

/// Puts the button's picture in an overlay and the marks over it. The marks take no clicks.
pub fn wrap(button: &Button, content: &impl IsA<gtk4::Widget>) -> Mark {
    let count = Label::new(None);
    count.add_css_class("zohara-task-badge");
    count.set_halign(Align::End);
    count.set_valign(Align::Start);
    count.set_can_target(false);
    count.set_visible(false);
    let progress = ProgressBar::new();
    progress.add_css_class("zohara-task-progress");
    progress.set_halign(Align::Fill);
    progress.set_valign(Align::End);
    progress.set_can_target(false);
    progress.set_visible(false);
    let run = GtkBox::new(gtk4::Orientation::Horizontal, 0);
    run.add_css_class("zohara-task-run");
    run.set_can_target(false);
    run.set_visible(false);
    let overlay = Overlay::new();
    overlay.set_child(Some(content));
    overlay.add_overlay(&count);
    overlay.add_overlay(&progress);
    overlay.add_overlay(&run);
    button.set_child(Some(&overlay));
    Mark {
        button: button.clone(),
        count,
        progress,
        run,
        shown: RefCell::new((None, None, false)),
        shown_run: RefCell::new(None),
    }
}

impl Mark {
    /// Shows the running pill for a button with a window (`running`), long when that window is in use, on the bar's
    /// `edge`; a button without one shows none. Only a change is drawn, and it is said in words for the log: `run:on`,
    /// `run:active` (the window in use) or `run:off`. The progress line moves above the pill on a bottom bar.
    pub fn show_run(&self, running: bool, active: bool, vertical: bool, edge: Option<Edge>, grouped: bool) -> Vec<String> {
        let style = crate::choices::get().taskbar.indicator;
        let now = Run { running, active: running && active, vertical, edge, grouped, style };
        let mut shown = self.shown_run.borrow_mut();
        if *shown == Some(now) {
            return Vec::new();
        }
        let before = shown.replace(now);
        for class in TASK_CLASSES {
            self.button.remove_css_class(class);
        }
        for class in task_classes(running, active, grouped) {
            self.button.add_css_class(class);
        }
        if !running {
            self.run.set_visible(false);
            self.progress.set_margin_bottom(0);
            return vec!["run:off".to_owned()];
        }
        let (mut halign, mut valign) = pill_align(edge);
        if style == Indicator::Line {
            (halign, valign) = if vertical { (halign, Align::Fill) } else { (Align::Fill, valign) };
        }
        self.run.set_halign(halign);
        self.run.set_valign(valign);
        let (width, height) = run_size(style, active, vertical);
        self.run.set_size_request(width, height);
        self.run.set_visible(style != Indicator::None);
        let under = matches!(edge, None | Some(Edge::Bottom)) && style != Indicator::None;
        let above = if under { run_size(style, active, false).1 } else { 0 };
        self.progress.set_margin_bottom(above);
        // a pill that only moved or turned, with the same window in use, says nothing new
        if before.filter(|b| b.running).map(|b| b.active) == Some(active) {
            return Vec::new();
        }
        vec![if active { "run:active".to_owned() } else { "run:on".to_owned() }]
    }

    /// Shows a program's badge and whether its window asks for attention. Returns what changed, as the words the
    /// shell logs: `badge:99+`, `badge:none`, `progress:40`, `progress:none`, `attention:on` or `attention:off`.
    pub fn show(&self, badge: Option<&Badge>, attention: bool) -> Vec<String> {
        let text = badge.and_then(|b| b.count).and_then(count_text);
        let percent = badge
            .and_then(|b| b.progress)
            .map(|p| (p * 100.0).round() as u32);
        let mut told = Vec::new();
        let mut shown = self.shown.borrow_mut();
        if shown.0 != text {
            match &text {
                Some(text) => {
                    self.count.set_text(text);
                    self.count.set_visible(true);
                }
                None => self.count.set_visible(false),
            }
            told.push(format!("badge:{}", text.as_deref().unwrap_or("none")));
            shown.0 = text;
        }
        if shown.1 != percent {
            match percent {
                Some(p) => {
                    self.progress.set_fraction(f64::from(p) / 100.0);
                    self.progress.set_visible(true);
                }
                None => self.progress.set_visible(false),
            }
            told.push(format!(
                "progress:{}",
                percent.map_or_else(|| "none".to_owned(), |p| p.to_string())
            ));
            shown.1 = percent;
        }
        if shown.2 != attention {
            if attention {
                self.button.add_css_class("zohara-task-attention");
            } else {
                self.button.remove_css_class("zohara-task-attention");
            }
            told.push(format!(
                "attention:{}",
                if attention { "on" } else { "off" }
            ));
            shown.2 = attention;
        }
        told
    }
}

#[cfg(test)]
mod run_tests {
    use super::*;

    #[test]
    fn a_task_button_gets_the_classes_for_what_it_shows() {
        assert!(task_classes(false, false, false).is_empty(), "a pinned program not running has none");
        assert!(task_classes(false, true, false).is_empty(), "the window in use needs a running program");
        assert_eq!(task_classes(true, false, false), vec!["zohara-task-running"]);
        assert_eq!(task_classes(true, true, false), vec!["zohara-task-running", "zohara-task-active"]);
        assert_eq!(
            task_classes(true, true, true),
            vec!["zohara-task-running", "zohara-task-active", "zohara-task-grouped"]
        );
    }

    #[test]
    fn the_pill_is_short_for_a_background_window_and_long_for_the_one_in_use() {
        assert_eq!(run_size(Indicator::Pill, false, false), (6, 3));
        assert_eq!(run_size(Indicator::Pill, true, false), (16, 3));
    }

    #[test]
    fn a_vertical_bar_turns_the_pill() {
        assert_eq!(run_size(Indicator::Pill, false, true), (3, 6));
        assert_eq!(run_size(Indicator::Pill, true, true), (3, 16));
    }

    #[test]
    fn a_dot_is_round_and_a_line_has_only_a_thickness() {
        assert_eq!(run_size(Indicator::Dot, false, false), (4, 4));
        assert_eq!(run_size(Indicator::Dot, true, true), (6, 6));
        assert_eq!(run_size(Indicator::Line, false, false), (0, 2));
        assert_eq!(run_size(Indicator::Line, true, true), (3, 0));
        assert_eq!(run_size(Indicator::None, true, false), (0, 0));
    }

    #[test]
    fn the_pill_stands_on_the_screen_edge_side_and_a_bottom_bar_is_the_default() {
        assert_eq!(pill_align(None), (Align::Center, Align::End));
        assert_eq!(pill_align(Some(Edge::Bottom)), (Align::Center, Align::End));
        assert_eq!(pill_align(Some(Edge::Top)), (Align::Center, Align::Start));
        assert_eq!(pill_align(Some(Edge::Left)), (Align::Start, Align::Center));
        assert_eq!(pill_align(Some(Edge::Right)), (Align::End, Align::Center));
    }
}
