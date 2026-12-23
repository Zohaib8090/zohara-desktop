//! Which screens are on, in which mode, where and at what size. Only the arithmetic is here: what is wanted comes from
//! the settings file (`[screens."NAME"]`) or from a screen program (`wlr-output-management`), `drm` carries it out.

use std::collections::BTreeMap;

use crate::config::usable_scale;

/// Farther than this from the start nothing may be put.
const FARTHEST: i32 = 32_767;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModeInfo {
    pub width: i32,
    pub height: i32,
    /// In thousandths of a hertz.
    pub refresh: i32,
}

/// A screen that is plugged in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Head {
    pub name: String,
    pub modes: Vec<ModeInfo>,
    pub preferred: usize,
}

/// What is asked of one screen; what is left out is chosen for it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Wish {
    pub enabled: Option<bool>,
    /// Width, height and, when it matters, thousandths of a hertz.
    pub mode: Option<(i32, i32, Option<i32>)>,
    pub position: Option<(i32, i32)>,
    pub scale: Option<f64>,
}

pub type Rules = BTreeMap<String, Wish>;

/// What one screen is to be.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub name: String,
    pub enabled: bool,
    /// Which of the head's modes.
    pub mode: usize,
    pub position: (i32, i32),
    pub scale: f64,
}

impl Place {
    /// Its size on the desktop, in points.
    pub fn size(&self, mode: ModeInfo) -> (i32, i32) {
        ((f64::from(mode.width) / self.scale).ceil() as i32, (f64::from(mode.height) / self.scale).ceil() as i32)
    }
}

/// `1920x1080` or `1920x1080@59.95`.
pub fn parse_mode(text: &str) -> Option<(i32, i32, Option<i32>)> {
    let (size, rate) = match text.split_once('@') {
        Some((size, rate)) => (size, Some(rate)),
        None => (text, None),
    };
    let (width, height) = size.split_once('x')?;
    let dimension = |t: &str| t.parse::<i32>().ok().filter(|n| (1..=FARTHEST).contains(n));
    let rate = match rate {
        Some(r) => {
            let hertz = r.parse::<f64>().ok().filter(|h| h.is_finite() && *h >= 1.0 && *h <= 1000.0)?;
            Some((hertz * 1000.0).round() as i32)
        }
        None => None,
    };
    Some((dimension(width)?, dimension(height)?, rate))
}

/// The mode asked for: that size, at the nearest rate within half a hertz, or else the preferred or fastest one.
fn find_mode(head: &Head, wanted: (i32, i32, Option<i32>)) -> Option<usize> {
    let (width, height, refresh) = wanted;
    let sized = head.modes.iter().enumerate().filter(|(_, m)| (m.width, m.height) == (width, height));
    match refresh {
        Some(rate) => sized.filter(|(_, m)| (m.refresh - rate).abs() <= 500).min_by_key(|(_, m)| (m.refresh - rate).abs()).map(|(i, _)| i),
        None => sized.max_by_key(|(i, m)| (*i == head.preferred, m.refresh)).map(|(i, _)| i),
    }
}

/// Works out every screen, in the order they were plugged in. A screen given no place goes to the right of those that
/// have one. The whole is shifted so that it starts at 0, 0. What cannot be done is an error.
pub fn plan(heads: &[Head], rules: &Rules, usual_scale: f64) -> Result<Vec<Place>, String> {
    let mut places = Vec::with_capacity(heads.len());
    for head in heads {
        let wish = rules.get(&head.name).cloned().unwrap_or_default();
        let mode = match wish.mode {
            Some((w, h, r)) => find_mode(head, (w, h, r)).ok_or_else(|| format!("{} has no mode {w}x{h}", head.name))?,
            None => head.preferred,
        };
        if mode >= head.modes.len() {
            return Err(format!("{} has no mode to use", head.name));
        }
        let scale = wish.scale.unwrap_or(usual_scale);
        if !usable_scale(scale) {
            return Err(format!("{}: the scale must be 1 to 3 in steps of 0.25", head.name));
        }
        let position = wish.position.unwrap_or_default();
        if position.0.abs() > FARTHEST || position.1.abs() > FARTHEST {
            return Err(format!("{}: the position is too far away", head.name));
        }
        places.push((Place { name: head.name.clone(), enabled: wish.enabled.unwrap_or(true), mode, position, scale }, wish.position.is_some()));
    }
    if !places.is_empty() && !places.iter().any(|(p, _)| p.enabled) {
        return Err("at least one screen must stay on".into());
    }
    // the ones with a place of their own first, then the rest beside the rightmost so far
    let mut put: Vec<(i32, i32, i32, i32)> = Vec::new();
    for given in [true, false] {
        for (i, (place, has)) in places.iter_mut().enumerate() {
            if !place.enabled || *has != given {
                continue;
            }
            let (w, h) = place.size(heads[i].modes[place.mode]);
            if !given {
                place.position = put.iter().max_by_key(|r| r.0 + r.2).map_or((0, 0), |r| (r.0 + r.2, r.1));
            }
            put.push((place.position.0, place.position.1, w, h));
        }
    }
    check(&put)?;
    let left = put.iter().map(|r| r.0).min().unwrap_or(0);
    let top = put.iter().map(|r| r.1).min().unwrap_or(0);
    Ok(places
        .into_iter()
        .map(|(mut p, _)| {
            p.position = if p.enabled { (p.position.0 - left, p.position.1 - top) } else { (0, 0) };
            p
        })
        .collect())
}

