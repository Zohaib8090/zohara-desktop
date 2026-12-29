//! The rules of the taskbar's thumbnails, with no toolkit and no Wayland in them: which window's picture belongs to
//! which window, how a picture is laid out on the card, the peek request, and when a picture is due again.

use std::time::Duration;

/// How often the pictures of an open card are made again.
pub const REFRESH: Duration = Duration::from_secs(1);

/// How long the pointer rests on a window's thumbnail before the others are seen through (peek).
pub const PEEK_AFTER: Duration = Duration::from_millis(600);

/// How long after the pointer leaves the button or card the card closes (so that it can be reached).
pub const HIDE_AFTER: Duration = Duration::from_millis(250);

/// The largest picture on a card, in points: a window larger than this is shown smaller, never cut.
pub const MAX_WIDTH: i32 = 280;
pub const MAX_HEIGHT: i32 = 180;

/// How many cards stand side by side before a new row begins.
pub const PER_ROW: usize = 4;

/// Longest identifier the compositor is asked to peek at (the compositor's own are much shorter).
const MOST_IDENTIFIER: usize = 64;

/// A window the taskbar lists, or a toplevel the compositor lists for capture: its id, program and title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub id: String,
    pub app_id: String,
    pub title: String,
}

/// Pairs each window of the bar with the capture identifier of the same window. Only a window whose program and title
/// are each unique in both lists is paired: two windows that look alike are left without a picture, and show the
/// program's icon, rather than one showing the other's content. A window named by its capture identifier (the picker for
/// screen sharing) is that toplevel, whatever its title.
pub fn pair(windows: &[Listed], toplevels: &[(String, Listed)]) -> Vec<(String, String)> {
    windows
        .iter()
        .filter_map(|w| {
            if toplevels.iter().any(|(ident, _)| *ident == w.id) {
                return Some((w.id.clone(), w.id.clone()));
            }
            let same_bar = windows.iter().filter(|o| o.app_id == w.app_id && o.title == w.title).count();
            let mut same = toplevels.iter().filter(|(_, t)| t.app_id == w.app_id && t.title == w.title);
            let (ident, _) = same.next()?;
            (same_bar == 1 && same.next().is_none()).then(|| (w.id.clone(), ident.clone()))
        })
        .collect()
}

/// Converts a picture of XRGB8888 (or ARGB8888, whose alpha is ignored) as it is in memory into BGRA with every pixel
/// opaque, the layout a texture takes. `stride` is the bytes from one row to the next. None when the bytes are short.
pub fn opaque_bgra(bytes: &[u8], width: i32, height: i32, stride: usize) -> Option<Vec<u8>> {
    let (w, h) = (usize::try_from(width).ok()?, usize::try_from(height).ok()?);
    let row = w.checked_mul(4)?;
    if w == 0 || h == 0 || stride < row || bytes.len() < stride.checked_mul(h - 1)?.checked_add(row)? {
        return None;
    }
    let mut out = Vec::with_capacity(row * h);
    for line in bytes.chunks(stride).take(h) {
        for px in line[..row].chunks_exact(4) {
            out.extend_from_slice(&[px[0], px[1], px[2], 0xff]);
        }
    }
    Some(out)
}

/// The size a picture of `width` by `height` takes on the card: scaled down to fit the box, never up, and never less
/// than one point each way.
pub fn fit(width: i32, height: i32) -> (i32, i32) {
    if width <= 0 || height <= 0 {
        return (MAX_WIDTH, MAX_HEIGHT);
    }
    let scale = (f64::from(MAX_WIDTH) / f64::from(width)).min(f64::from(MAX_HEIGHT) / f64::from(height)).min(1.0);
    let w = ((f64::from(width) * scale).round() as i32).max(1);
    let h = ((f64::from(height) * scale).round() as i32).max(1);
    (w, h)
}

/// A BGRA picture made `to_width` by `to_height` (smaller or the same), each pixel the mean of those it covers. A picture
/// widget asks for the size of its picture, so one as large as the window would make the card as large as the window.
/// None when the bytes are short or the sizes are not sane.
pub fn shrink(bgra: &[u8], width: i32, height: i32, to_width: i32, to_height: i32) -> Option<Vec<u8>> {
    let (w, h) = (usize::try_from(width).ok()?, usize::try_from(height).ok()?);
    let (tw, th) = (usize::try_from(to_width).ok()?, usize::try_from(to_height).ok()?);
    if tw == 0 || th == 0 || tw > w || th > h || bgra.len() < w.checked_mul(h)?.checked_mul(4)? {
        return None;
    }
    let mut out = Vec::with_capacity(tw * th * 4);
    for y in 0..th {
        let (y0, y1) = (y * h / th, (y + 1) * h / th);
        for x in 0..tw {
            let (x0, x1) = (x * w / tw, (x + 1) * w / tw);
            let mut sum = [0u64; 4];
            for row in y0..y1 {
                for px in bgra[(row * w + x0) * 4..(row * w + x1) * 4].chunks_exact(4) {
                    for (total, &byte) in sum.iter_mut().zip(px) {
                        *total += u64::from(byte);
                    }
                }
            }
            let count = ((y1 - y0) * (x1 - x0)) as u64;
            out.extend(sum.iter().map(|&total| (total / count) as u8));
        }
    }
    Some(out)
}

/// The line the compositor is sent for the peek: the identifier of the window, or `off` to stop.
pub fn peek_line(identifier: Option<&str>) -> String {
    match identifier {
        Some(id) if valid_identifier(id) => format!("peek {id}"),
        _ => "peek off".to_owned(),
    }
}

