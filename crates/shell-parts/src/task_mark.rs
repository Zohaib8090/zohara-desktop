//! The marks on a task button: a count in its top corner, a thin progress line along its foot, and the attention mark
//! (an accent line under the button, from the button's own style). They lie over the button's picture and take no
//! clicks, so the button works as before. Each mark is changed only when it changes, and `show` says what changed, so
//! that the shell can log it.

use std::cell::RefCell;

use gtk4::prelude::*;
use gtk4::{Align, Button, Label, Overlay, ProgressBar};
use shell_model::marks::{Badge, count_text};

/// The marks as they are drawn: the count text, the progress in per cent, and the attention mark.
type Shown = (Option<String>, Option<u32>, bool);

pub struct Mark {
    button: Button,
    count: Label,
    progress: ProgressBar,
    shown: RefCell<Shown>,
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
    let overlay = Overlay::new();
    overlay.set_child(Some(content));
    overlay.add_overlay(&count);
    overlay.add_overlay(&progress);
    button.set_child(Some(&overlay));
    Mark {
        button: button.clone(),
        count,
        progress,
        shown: RefCell::new((None, None, false)),
    }
}

impl Mark {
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