/// Screens may not lie over one another, and each must touch the others (directly or through further ones) along an
/// edge, or the pointer could never get there.
fn check(rects: &[(i32, i32, i32, i32)]) -> Result<(), String> {
    let shared = |a: i32, al: i32, b: i32, bl: i32| (a + al).min(b + bl) - a.max(b);
    let relation = |a: &(i32, i32, i32, i32), b: &(i32, i32, i32, i32)| (shared(a.0, a.2, b.0, b.2), shared(a.1, a.3, b.1, b.3));
    for (i, a) in rects.iter().enumerate() {
        for b in &rects[i + 1..] {
            let (x, y) = relation(a, b);
            if x > 0 && y > 0 {
                return Err("screens may not overlap".into());
            }
        }
    }
    if rects.is_empty() {
        return Ok(());
    }
    let mut reached = vec![false; rects.len()];
    reached[0] = true;
    let mut next = vec![0];
    while let Some(i) = next.pop() {
        for j in 0..rects.len() {
            let (x, y) = relation(&rects[i], &rects[j]);
            if !reached[j] && ((x == 0 && y > 0) || (y == 0 && x > 0)) {
                reached[j] = true;
                next.push(j);
            }
        }
    }
    if reached.iter().all(|r| *r) { Ok(()) } else { Err("every screen must touch another along an edge".into()) }
}

/// Like [`plan`], but there is always an answer, for when screens are plugged or unplugged: what no longer fits is
/// given up, places first, then everything. The second value says what was given up.
pub fn plan_anyway(heads: &[Head], rules: &Rules, usual_scale: f64) -> (Vec<Place>, Option<String>) {
    let why = match plan(heads, rules, usual_scale) {
        Ok(places) => return (places, None),
        Err(e) => e,
    };
    let mut fewer: Rules = rules.clone();
    fewer.values_mut().for_each(|w| w.position = None);
    if let Ok(places) = plan(heads, &fewer, usual_scale) {
        return (places, Some(why));
    }
    // a screen left on whatever else is asked
    fewer.values_mut().for_each(|w| w.enabled = None);
    if let Ok(places) = plan(heads, &fewer, usual_scale) {
        return (places, Some(why));
    }
    let usual = if usable_scale(usual_scale) { usual_scale } else { 1.0 };
    (plan(heads, &Rules::new(), usual).unwrap_or_default(), Some(why))
}