/// Letters, digits, `-` and `_`, at most 64 of them: what the compositor accepts.
pub fn valid_identifier(id: &str) -> bool {
    !id.is_empty() && id.len() <= MOST_IDENTIFIER && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Whether a picture made at `last` is due again at `now`.
pub fn due(last: Option<Duration>, now: Duration) -> bool {
    last.is_none_or(|at| now.saturating_sub(at) >= REFRESH)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(id: &str, app: &str, title: &str) -> Listed {
        Listed { id: id.into(), app_id: app.into(), title: title.into() }
    }

    #[test]
    fn a_window_is_paired_with_its_toplevel_when_it_is_the_only_one_like_it() {
        let bar = [listed("1", "term", "a"), listed("2", "web", "b")];
        let tops = [("x-1".to_owned(), listed("", "term", "a")), ("x-2".to_owned(), listed("", "web", "b"))];
        assert_eq!(pair(&bar, &tops), vec![("1".to_owned(), "x-1".to_owned()), ("2".to_owned(), "x-2".to_owned())]);
    }

    #[test]
    fn two_windows_that_look_alike_get_no_picture_at_all() {
        let bar = [listed("1", "term", "same"), listed("2", "term", "same")];
        let tops = [("x-1".to_owned(), listed("", "term", "same")), ("x-2".to_owned(), listed("", "term", "same"))];
        assert!(pair(&bar, &tops).is_empty(), "a wrong picture is worse than the icon");
        let one = [("x-1".to_owned(), listed("", "term", "same"))];
        assert_eq!(pair(&bar[..1], &one).len(), 1, "one window and one toplevel alike: paired");
    }

    #[test]
    fn a_window_named_by_its_identifier_is_that_toplevel_even_among_look_alikes() {
        let picker = [listed("x-1", "term", "same"), listed("x-2", "term", "old title")];
        let tops = [("x-1".to_owned(), listed("", "term", "same")), ("x-2".to_owned(), listed("", "term", "same"))];
        assert_eq!(pair(&picker, &tops), vec![("x-1".to_owned(), "x-1".to_owned()), ("x-2".to_owned(), "x-2".to_owned())]);
    }

    #[test]
    fn a_window_with_no_toplevel_has_no_picture() {
        assert!(pair(&[listed("1", "gone", "x")], &[]).is_empty());
    }

    #[test]
    fn xrgb_becomes_opaque_bgra_and_the_stride_is_skipped() {
        // two pixels per row, the row is 12 bytes so there are 4 bytes of padding
        let bytes = [1, 2, 3, 0, 4, 5, 6, 0, 9, 9, 9, 9, 7, 8, 9, 0, 1, 1, 1, 1, 0, 0, 0, 0];
        let out = opaque_bgra(&bytes, 2, 2, 12).expect("a picture");
        assert_eq!(out, vec![1, 2, 3, 255, 4, 5, 6, 255, 7, 8, 9, 255, 1, 1, 1, 255]);
    }

    #[test]
    fn a_short_or_empty_picture_is_refused() {
        assert!(opaque_bgra(&[0; 7], 2, 1, 8).is_none());
        assert!(opaque_bgra(&[0; 64], 0, 4, 0).is_none());
        assert!(opaque_bgra(&[0; 64], 4, 2, 8).is_none(), "stride shorter than a row");
    }

    #[test]
    fn a_picture_is_fitted_into_the_box_and_never_enlarged() {
        assert_eq!(fit(120, 60), (120, 60), "small stays small");
        assert_eq!(fit(560, 360), (MAX_WIDTH, MAX_HEIGHT));
        assert_eq!(fit(2800, 900), (280, 90), "wide is limited by the width");
        assert_eq!(fit(1, 4000), (1, 180), "never less than a point");
        assert_eq!(fit(0, 0), (MAX_WIDTH, MAX_HEIGHT), "nothing known: the box");
    }

    #[test]
    fn a_large_picture_is_made_the_size_of_the_card() {
        // 4 by 2 to 2 by 1: each pixel the mean of a 2 by 2 block
        let pixels: Vec<u8> = [0u8, 2, 10, 20, 4, 6, 30, 40].iter().flat_map(|&v| [v, v, v, 255]).collect();
        assert_eq!(shrink(&pixels, 4, 2, 2, 1), Some(vec![3, 3, 3, 255, 25, 25, 25, 255]));
        let window = vec![7u8; 1280 * 800 * 4];
        let (w, h) = fit(1280, 800);
        assert_eq!(shrink(&window, 1280, 800, w, h).map(|p| p.len()), Some((w * h * 4) as usize));
        assert!(shrink(&pixels, 4, 2, 8, 1).is_none(), "never larger");
        assert!(shrink(&pixels[..8], 4, 2, 2, 1).is_none(), "a short picture");
    }

    #[test]
    fn the_peek_line_carries_only_a_valid_identifier() {
        assert_eq!(peek_line(Some("ab-1_2")), "peek ab-1_2");
        assert_eq!(peek_line(Some("a b")), "peek off");
        assert_eq!(peek_line(None), "peek off");
        assert_eq!(peek_line(Some("x;rm")), "peek off");
    }

    #[test]
    fn a_picture_is_due_once_a_second_while_the_card_is_open() {
        assert!(due(None, Duration::from_secs(5)));
        assert!(!due(Some(Duration::from_millis(5_000)), Duration::from_millis(5_900)));
        assert!(due(Some(Duration::from_millis(5_000)), Duration::from_millis(6_000)));
    }
}
