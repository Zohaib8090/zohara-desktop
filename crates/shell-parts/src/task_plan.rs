//! Which task buttons the bar shows: one for each window, or, when they do not all fit, one for each program with its
//! windows in it. Pure, so that the rule can be tested without a screen.

/// One button of the task list: the windows it stands for, as indexes into the window list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slot {
    pub windows: Vec<usize>,
}

/// Plans the buttons for the windows, in the windows' order.
///
/// `apps[i]` is the program of window `i`; "" means unknown, and such a window is never grouped. `widths[i]` is the
/// width its own button needs. `room` is what the buttons may take and `spacing` the gap between two buttons. A
/// program with one window keeps its own button. When even the grouped buttons do not fit, the list scrolls.
pub fn plan(apps: &[&str], widths: &[i32], room: i32, spacing: i32) -> Vec<Slot> {
    let singles: Vec<Slot> = (0..apps.len()).map(|i| Slot { windows: vec![i] }).collect();
    let gaps = spacing * apps.len().saturating_sub(1) as i32;
    let total: i32 = widths.iter().sum::<i32>() + gaps;
    if total <= room {
        return singles;
    }
    // too full: the windows of each program that has more than one share a button
    let mut slots: Vec<Slot> = Vec::new();
    for (i, app) in apps.iter().enumerate() {
        let home = (!app.is_empty())
            .then(|| slots.iter().position(|s| apps[s.windows[0]] == *app))
            .flatten();
        match home {
            Some(at) => slots[at].windows.push(i),
            None => slots.push(Slot { windows: vec![i] }),
        }
    }
    slots
}

#[cfg(test)]
mod tests {
    use super::*;

    fn windows(slots: &[Slot]) -> Vec<Vec<usize>> {
        slots.iter().map(|s| s.windows.clone()).collect()
    }

    #[test]
    fn every_window_has_its_own_button_when_there_is_room() {
        let slots = plan(&["a", "a", "b"], &[100, 100, 100], 500, 4);
        assert_eq!(windows(&slots), vec![vec![0], vec![1], vec![2]]);
    }

    #[test]
    fn the_windows_of_one_program_share_a_button_when_too_full() {
        let slots = plan(&["a", "a", "a", "b"], &[100, 100, 100, 100], 150, 4);
        assert_eq!(windows(&slots), vec![vec![0, 1, 2], vec![3]]);
    }

    #[test]
    fn they_separate_again_when_there_is_room() {
        let apps = ["a", "a", "a", "b"];
        let widths = [100; 4];
        assert_eq!(windows(&plan(&apps, &widths, 150, 4)).len(), 2);
        assert_eq!(windows(&plan(&apps, &widths, 420, 4)).len(), 4);
    }

    #[test]
    fn a_grouped_button_keeps_the_place_of_the_first_window() {
        let slots = plan(&["b", "a", "b"], &[100, 100, 100], 10, 0);
        assert_eq!(windows(&slots), vec![vec![0, 2], vec![1]]);
    }

    #[test]
    fn a_program_with_one_window_is_not_grouped() {
        let slots = plan(&["a", "b", "c"], &[100, 100, 100], 10, 0);
        assert_eq!(windows(&slots), vec![vec![0], vec![1], vec![2]]);
    }

    #[test]
    fn windows_of_unknown_programs_are_never_grouped() {
        let slots = plan(&["", "", "a", "a"], &[100; 4], 10, 0);
        assert_eq!(windows(&slots), vec![vec![0], vec![1], vec![2, 3]]);
    }

    #[test]
    fn no_windows_no_buttons() {
        assert!(plan(&[], &[], 0, 4).is_empty());
    }

    #[test]
    fn a_negative_room_groups_and_still_returns_every_window_once() {
        let slots = plan(&["a", "b", "a"], &[50, 50, 50], -20, 4);
        let mut all: Vec<usize> = slots.iter().flat_map(|s| s.windows.clone()).collect();
        all.sort_unstable();
        assert_eq!(all, vec![0, 1, 2]);
        assert_eq!(windows(&slots), vec![vec![0, 2], vec![1]]);
    }
}