/// The nearest point to `at` that is on one of the screens (`x`, `y`, width, height).
pub fn onto_a_screen(at: (f64, f64), screens: &[(i32, i32, i32, i32)]) -> (f64, f64) {
    screens
        .iter()
        .filter(|r| r.2 > 0 && r.3 > 0)
        .map(|&(x, y, w, h)| {
            let p = (at.0.clamp(f64::from(x), f64::from(x + w - 1)), at.1.clamp(f64::from(y), f64::from(y + h - 1)));
            // anywhere within the last point of a screen is still on it
            let inside = at.0 >= f64::from(x) && at.0 < f64::from(x + w) && at.1 >= f64::from(y) && at.1 < f64::from(y + h);
            if inside { (0.0, at) } else { ((p.0 - at.0).powi(2) + (p.1 - at.1).powi(2), p) }
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or(at, |(_, p)| p)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn head(name: &str, width: i32, height: i32) -> Head {
        let modes = vec![
            ModeInfo { width, height, refresh: 60_000 },
            ModeInfo { width, height, refresh: 75_000 },
            ModeInfo { width: 800, height: 600, refresh: 60_317 },
        ];
        Head { name: name.into(), modes, preferred: 0 }
    }

    fn two() -> Vec<Head> {
        vec![head("A", 1280, 800), head("B", 1024, 768)]
    }

    fn rules(list: &[(&str, Wish)]) -> Rules {
        list.iter().map(|(n, w)| (n.to_string(), w.clone())).collect()
    }

    fn at(x: i32, y: i32) -> Wish {
        Wish { position: Some((x, y)), ..Default::default() }
    }

    fn positions(p: &[Place]) -> Vec<(i32, i32)> {
        p.iter().map(|p| p.position).collect()
    }

    #[test]
    fn without_rules_screens_stand_side_by_side_at_their_preferred_mode() {
        let p = plan(&two(), &Rules::new(), 1.0).unwrap();
        assert_eq!(positions(&p), [(0, 0), (1280, 0)]);
        assert!(p.iter().all(|p| p.enabled && p.mode == 0 && p.scale == 1.0));
        assert!(plan(&[], &Rules::new(), 1.0).unwrap().is_empty());
    }

    #[test]
    fn each_screen_has_a_scale_and_a_place_of_its_own() {
        let scaled = Wish { scale: Some(2.0), ..Default::default() };
        let p = plan(&two(), &rules(&[("A", scaled)]), 1.0).unwrap();
        assert_eq!((p[0].scale, p[1].scale), (2.0, 1.0));
        assert_eq!(positions(&p), [(0, 0), (640, 0)]);
        // B left of A, and above: everything is shifted to start at 0, 0
        let p = plan(&two(), &rules(&[("A", at(0, 0)), ("B", at(-1024, 0))]), 1.0).unwrap();
        assert_eq!(positions(&p), [(1024, 0), (0, 0)]);
        let p = plan(&two(), &rules(&[("B", at(100, -768))]), 1.0);
        // A has no place of its own: it goes right of B, which it then touches
        assert_eq!(positions(&p.unwrap()), [(1024, 0), (0, 0)]);
    }

    #[test]
    fn what_cannot_be_done_is_refused() {
        let off = Wish { enabled: Some(false), ..Default::default() };
        for bad in [
            rules(&[("A", off.clone()), ("B", off.clone())]),
            rules(&[("A", at(0, 0)), ("B", at(100, 0))]),
            rules(&[("A", at(0, 0)), ("B", at(5000, 0))]),
            // touching at a corner only
            rules(&[("A", at(0, 0)), ("B", at(1280, 800))]),
            rules(&[("A", at(0, 0)), ("B", at(1_000_000, 0))]),
            rules(&[("A", Wish { mode: Some((640, 480, None)), ..Default::default() })]),
            rules(&[("A", Wish { mode: Some((1280, 800, Some(30_000))), ..Default::default() })]),
            rules(&[("A", Wish { scale: Some(1.1), ..Default::default() })]),
            rules(&[("A", Wish { scale: Some(0.0), ..Default::default() })]),
        ] {
            assert!(plan(&two(), &bad, 1.0).is_err(), "accepted: {bad:?}");
        }
        // one off is fine, and names of screens that are not there do not matter
        let p = plan(&two(), &rules(&[("A", off.clone()), ("C", off)]), 1.0).unwrap();
        assert_eq!((p[0].enabled, p[1].enabled, p[1].position), (false, true, (0, 0)));
    }

    #[test]
    fn a_mode_is_found_by_size_and_rate() {
        let heads = two();
        assert_eq!(find_mode(&heads[0], (1280, 800, None)), Some(0));
        assert_eq!(find_mode(&heads[0], (1280, 800, Some(74_900))), Some(1));
        assert_eq!(find_mode(&heads[0], (800, 600, None)), Some(2));
        assert_eq!(parse_mode("1280x800@74.9"), Some((1280, 800, Some(74_900))));
        assert_eq!(parse_mode("800x600"), Some((800, 600, None)));
        for bad in ["", "800", "800x", "0x600", "800x600@", "800x600@nan", "-1x5", "99999x1"] {
            assert_eq!(parse_mode(bad), None, "{bad}");
        }
    }

    #[test]
    fn after_unplugging_there_is_always_a_picture() {
        let off = Wish { enabled: Some(false), ..Default::default() };
        // the only screen left was switched off by the rules
        let (p, why) = plan_anyway(&two()[..1], &rules(&[("A", off)]), 1.0);
        assert!(p[0].enabled && why.is_some());
        // the places no longer meet once the middle one is gone
        let heads = vec![head("A", 1000, 800), head("C", 1000, 800)];
        let (p, why) = plan_anyway(&heads, &rules(&[("A", at(0, 0)), ("C", at(2000, 0))]), 1.0);
        assert_eq!(positions(&p), [(0, 0), (1000, 0)]);
        assert!(why.is_some());
        assert_eq!(plan_anyway(&heads, &Rules::new(), 1.0).1, None);
    }

    #[test]
    fn the_pointer_stays_on_a_screen() {
        let screens = [(0, 0, 1280, 800), (1280, 0, 1024, 768)];
        assert_eq!(onto_a_screen((5.0, 5.0), &screens), (5.0, 5.0));
        assert_eq!(onto_a_screen((1279.5, 799.5), &screens), (1279.5, 799.5));
        // below the smaller screen
        assert_eq!(onto_a_screen((2000.0, 790.0), &screens), (2000.0, 767.0));
        assert_eq!(onto_a_screen((-4.0, 900.0), &screens), (0.0, 799.0));
        assert_eq!(onto_a_screen((7.0, 7.0), &[]), (7.0, 7.0));
    }
}
