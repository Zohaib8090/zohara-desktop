//! Which screens are on, in which mode, where and at what size. Only the arithmetic is here: what is wanted comes from
//! the settings file (`[screens."NAME"]`) or from a screen program (`wlr-output-management`), `drm` carries it out.

use std::collections::BTreeMap;

use smithay::utils::{Logical, Point, Size, Transform};

use crate::{config::usable_scale, windows::Mode};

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
#[derive(Debug, Clone, PartialEq)]
pub struct Head {
    /// Its connector, such as `HDMI-A-1`.
    pub name: String,
    pub modes: Vec<ModeInfo>,
    pub preferred: usize,
    /// `Make Model Serial` from its EDID, when it has one.
    pub alias: Option<String>,
    /// Pixels per inch of the screen, when its size is known (see [`dpi`]).
    pub dpi: Option<f64>,
    /// The scale its DPI suggests (see [`dpi_scale`]): used when neither the screen nor the settings choose one.
    pub dpi_scale: f64,
}

/// The screen's pixels per inch: its diagonal in pixels over its diagonal in inches. None when the size cannot be
/// trusted: none, a zero, under 100 mm wide, or one of the placeholder sizes some EDIDs carry (16x9 and 16x10 mm are
/// under 100 mm wide already).
pub fn dpi(size_mm: Option<(u32, u32)>, pixels: (i32, i32)) -> Option<f64> {
    let (w, h) = size_mm?;
    if w < 100 || h == 0 || [(160, 90), (160, 100)].contains(&(w, h)) {
        return None;
    }
    let diagonal_px = (f64::from(pixels.0).powi(2) + f64::from(pixels.1).powi(2)).sqrt();
    let diagonal_in = (f64::from(w).powi(2) + f64::from(h).powi(2)).sqrt() / 25.4;
    Some(diagonal_px / diagonal_in)
}

/// The scale the DPI suggests, in quarters, from 1 to 2. A built-in panel is scaled up sooner than an outside screen.
/// Then the scale steps down by a quarter until what is shown is at least 1280x720. 1 when the size is not known.
pub fn dpi_scale(size_mm: Option<(u32, u32)>, pixels: (i32, i32), built_in: bool) -> f64 {
    let Some(dpi) = dpi(size_mm, pixels) else { return 1.0 };
    let mut quarters: i64 = match (built_in, dpi) {
        (true, d) if d < 135.0 => 4,
        (true, d) if d < 170.0 => 5,
        (true, d) if d < 195.0 => 6,
        (true, d) if d < 240.0 => 7,
        (true, _) => 8,
        (false, d) if d < 125.0 => 4,
        (false, d) if d < 150.0 => 5,
        (false, d) if d < 200.0 => 6,
        (false, _) => 8,
    };
    // the long side and the short one: a panel built upright (many tablets) is held either way
    let (w, h) = (i64::from(pixels.0.max(pixels.1)), i64::from(pixels.0.min(pixels.1)));
    while quarters > 4 && (w * 4 < 1280 * quarters || h * 4 < 720 * quarters) {
        quarters -= 1;
    }
    quarters as f64 / 4.0
}

/// The scale a screen is shown at: its own wish, else the size chosen for everything, else what its DPI suggests.
pub fn scale_for(head: &Head, wish: Option<f64>, chosen: Option<f64>) -> f64 {
    wish.or(chosen).unwrap_or(head.dpi_scale)
}

/// The wish for a plugged screen: under its connector name, or else under its `Make Model Serial`. When both have one,
/// the connector's wins.
pub fn wish_for<'a>(rules: &'a Rules, head: &Head) -> Option<&'a Wish> {
    rules.get(&head.name).or_else(|| head.alias.as_ref().and_then(|a| rules.get(a)))
}

/// What is asked of one screen; what is left out is chosen for it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Wish {
    pub enabled: Option<bool>,
    /// Width, height and, when it matters, thousandths of a hertz.
    pub mode: Option<(i32, i32, Option<i32>)>,
    pub position: Option<(i32, i32)>,
    pub scale: Option<f64>,
    /// How the screen is turned and flipped; left out: as it is.
    pub turn: Option<Transform>,
    /// The name of a screen whose picture this one shows. Then it takes no place of its own.
    pub mirror: Option<String>,
}

/// The settings' `rotate` (0, 90, 180 or 270 degrees) and `flipped`, as the screen's transform. Any other angle is
/// refused. The names are the ones `wl_output` uses: flipped is mirrored left to right, turned after the rotation.
pub fn turn_of(rotate: u32, flipped: bool) -> Option<Transform> {
    Some(match (rotate, flipped) {
        (0, false) => Transform::Normal,
        (90, false) => Transform::_90,
        (180, false) => Transform::_180,
        (270, false) => Transform::_270,
        (0, true) => Transform::Flipped,
        (90, true) => Transform::Flipped90,
        (180, true) => Transform::Flipped180,
        (270, true) => Transform::Flipped270,
        _ => return None,
    })
}

/// The turn every screen of the desktop shares, or none (`Normal`) when they differ. A touch screen or tablet covers
/// the whole desktop, so its points can only be turned back when every screen is turned the same way.
pub fn shared_turn(turns: &[Transform]) -> Transform {
    match turns.split_first() {
        Some((first, rest)) if rest.iter().all(|t| t == first) => *first,
        _ => Transform::Normal,
    }
}

/// Where a point of a turned screen's panel (`panel` is its size as the panel is held, in points) is on the desktop.
/// The screen shows the desktop as `turn` says: the point is taken back through it.
pub fn desktop_point(turn: Transform, at: Point<f64, Logical>, panel: Size<f64, Logical>) -> Point<f64, Logical> {
    turn.transform_point_in(at, &panel)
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
    pub turn: Transform,
    /// The screen whose picture this one shows, when it mirrors one.
    pub mirror: Option<String>,
}

impl Place {
    /// Its size on the desktop, in points: turned, a screen is as wide as its panel is tall.
    pub fn size(&self, mode: ModeInfo) -> (i32, i32) {
        let panel: Size<i32, Logical> = self.turn.transform_size(Size::from((mode.width, mode.height)));
        ((f64::from(panel.w) / self.scale).ceil() as i32, (f64::from(panel.h) / self.scale).ceil() as i32)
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

/// Gives the panel in `rules` the turn it is lit with (`lit`, the sensor's), so that arranging the screens does not turn
/// it back. Not when `rules` give it another turn than `held` does (that was just asked for), and not when the panel
/// mirrors or is mirrored: the other screen would take the turn too, and outside screens never turn.
#[cfg_attr(not(feature = "drm"), allow(dead_code))]
pub fn keep_turn(rules: &mut Rules, held: &Rules, heads: &[Head], test: Option<&str>, lit: Transform) {
    for head in heads.iter().filter(|h| is_panel(&h.name, test)) {
        let mut wish = wish_for(rules, head).cloned().unwrap_or_default();
        let named = |m: &String| *m == head.name || head.alias.as_ref() == Some(m);
        let mirrored = heads.iter().any(|h| wish_for(rules, h).and_then(|w| w.mirror.as_ref()).is_some_and(named));
        if wish.mirror.is_some() || mirrored || wish.turn != wish_for(held, head).and_then(|w| w.turn) {
            continue;
        }
        wish.turn = Some(lit);
        rules.insert(head.name.clone(), wish);
    }
}

/// Works out every screen, in the order they were plugged in. A screen given no place goes to the right of those that
/// have one. The whole is shifted so that it starts at 0, 0. What cannot be done is an error. A mirror takes the mode,
/// scale and turn of the screen it shows, and no place: it is wherever that screen is.
pub fn plan(heads: &[Head], rules: &Rules, chosen: Option<f64>) -> Result<Vec<Place>, String> {
    let mut places = Vec::with_capacity(heads.len());
    for head in heads {
        let wish = wish_for(rules, head).cloned().unwrap_or_default();
        if wish.mirror.is_some() {
            // worked out below, once the screens it shows are known
            let place = Place { name: head.name.clone(), enabled: wish.enabled.unwrap_or(true), mode: head.preferred, position: (0, 0), scale: scale_for(head, None, chosen), turn: Transform::Normal, mirror: None };
            places.push((place, false));
            continue;
        }
        let mode = match wish.mode {
            Some((w, h, r)) => find_mode(head, (w, h, r)).ok_or_else(|| format!("{} has no mode {w}x{h}", head.name))?,
            None => head.preferred,
        };
        if mode >= head.modes.len() {
            return Err(format!("{} has no mode to use", head.name));
        }
        let scale = scale_for(head, wish.scale, chosen);
        if !usable_scale(scale) {
            return Err(format!("{}: the scale must be 1 to 3 in steps of 0.25", head.name));
        }
        let position = wish.position.unwrap_or_default();
        if position.0.abs() > FARTHEST || position.1.abs() > FARTHEST {
            return Err(format!("{}: the position is too far away", head.name));
        }
        let place = Place { name: head.name.clone(), enabled: wish.enabled.unwrap_or(true), mode, position, scale, turn: wish.turn.unwrap_or(Transform::Normal), mirror: None };
        places.push((place, wish.position.is_some()));
    }
    for i in 0..places.len() {
        let Some(source) = wish_for(rules, &heads[i]).and_then(|w| w.mirror.clone()) else { continue };
        let name = heads[i].name.clone();
        let wish = wish_for(rules, &heads[i]).cloned().unwrap_or_default();
        if wish.mode.is_some() || wish.scale.is_some() || wish.turn.is_some() || wish.position.is_some() {
            return Err(format!("{name} mirrors {source}: it takes the mode, scale, turn and place of that screen"));
        }
        let j = heads
            .iter()
            .position(|h| h.name == source || h.alias.as_deref() == Some(source.as_str()))
            .ok_or_else(|| format!("{name} mirrors {source}, which is not plugged"))?;
        let src = places[j].0.clone();
        if j == i || wish_for(rules, &heads[j]).is_some_and(|w| w.mirror.is_some()) {
            return Err(format!("{name} cannot mirror {source}"));
        }
        if !src.enabled && places[i].0.enabled {
            return Err(format!("{name} mirrors {source}, which is off"));
        }
        let shown = heads[j].modes.get(src.mode).ok_or_else(|| format!("{source} has no mode to show"))?;
        let mode = find_mode(&heads[i], (shown.width, shown.height, None)).ok_or_else(|| format!("{name} has no mode {}x{} to show {source}", shown.width, shown.height))?;
        let place = &mut places[i].0;
        place.mode = mode;
        place.scale = src.scale;
        place.turn = src.turn;
        place.mirror = Some(heads[j].name.clone());
    }
    if !places.is_empty() && !places.iter().any(|(p, _)| p.enabled) {
        return Err("at least one screen must stay on".into());
    }
    // the ones with a place of their own first, then the rest beside the rightmost so far
    let mut put: Vec<(i32, i32, i32, i32)> = Vec::new();
    for given in [true, false] {
        for (i, (place, has)) in places.iter_mut().enumerate() {
            if !place.enabled || *has != given || place.mirror.is_some() {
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
    let mut out: Vec<Place> = places
        .into_iter()
        .map(|(mut p, _)| {
            p.position = if p.enabled && p.mirror.is_none() { (p.position.0 - left, p.position.1 - top) } else { (0, 0) };
            p
        })
        .collect();
    for k in 0..out.len() {
        if let Some(source) = out[k].mirror.clone() {
            out[k].position = out.iter().find(|p| p.name == source).map_or((0, 0), |p| p.position);
        }
    }
    Ok(out)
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
pub fn plan_anyway(heads: &[Head], rules: &Rules, chosen: Option<f64>) -> (Vec<Place>, Option<String>) {
    let why = match plan(heads, rules, chosen) {
        Ok(places) => return (places, None),
        Err(e) => e,
    };
    let mut fewer: Rules = rules.clone();
    fewer.values_mut().for_each(|w| w.position = None);
    if let Ok(places) = plan(heads, &fewer, chosen) {
        return (places, Some(why));
    }
    // a mirror that cannot show its screen is given up, and so is every mirror but the ones that can
    fewer.values_mut().filter(|w| w.mirror.is_some()).for_each(|w| *w = Wish::default());
    // a screen left on whatever else is asked
    fewer.values_mut().for_each(|w| w.enabled = None);
    if let Ok(places) = plan(heads, &fewer, chosen) {
        return (places, Some(why));
    }
    let chosen = chosen.filter(|s| usable_scale(*s));
    (plan(heads, &Rules::new(), chosen).unwrap_or_default(), Some(why))
}

/// A window on a screen that went away. `offset` is where it was on that screen, from the screen's top left corner.
#[derive(Debug, Clone, PartialEq)]
pub struct Parked<W> {
    pub window: W,
    pub offset: (i32, i32),
    /// Where the system put it when the screen went: noted after the screens were arranged, and not changed since.
    pub placed: Option<Placed>,
}

/// Where a window was put (`screen` is the screen's name) and how it stood there.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub screen: String,
    pub shape: Shape,
}

/// A window of its own size is known by its place and size. A maximised, snapped or full-screen one is known by its mode
/// alone: its size follows the screen, and arrives only when the program has drawn it.
#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    Free { offset: (i32, i32), size: (i32, i32) },
    Filled(Mode),
}

/// The windows of one screen that went away, kept under the names it had: its connector and its `Make Model Serial`.
#[derive(Debug, Clone, PartialEq)]
pub struct Away<W> {
    pub names: Vec<String>,
    pub windows: Vec<Parked<W>>,
}

/// Whether a screen that came back is one that went away: they have a name in common.
pub fn same_screen(away: &[String], plugged: &[String]) -> bool {
    away.iter().any(|a| plugged.contains(a))
}

/// The names the windows of a screen are kept under: its connector, and its make, model and serial when no other
/// plugged screen has the same (two alike screens may only be told apart by their connectors).
pub fn names_of(connector: &str, heads: &[Head]) -> Vec<String> {
    let alias = heads.iter().find(|h| h.name == connector).and_then(|h| h.alias.clone());
    let alias = alias.filter(|a| !heads.iter().any(|h| h.name != connector && h.alias.as_ref() == Some(a)));
    std::iter::once(connector.to_string()).chain(alias).collect()
}

/// Whether the screens plugged now are the ones `places` was made for, by their connectors.
pub fn same_screens(places: &[Place], heads: &[Head]) -> bool {
    places.len() == heads.len() && places.iter().all(|p| heads.iter().any(|h| h.name == p.name))
}

/// Another screen was plugged into `connector`: what a program or the displays panel asked of the one before does not
/// hold for it. What the settings file says of the connector does.
pub fn forget_wish(rules: &mut Rules, file: &Rules, connector: &str) {
    match file.get(connector) {
        Some(wish) => rules.insert(connector.to_string(), wish.clone()),
        None => rules.remove(connector),
    };
}

/// Whether a screen program asks something of a mirroring screen that it cannot have: a mode, scale, turn or place other
/// than what it has (`now`, in `mode`). The place asked of the screen it shows (`source`) is allowed too.
pub fn asks_of_mirror(want: &Wish, now: &Place, mode: ModeInfo, source: Option<(i32, i32)>) -> bool {
    if want.enabled == Some(false) || !now.enabled {
        return false;
    }
    want.mode.is_some_and(|(w, h, r)| (w, h) != (mode.width, mode.height) || r.is_some_and(|r| (r - mode.refresh).abs() > 500))
        || want.scale.is_some_and(|s| s != now.scale)
        || want.turn.is_some_and(|t| t != now.turn)
        || want.position.is_some_and(|p| p != now.position && Some(p) != source)
}

/// The screen a touch screen lies on, among `screens` (connector name, size of the panel in millimetres): the one the
/// device names, or else the one of its size (within a tenth), or else the built-in panel. None: not known.
pub fn touch_screen(device_mm: Option<(f64, f64)>, named: Option<&str>, screens: &[(String, (f64, f64))]) -> Option<usize> {
    if let Some(i) = named.and_then(|n| screens.iter().position(|(s, _)| s == n)) {
        return Some(i);
    }
    let near = |a: f64, b: f64| b > 0.0 && (a - b).abs() <= b / 10.0;
    if let Some((w, h)) = device_mm {
        let mut sized = screens.iter().enumerate().filter(|(_, (_, (sw, sh)))| near(w, *sw) && near(h, *sh));
        if let (Some((i, _)), None) = (sized.next(), sized.next()) {
            return Some(i);
        }
    }
    screens.iter().position(|(s, _)| ["eDP", "LVDS", "DSI"].iter().any(|k| s.starts_with(k)))
}

/// Keeps the windows of a screen that is about to go. A window kept before is kept only under this screen.
pub fn record<W: PartialEq>(aways: &mut Vec<Away<W>>, names: Vec<String>, windows: Vec<(W, (i32, i32))>) {
    for (window, _) in &windows {
        for away in aways.iter_mut() {
            away.windows.retain(|p| p.window != *window);
        }
    }
    aways.retain(|a| !a.windows.is_empty());
    if !windows.is_empty() {
        let windows = windows.into_iter().map(|(window, offset)| Parked { window, offset, placed: None }).collect();
        aways.push(Away { names, windows });
    }
}

/// After the screens were arranged: notes where the system put each parked window that has no note yet, and forgets
/// the windows that are gone (`alive` says which still exist).
pub fn note_placed<W: PartialEq>(aways: &mut Vec<Away<W>>, alive: impl Fn(&W) -> bool, placed: impl Fn(&W) -> Option<Placed>) {
    for away in aways.iter_mut() {
        away.windows.retain(|p| alive(&p.window));
        for p in away.windows.iter_mut().filter(|p| p.placed.is_none()) {
            p.placed = placed(&p.window);
        }
    }
    aways.retain(|a| !a.windows.is_empty());
}

/// A screen came back under `names`: the windows parked under one of them that are still where the system put them
/// (or have not been noted anywhere yet) are returned, with their offset. Every window parked under those names is
/// forgotten, moved or not.
pub fn take_back<W: PartialEq>(aways: &mut Vec<Away<W>>, names: &[String], placed: impl Fn(&W) -> Option<Placed>) -> Vec<(W, (i32, i32))> {
    let mut back = Vec::new();
    for away in aways.iter_mut().filter(|a| same_screen(&a.names, names)) {
        for p in away.windows.drain(..) {
            if p.placed.is_none() || p.placed == placed(&p.window) {
                back.push((p.window, p.offset));
            }
        }
    }
    aways.retain(|a| !a.windows.is_empty());
    back
}

/// Edge resistance: a pointer pushed from one screen onto another stays at the shared edge until `resistance` pixels of
/// push have built up (`push` is what was built up so far). `from` is where the pointer is and `to` where it is asked
/// to go. Returns where it goes and the push to keep. Nothing is held when `free` (a drag, or a program holds the
/// pointer), with no resistance, or when the move stays on one screen (which also gives the push back).
pub fn resist_edge(screens: &[(i32, i32, i32, i32)], from: (f64, f64), to: (f64, f64), resistance: f64, push: f64, free: bool) -> ((f64, f64), f64) {
    let inside = |r: &(i32, i32, i32, i32), p: (f64, f64)| p.0 >= f64::from(r.0) && p.0 < f64::from(r.0 + r.2) && p.1 >= f64::from(r.1) && p.1 < f64::from(r.1 + r.3);
    let here = screens.iter().find(|r| inside(r, from));
    let there = screens.iter().find(|r| inside(r, to));
    match (here, there) {
        (Some(h), Some(t)) if !free && resistance > 0.0 && h != t => {
            // how far past the edge it is asked to go
            let (right, bottom) = (f64::from(h.0 + h.2 - 1), f64::from(h.1 + h.3 - 1));
            let past_x = (f64::from(h.0) - to.0).max(to.0 - right).max(0.0);
            let past_y = (f64::from(h.1) - to.1).max(to.1 - bottom).max(0.0);
            let total = push + past_x.max(past_y);
            if total < resistance {
                let held = (to.0.clamp(f64::from(h.0), right), to.1.clamp(f64::from(h.1), bottom));
                (held, total)
            } else {
                (to, 0.0)
            }
        }
        // still on the edge it pushes at (moves of less than a pixel): the push is kept
        (Some(h), _) if to.0 < f64::from(h.0 + 1) || to.0 >= f64::from(h.0 + h.2 - 1) || to.1 < f64::from(h.1 + 1) || to.1 >= f64::from(h.1 + h.3 - 1) => (to, push),
        _ => (to, 0.0),
    }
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

/// The layouts of the displays panel (Super+P).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// Only the screen the panel was opened on.
    ThisScreen,
    /// The same picture on every screen, at a size they all have.
    Mirror,
    /// Every screen, as arranged.
    Extend,
    /// Only the first screen after the one the panel was opened on.
    SecondScreen,
}

impl Layout {
    pub const ALL: [Layout; 4] = [Layout::ThisScreen, Layout::Mirror, Layout::Extend, Layout::SecondScreen];

    pub fn label(self) -> &'static str {
        match self {
            Layout::ThisScreen => "This screen only",
            Layout::Mirror => "Mirror",
            Layout::Extend => "Extend",
            Layout::SecondScreen => "Second screen only",
        }
    }

    /// Whether it can be chosen with `count` screens plugged: with one, only the first.
    pub fn offered(self, count: usize) -> bool {
        self == Layout::ThisScreen || count >= 2
    }

    /// Which of `count` screens are lit, for a panel opened on screen `this`.
    pub fn lit(self, count: usize, this: usize) -> Vec<bool> {
        let other = (0..count).find(|&i| i != this);
        (0..count)
            .map(|i| match self {
                Layout::ThisScreen => i == this,
                Layout::Mirror | Layout::Extend => true,
                Layout::SecondScreen => Some(i) == other,
            })
            .collect()
    }
}

/// The wishes that light each screen (by connector name) as `lit` says. Positions and modes are left to the screens as
/// they are now, which is what [`plan`] keeps for a screen that stays lit.
#[cfg_attr(not(feature = "drm"), allow(dead_code))]
pub fn lit_rules(names: &[String], lit: &[bool]) -> Rules {
    names.iter().zip(lit).map(|(name, on)| (name.clone(), Wish { enabled: Some(*on), ..Default::default() })).collect()
}

/// The picture size for a mirror of screen `this` on all the others: the size it has now if they have it too, or else the
/// largest they share. `None` when they share none.
fn shared_size(heads: &[Head], this: usize, now: usize) -> Option<(i32, i32)> {
    let source = heads.get(this)?;
    let everywhere = |m: &&ModeInfo| heads.iter().all(|h| h.modes.iter().any(|o| (o.width, o.height) == (m.width, m.height)));
    let current = source.modes.get(now).filter(everywhere);
    let best = || source.modes.iter().filter(everywhere).max_by_key(|m| i64::from(m.width) * i64::from(m.height));
    current.or_else(best).map(|m| (m.width, m.height))
}

/// The wishes for a layout that makes a mirror, or that ends one. A mirror keeps the scale and turn of the screen it
/// shows. Ending one goes back to what the settings file says of each screen, its mirrors left out. `now` is the mode of
/// screen `this`.
#[cfg_attr(not(feature = "drm"), allow(dead_code))]
pub fn mirror_rules(layout: Layout, heads: &[Head], this: usize, now: usize, current: &Rules, file: &Rules) -> Result<Rules, String> {
    let mut rules = file.clone();
    let source = heads.get(this).ok_or("no such screen")?;
    if layout == Layout::Mirror {
        let (w, h) = shared_size(heads, this, now).ok_or("the screens share no picture size")?;
        let kept = wish_for(current, source).filter(|w| w.mirror.is_none()).cloned().unwrap_or_default();
        for head in heads {
            rules.insert(head.name.clone(), Wish { enabled: Some(true), mirror: Some(source.name.clone()), ..Default::default() });
        }
        rules.insert(source.name.clone(), Wish { enabled: Some(true), mode: Some((w, h, None)), scale: kept.scale, turn: kept.turn, ..Default::default() });
        return Ok(rules);
    }
    for (head, on) in heads.iter().zip(layout.lit(heads.len(), this)) {
        let own = wish_for(file, head).filter(|w| w.mirror.is_none()).cloned().unwrap_or_default();
        rules.insert(head.name.clone(), Wish { enabled: Some(on), ..own });
    }
    Ok(rules)
}

/// True when a screen lit now would be turned off by `lit`.
pub fn turns_off(now: &[bool], lit: &[bool]) -> bool {
    now.iter().zip(lit).any(|(now, lit)| *now && !lit)
}

/// The laptop's own panel: an eDP, LVDS or DSI connector. `test` names the panel instead (`ZOHARA_TEST_PANEL`, for the
/// virtual machine, whose connectors are called Virtual-N).
#[cfg_attr(not(feature = "drm"), allow(dead_code))]
pub fn is_panel(name: &str, test: Option<&str>) -> bool {
    match test {
        Some(panel) => name == panel,
        None => matches!(name.split('-').next(), Some("eDP" | "LVDS" | "DSI")),
    }
}

/// The panels the lid turns off when it closes: those lit, but only when another screen is lit too. Empty otherwise, so
/// that with no other screen the lid does what it did before.
#[cfg_attr(not(feature = "drm"), allow(dead_code))]
pub fn lid_panels(places: &[Place], test: Option<&str>) -> Vec<String> {
    if !places.iter().any(|p| p.enabled && !is_panel(&p.name, test)) {
        return Vec::new();
    }
    places.iter().filter(|p| p.enabled && is_panel(&p.name, test)).map(|p| p.name.clone()).collect()
}

/// What a shut lid asks for once the screens have changed.
#[cfg_attr(not(feature = "drm"), allow(dead_code))]
#[derive(Debug, PartialEq, Eq)]
pub enum LidStep {
    /// Another screen is lit and the panel is too: the panel goes dark.
    Darken,
    /// Nothing else is lit: what the lid darkened is given back.
    Restore,
    Nothing,
}

/// `held` says that the lid holds the panel dark now.
#[cfg_attr(not(feature = "drm"), allow(dead_code))]
pub fn lid_step(places: &[Place], test: Option<&str>, held: bool) -> LidStep {
    let other = places.iter().any(|p| p.enabled && !is_panel(&p.name, test));
    match (held, other) {
        (true, false) => LidStep::Restore,
        (false, true) if !lid_panels(places, test).is_empty() => LidStep::Darken,
        _ => LidStep::Nothing,
    }
}

/// One wish the lid changed: its key, what was there before and what the lid put there.
#[derive(Debug, Clone)]
pub struct LidChange {
    key: String,
    before: Option<Wish>,
    set: Wish,
}

/// The rules with the panels `names` dark. A screen that mirrors one of them shows its own picture meanwhile, or the
/// panel could not be turned off.
#[cfg_attr(not(feature = "drm"), allow(dead_code))]
pub fn lid_rules(heads: &[Head], rules: &Rules, names: &[String]) -> (Rules, Vec<LidChange>) {
    let mut new = rules.clone();
    let mut changes = Vec::new();
    let panels: Vec<&Head> = heads.iter().filter(|h| names.contains(&h.name)).collect();
    for head in heads {
        let wish = wish_for(rules, head).cloned().unwrap_or_default();
        let set = if names.contains(&head.name) {
            Wish { enabled: Some(false), ..wish }
        } else if wish.mirror.as_ref().is_some_and(|m| panels.iter().any(|p| *m == p.name || p.alias.as_ref() == Some(m))) {
            Wish { enabled: wish.enabled, ..Default::default() }
        } else {
            continue;
        };
        changes.push(LidChange { key: head.name.clone(), before: rules.get(&head.name).cloned(), set: set.clone() });
        new.insert(head.name.clone(), set);
    }
    (new, changes)
}

/// Puts back what the lid changed. A screen that was since lit, darkened or mirrored by somebody else is left as it is.
#[cfg_attr(not(feature = "drm"), allow(dead_code))]
pub fn lid_restore(rules: &mut Rules, changes: &[LidChange]) {
    for change in changes {
        if rules.get(&change.key).is_none_or(|w| (w.enabled, &w.mirror) != (change.set.enabled, &change.set.mirror)) {
            continue;
        }
        match &change.before {
            Some(wish) => rules.insert(change.key.clone(), wish.clone()),
            None => rules.remove(&change.key),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lid_darkens_a_mirrored_panel_and_puts_the_mirror_back() {
        let heads = [head("eDP-1", 1920, 1080), head("DP-1", 1920, 1080)];
        let mut rules = Rules::new();
        rules.insert("DP-1".into(), Wish { enabled: Some(true), mirror: Some("eDP-1".into()), ..Default::default() });
        let (dark, changes) = lid_rules(&heads, &rules, &["eDP-1".to_string()]);
        let places = plan(&heads, &dark, Some(1.0)).unwrap();
        assert!(!places[0].enabled && places[1].enabled && places[1].mirror.is_none());
        let mut back = dark.clone();
        lid_restore(&mut back, &changes);
        assert_eq!(back, rules);
        // the person lit the panel while the lid was shut: that stays
        let mut chosen = dark.clone();
        chosen.insert("eDP-1".into(), Wish { enabled: Some(true), ..Default::default() });
        lid_restore(&mut chosen, &changes);
        assert_eq!(chosen["eDP-1"].enabled, Some(true));
    }

    #[test]
    fn the_turned_panel_stays_turned_unless_asked_otherwise_or_mirrored() {
        let heads = [head("eDP-1", 1920, 1080), head("DP-1", 1920, 1080)];
        let turn_after = |rules: &Rules, held: &Rules| {
            let mut rules = rules.clone();
            keep_turn(&mut rules, held, &heads, None, Transform::_90);
            let places = plan(&heads, &rules, Some(1.0)).unwrap();
            (places[0].turn, places[1].turn)
        };
        let none = Rules::new();
        assert_eq!(turn_after(&none, &none), (Transform::_90, Transform::Normal));
        let mut asked = none.clone();
        asked.insert("eDP-1".into(), Wish { turn: Some(Transform::_180), ..Default::default() });
        assert_eq!(turn_after(&asked, &none), (Transform::_180, Transform::Normal), "a turn just asked for is taken");
        assert_eq!(turn_after(&asked, &asked), (Transform::_90, Transform::Normal), "an older one is not");
        for (from, to) in [("DP-1", "eDP-1"), ("eDP-1", "DP-1")] {
            let mut mirror = none.clone();
            mirror.insert(from.into(), Wish { mirror: Some(to.into()), ..Default::default() });
            assert_eq!(turn_after(&mirror, &none), (Transform::Normal, Transform::Normal), "{from} mirrors {to}");
        }
    }

    fn place(name: &str, enabled: bool) -> Place {
        Place { name: name.into(), enabled, mode: 0, position: (0, 0), scale: 1.0, turn: Transform::Normal, mirror: None }
    }

    #[test]
    fn the_panel_is_found_by_its_connector_or_by_the_test_name() {
        assert!(is_panel("eDP-1", None) && is_panel("LVDS-1", None) && is_panel("DSI-1", None));
        assert!(!is_panel("HDMI-A-1", None) && !is_panel("DP-1", None) && !is_panel("Virtual-1", None));
        assert!(is_panel("Virtual-1", Some("Virtual-1")) && !is_panel("eDP-1", Some("Virtual-1")));
    }

    #[test]
    fn a_shut_lid_follows_the_screens() {
        let both = [place("eDP-1", true), place("DP-1", true)];
        assert_eq!(lid_step(&both, None, false), LidStep::Darken, "a screen plugged in under the shut lid");
        let docked = [place("eDP-1", false), place("DP-1", true)];
        assert_eq!(lid_step(&docked, None, true), LidStep::Nothing);
        // the other screen went: the arrangement had to light the panel
        assert_eq!(lid_step(&[place("eDP-1", true)], None, true), LidStep::Restore);
        assert_eq!(lid_step(&[place("eDP-1", true)], None, false), LidStep::Nothing);
        assert_eq!(lid_step(&docked, None, false), LidStep::Nothing, "the panel was chosen off");
    }

    #[test]
    fn the_lid_turns_the_panel_off_only_with_another_screen_lit() {
        let both = [place("eDP-1", true), place("DP-1", true)];
        assert_eq!(lid_panels(&both, None), ["eDP-1"]);
        let panel_only = [place("eDP-1", true), place("DP-1", false)];
        assert!(lid_panels(&panel_only, None).is_empty(), "no other screen lit: the lid does what it did");
        let external_only = [place("eDP-1", false), place("DP-1", true)];
        assert!(lid_panels(&external_only, None).is_empty(), "the panel is already dark");
        assert_eq!(lid_panels(&[place("Virtual-1", true), place("Virtual-2", true)], Some("Virtual-1")), ["Virtual-1"]);
    }

    fn head(name: &str, width: i32, height: i32) -> Head {
        let modes = vec![
            ModeInfo { width, height, refresh: 60_000 },
            ModeInfo { width, height, refresh: 75_000 },
            ModeInfo { width: 800, height: 600, refresh: 60_317 },
        ];
        Head { name: name.into(), modes, preferred: 0, alias: None, dpi: None, dpi_scale: 1.0 }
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
        let p = plan(&two(), &Rules::new(), Some(1.0)).unwrap();
        assert_eq!(positions(&p), [(0, 0), (1280, 0)]);
        assert!(p.iter().all(|p| p.enabled && p.mode == 0 && p.scale == 1.0));
        assert!(plan(&[], &Rules::new(), Some(1.0)).unwrap().is_empty());
    }

    #[test]
    fn each_screen_has_a_scale_and_a_place_of_its_own() {
        let scaled = Wish { scale: Some(2.0), ..Default::default() };
        let p = plan(&two(), &rules(&[("A", scaled)]), Some(1.0)).unwrap();
        assert_eq!((p[0].scale, p[1].scale), (2.0, 1.0));
        assert_eq!(positions(&p), [(0, 0), (640, 0)]);
        // B left of A, and above: everything is shifted to start at 0, 0
        let p = plan(&two(), &rules(&[("A", at(0, 0)), ("B", at(-1024, 0))]), Some(1.0)).unwrap();
        assert_eq!(positions(&p), [(1024, 0), (0, 0)]);
        let p = plan(&two(), &rules(&[("B", at(100, -768))]), Some(1.0));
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
            assert!(plan(&two(), &bad, Some(1.0)).is_err(), "accepted: {bad:?}");
        }
        // one off is fine, and names of screens that are not there do not matter
        let p = plan(&two(), &rules(&[("A", off.clone()), ("C", off)]), Some(1.0)).unwrap();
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
        let (p, why) = plan_anyway(&two()[..1], &rules(&[("A", off)]), Some(1.0));
        assert!(p[0].enabled && why.is_some());
        // the places no longer meet once the middle one is gone
        let heads = vec![head("A", 1000, 800), head("C", 1000, 800)];
        let (p, why) = plan_anyway(&heads, &rules(&[("A", at(0, 0)), ("C", at(2000, 0))]), Some(1.0));
        assert_eq!(positions(&p), [(0, 0), (1000, 0)]);
        assert!(why.is_some());
        assert_eq!(plan_anyway(&heads, &Rules::new(), Some(1.0)).1, None);
    }

    #[test]
    fn the_edge_holds_the_pointer_until_enough_push_has_built_up() {
        let screens = [(0, 0, 1280, 800), (1280, 0, 1024, 768)];
        // no resistance: the pointer crosses at once
        assert_eq!(resist_edge(&screens, (1279.0, 400.0), (1282.0, 400.0), 0.0, 0.0, false), ((1282.0, 400.0), 0.0));
        // held at the edge, the push adds up across moves
        let (at, push) = resist_edge(&screens, (1279.0, 400.0), (1283.0, 400.0), 10.0, 0.0, false);
        assert_eq!((at, push), ((1279.0, 400.0), 4.0));
        let (at, push) = resist_edge(&screens, at, (1283.0, 400.0), 10.0, push, false);
        assert_eq!((at, push), ((1279.0, 400.0), 8.0));
        // the tenth pixel of push crosses
        assert_eq!(resist_edge(&screens, at, (1285.0, 400.0), 10.0, push, false), ((1285.0, 400.0), 0.0));
    }

    #[test]
    fn a_slow_push_of_less_than_a_pixel_at_a_time_gets_through() {
        let screens = [(0, 0, 1280, 800), (1280, 0, 1024, 768)];
        let (mut at, mut push) = ((1279.0, 400.0), 0.0);
        for _ in 0..200 {
            (at, push) = resist_edge(&screens, at, (at.0 + 0.4, at.1), 10.0, push, false);
        }
        assert!(at.0 >= 1280.0, "stuck at {at:?} with {push}");
    }

    #[test]
    fn a_drag_or_a_program_with_the_pointer_is_never_held_and_a_move_along_the_screen_gives_the_push_back() {
        let screens = [(0, 0, 1280, 800), (1280, 0, 1024, 768)];
        assert_eq!(resist_edge(&screens, (1279.0, 400.0), (1283.0, 400.0), 10.0, 0.0, true), ((1283.0, 400.0), 0.0));
        assert_eq!(resist_edge(&screens, (1000.0, 400.0), (1010.0, 300.0), 10.0, 7.0, false), ((1010.0, 300.0), 0.0));
        // a screen's own edge with nothing beyond it is not a shared edge
        assert_eq!(resist_edge(&screens, (0.0, 400.0), (-5.0, 400.0), 10.0, 0.0, false), ((-5.0, 400.0), 0.0));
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

    fn named(connector: &str, alias: &str, width: i32, height: i32) -> Head {
        Head { alias: Some(alias.into()), ..head(connector, width, height) }
    }

    #[test]
    fn a_wish_by_make_model_serial_follows_the_screen_to_another_connector() {
        let heads = vec![named("HDMI-A-2", "DEL U2719D CN0ABC", 1280, 800)];
        let by_alias = rules(&[("DEL U2719D CN0ABC", at(300, 0))]);
        assert_eq!(positions(&plan(&heads, &by_alias, Some(1.0)).unwrap()), [(0, 0)]);
        let also = rules(&[("DEL U2719D CN0ABC", at(0, 0)), ("B", at(1280, 0))]);
        let heads = vec![named("HDMI-A-2", "DEL U2719D CN0ABC", 1280, 800), head("B", 1024, 768)];
        assert_eq!(positions(&plan(&heads, &also, Some(1.0)).unwrap()), [(0, 0), (1280, 0)]);
        assert_eq!(wish_for(&by_alias, &heads[0]).and_then(|w| w.position), Some((300, 0)));
    }

    #[test]
    fn the_connector_wins_over_make_model_serial() {
        let one = named("HDMI-A-2", "DEL U2719D CN0ABC", 1280, 800);
        let both = rules(&[("DEL U2719D CN0ABC", at(900, 0)), ("HDMI-A-2", at(50, 0))]);
        assert_eq!(wish_for(&both, &one).and_then(|w| w.position), Some((50, 0)));
        assert_eq!(positions(&plan(&[one], &both, Some(1.0)).unwrap()), [(0, 0)]);
        // a screen with no make model serial has only its connector
        assert_eq!(wish_for(&Rules::new(), &head("HDMI-A-2", 1, 1)), None);
    }

    #[test]
    fn a_screen_that_came_back_has_a_name_in_common() {
        let away = vec!["HDMI-A-2".to_string(), "DEL U2719D CN0ABC".to_string()];
        assert!(same_screen(&away, &["DP-1".into(), "DEL U2719D CN0ABC".into()]));
        assert!(same_screen(&away, &["HDMI-A-2".into()]));
        assert!(!same_screen(&away, &["HDMI-A-1".into()]));
        assert!(!same_screen(&[], &["HDMI-A-1".into()]));
    }

    fn spot(screen: &str, x: i32, y: i32) -> Option<Placed> {
        Some(Placed { screen: screen.into(), shape: Shape::Free { offset: (x, y), size: (400, 300) } })
    }

    #[test]
    fn windows_go_back_when_nobody_moved_them() {
        let mut aways = Vec::new();
        record(&mut aways, vec!["B".into()], vec![(1u32, (100, 50)), (2, (0, 0))]);
        // the system puts them on A; the person then moves window 2 (it is no longer where it was noted)
        note_placed(&mut aways, |_| true, |w| if *w == 1 { spot("A", 900, 10) } else { spot("A", 20, 20) });
        assert_eq!(aways[0].windows[0].placed, spot("A", 900, 10));
        let moved = |w: &u32| if *w == 1 { spot("A", 900, 10) } else { spot("A", 300, 300) };
        let back = take_back(&mut aways, &["B".to_string()], &moved);
        assert_eq!(back, vec![(1, (100, 50))]);
        assert!(aways.is_empty());
    }

    #[test]
    fn a_window_moved_by_the_person_is_not_sent_back() {
        let mut aways = Vec::new();
        record(&mut aways, vec!["B".into()], vec![(7u32, (10, 10))]);
        note_placed(&mut aways, |_| true, |_| spot("A", 5, 5));
        // the person moved it on A (a different place now)
        let back = take_back(&mut aways, &["B".to_string()], |_| spot("A", 80, 5));
        assert!(back.is_empty());
        assert!(aways.is_empty(), "forgotten once the screen is back");
    }

    #[test]
    fn a_window_closed_is_not_sent_back_and_one_not_noted_yet_is() {
        let mut aways = Vec::new();
        record(&mut aways, vec!["B".into()], vec![(1u32, (1, 1)), (2, (2, 2))]);
        // 2 is closed before the note; 1 has no note yet (nothing could have moved it)
        note_placed(&mut aways, |w| *w == 1, |_| None);
        assert_eq!(aways[0].windows.len(), 1);
        assert_eq!(take_back(&mut aways, &["B".to_string()], |_| spot("A", 0, 0)), vec![(1, (1, 1))]);
    }

    #[test]
    fn a_maximised_window_is_known_by_its_screen_and_mode() {
        let max = || Some(Placed { screen: "A".into(), shape: Shape::Filled(Mode::Maximized) });
        let mut aways = Vec::new();
        record(&mut aways, vec!["B".into()], vec![(1u32, (0, 0)), (2, (0, 0))]);
        note_placed(&mut aways, |_| true, |_| max());
        // the person snapped window 2
        let now = |w: &u32| if *w == 1 { max() } else { Some(Placed { screen: "A".into(), shape: Shape::Filled(Mode::Snapped(crate::windows::Side::Left)) }) };
        assert_eq!(take_back(&mut aways, &["B".to_string()], now), vec![(1, (0, 0))]);
    }

    #[test]
    fn two_alike_screens_are_kept_by_their_connectors_alone() {
        let mut heads = two();
        heads[0].alias = Some("DEL X 0".into());
        assert_eq!(names_of("A", &heads), ["A", "DEL X 0"]);
        heads[1].alias = Some("DEL X 0".into());
        assert_eq!(names_of("A", &heads), ["A"]);
    }

    #[test]
    fn the_same_screens_are_told_by_their_connectors() {
        let places = plan(&two(), &Rules::new(), Some(1.0)).unwrap();
        assert!(same_screens(&places, &two()));
        assert!(!same_screens(&places, &two()[..1]));
        assert!(!same_screens(&places, &[head("A", 1280, 800), head("C", 1024, 768)]));
    }

    #[test]
    fn another_screen_on_a_connector_takes_the_files_wish_only() {
        let off = Wish { enabled: Some(false), ..Default::default() };
        let mut asked = rules(&[("A", off.clone()), ("B", off.clone())]);
        forget_wish(&mut asked, &rules(&[("B", at(0, 0))]), "A");
        forget_wish(&mut asked, &rules(&[("B", at(0, 0))]), "B");
        assert_eq!(asked, rules(&[("B", at(0, 0))]));
    }

    #[test]
    fn a_mirror_refuses_what_it_cannot_have() {
        let places = plan(&two(), &Rules::new(), Some(1.0)).unwrap();
        let now = &places[1];
        let mode = two()[1].modes[0];
        let asks = |w: Wish| asks_of_mirror(&w, now, mode, Some((0, 0)));
        assert!(!asks(Wish { enabled: Some(true), position: Some(now.position), scale: Some(1.0), turn: Some(Transform::Normal), ..Default::default() }));
        assert!(!asks(at(0, 0)), "the place asked of the screen it shows");
        assert!(asks(at(5, 5)));
        assert!(asks(Wish { turn: Some(Transform::_90), ..Default::default() }));
        assert!(asks(Wish { scale: Some(2.0), ..Default::default() }));
        assert!(asks(Wish { mode: Some((800, 600, None)), ..Default::default() }));
        assert!(!asks(Wish { enabled: Some(false), turn: Some(Transform::_90), ..Default::default() }));
    }

    #[test]
    fn a_touch_screen_is_found_by_name_size_or_as_the_built_in_one() {
        let screens = vec![("HDMI-A-1".to_string(), (600.0, 340.0)), ("eDP-1".to_string(), (310.0, 170.0))];
        assert_eq!(touch_screen(None, Some("HDMI-A-1"), &screens), Some(0));
        assert_eq!(touch_screen(Some((595.0, 335.0)), None, &screens), Some(0));
        assert_eq!(touch_screen(Some((309.0, 173.0)), None, &screens), Some(1));
        assert_eq!(touch_screen(None, None, &screens), Some(1));
        assert_eq!(touch_screen(None, None, &screens[..1]), None);
    }

    #[test]
    fn a_later_screen_takes_a_window_over_from_an_earlier_one() {
        let mut aways = Vec::new();
        record(&mut aways, vec!["B".into()], vec![(1u32, (10, 10))]);
        record(&mut aways, vec!["C".into()], vec![(1u32, (30, 30))]);
        assert_eq!(aways.len(), 1);
        assert_eq!(aways[0].names, ["C"]);
        note_placed(&mut aways, |_| true, |_| spot("A", 0, 0));
        assert_eq!(take_back(&mut aways, &["B".to_string()], |_| spot("A", 0, 0)), vec![]);
        assert_eq!(take_back(&mut aways, &["C".to_string()], |_| spot("A", 0, 0)), vec![(1, (30, 30))]);
    }

    #[test]
    fn the_layouts_light_the_screens_they_say() {
        use Layout::*;
        assert_eq!(ThisScreen.lit(2, 1), [false, true]);
        assert_eq!(Extend.lit(2, 1), [true, true]);
        assert_eq!(SecondScreen.lit(2, 1), [true, false], "the other one than the one the panel opened on");
        assert_eq!(SecondScreen.lit(3, 0), [false, true, false], "the first other screen in order");
        assert_eq!(ThisScreen.lit(1, 0), [true]);
    }

    #[test]
    fn with_one_screen_only_this_screen_can_be_chosen() {
        assert!(Layout::ThisScreen.offered(1));
        assert!(!Layout::Extend.offered(1));
        assert!(!Layout::SecondScreen.offered(1));
        assert!(Layout::Extend.offered(2) && Layout::SecondScreen.offered(2));
    }

    #[test]
    fn every_layout_with_two_screens_can_be_planned() {
        let names = vec!["A".to_string(), "B".to_string()];
        for layout in Layout::ALL {
            for this in 0..2 {
                let lit = layout.lit(2, this);
                let places = plan(&two(), &lit_rules(&names, &lit), Some(1.0)).unwrap_or_else(|e| panic!("{layout:?}: {e}"));
                assert_eq!(places.iter().map(|p| p.enabled).collect::<Vec<_>>(), lit, "{layout:?}");
            }
        }
    }

    #[test]
    fn mirroring_takes_a_size_every_screen_has() {
        // A is 1280x800, B is 1024x768, and both have 800x600
        let places = |r: &Rules| plan(&two(), r, Some(1.0)).unwrap();
        let r = mirror_rules(Layout::Mirror, &two(), 0, 0, &Rules::new(), &Rules::new()).unwrap();
        let p = places(&r);
        assert_eq!((p[0].mode, p[1].mode, p[1].mirror.as_deref()), (2, 2, Some("A")));
        // opened on B, B is the one shown
        let p = places(&mirror_rules(Layout::Mirror, &two(), 1, 0, &Rules::new(), &Rules::new()).unwrap());
        assert_eq!((p[0].mirror.as_deref(), p[1].mirror.as_deref()), (Some("B"), None));
        // two of the same size keep it, whatever larger ones they share
        let mut alike = vec![head("A", 1280, 800), head("B", 1280, 800)];
        assert_eq!(shared_size(&alike, 0, 2), Some((800, 600)), "the size it has now");
        assert_eq!(shared_size(&alike, 0, 0), Some((1280, 800)));
        alike[1].modes = vec![ModeInfo { width: 640, height: 480, refresh: 60_000 }];
        assert_eq!(shared_size(&alike, 0, 0), None);
        assert!(mirror_rules(Layout::Mirror, &alike, 0, 0, &Rules::new(), &Rules::new()).is_err());
    }

    #[test]
    fn a_mirror_keeps_the_scale_and_turn_and_ends_with_what_the_file_says() {
        let wish = Wish { scale: Some(2.0), turn: Some(Transform::_90), position: Some((0, 0)), ..Default::default() };
        let file = rules(&[("A", wish.clone())]);
        let mirror = mirror_rules(Layout::Mirror, &two(), 0, 0, &file, &file).unwrap();
        assert_eq!((mirror["A"].scale, mirror["A"].turn), (Some(2.0), Some(Transform::_90)));
        assert!(plan(&two(), &mirror, Some(1.0)).is_ok());
        for layout in [Layout::ThisScreen, Layout::Extend, Layout::SecondScreen] {
            let after = mirror_rules(layout, &two(), 0, 2, &mirror, &file).unwrap();
            assert!(after.values().all(|w| w.mirror.is_none()), "{layout:?}");
            assert_eq!((after["A"].mode, after["A"].scale), (None, Some(2.0)), "{layout:?}");
            let lit: Vec<bool> = plan(&two(), &after, Some(1.0)).unwrap().iter().map(|p| p.enabled).collect();
            assert_eq!(lit, layout.lit(2, 0));
        }
        // a mirror that the file itself asks for is left out too
        let file = rules(&[("B", Wish { mirror: Some("A".into()), ..Default::default() })]);
        let after = mirror_rules(Layout::SecondScreen, &two(), 0, 0, &file, &file).unwrap();
        assert_eq!(plan(&two(), &after, Some(1.0)).unwrap().iter().map(|p| p.enabled).collect::<Vec<_>>(), [false, true]);
    }

    #[test]
    fn the_settings_turns_are_the_eight_wl_output_ones() {
        assert_eq!(turn_of(0, false), Some(Transform::Normal));
        assert_eq!(turn_of(90, false), Some(Transform::_90));
        assert_eq!(turn_of(270, true), Some(Transform::Flipped270));
        assert_eq!(turn_of(0, true), Some(Transform::Flipped));
        for bad in [45, 360, 1] {
            assert_eq!(turn_of(bad, false), None, "{bad}");
        }
    }

    #[test]
    fn a_turned_screen_is_as_wide_as_its_panel_is_tall() {
        let mut p = plan(&two(), &Rules::new(), Some(1.0)).unwrap().remove(0);
        assert_eq!(p.size(ModeInfo { width: 1280, height: 800, refresh: 60_000 }), (1280, 800));
        p.turn = Transform::_90;
        assert_eq!(p.size(ModeInfo { width: 1280, height: 800, refresh: 60_000 }), (800, 1280));
        p.turn = Transform::Flipped270;
        assert_eq!(p.size(ModeInfo { width: 1280, height: 800, refresh: 60_000 }), (800, 1280));
        p.scale = 2.0;
        assert_eq!(p.size(ModeInfo { width: 1280, height: 800, refresh: 60_000 }), (400, 640));
    }

    #[test]
    fn a_turned_screen_is_planned_with_its_turned_size() {
        // A is 1280x800 turned: 800 wide on the desktop, so B starts at 800
        let turned = rules(&[("A", Wish { turn: Some(Transform::_90), ..Default::default() })]);
        let p = plan(&two(), &turned, Some(1.0)).unwrap();
        assert_eq!((p[0].turn, p[1].turn), (Transform::_90, Transform::Normal));
        assert_eq!(positions(&p), [(0, 0), (800, 0)]);
        // B given a place touching the turned A on its right side: the two stay as asked
        let fixed = rules(&[("A", Wish { turn: Some(Transform::_90), position: Some((0, 0)), ..Default::default() }), ("B", at(800, 0))]);
        assert_eq!(positions(&plan(&two(), &fixed, Some(1.0)).unwrap()), [(0, 0), (800, 0)]);
        // one pixel too far to the right, the two do not touch
        let apart = rules(&[("A", Wish { turn: Some(Transform::_90), position: Some((0, 0)), ..Default::default() }), ("B", at(801, 0))]);
        assert!(plan(&two(), &apart, Some(1.0)).is_err());
    }

    #[test]
    fn a_touch_point_on_a_turned_panel_is_taken_back_to_the_desktop() {
        // a 1920x1080 desktop shown turned: the panel is 1080 wide and 1920 tall
        let panel = Size::<f64, Logical>::from((1080.0, 1920.0));
        let on = |x: f64, y: f64, turn: Transform| desktop_point(turn, Point::<f64, Logical>::from((x, y)), panel);
        let at = |x: f64, y: f64| Point::<f64, Logical>::from((x, y));
        // the panel's top left is the desktop's top right, and its bottom left the desktop's top left
        assert_eq!(on(0.0, 0.0, Transform::_90), at(1920.0, 0.0));
        assert_eq!(on(0.0, 1920.0, Transform::_90), at(0.0, 0.0));
        assert_eq!(on(0.0, 0.0, Transform::Normal), at(0.0, 0.0));
        // the desktop's top left is drawn at the panel's bottom left, so a touch there is the desktop's top left
        let drawn = Transform::_90.invert().transform_point_in(at(0.0, 0.0), &Size::<f64, Logical>::from((1920.0, 1080.0)));
        assert_eq!(drawn, at(0.0, 1920.0));
        assert_eq!(on(drawn.x, drawn.y, Transform::_90), at(0.0, 0.0));
    }

    #[test]
    fn the_absolute_devices_are_turned_only_when_every_screen_is_turned_alike() {
        assert_eq!(shared_turn(&[Transform::_90, Transform::_90]), Transform::_90);
        assert_eq!(shared_turn(&[Transform::_90, Transform::Normal]), Transform::Normal);
        assert_eq!(shared_turn(&[Transform::Flipped]), Transform::Flipped);
        assert_eq!(shared_turn(&[]), Transform::Normal);
    }

    #[test]
    fn a_mirror_shows_the_mode_scale_and_turn_of_its_screen_and_takes_no_place() {
        let mirror = |source: &str| Wish { mirror: Some(source.into()), ..Default::default() };
        let heads = vec![head("A", 1280, 800), head("B", 1280, 800), head("C", 1024, 768)];
        // B mirrors A: the same size and place as A; C goes right of A, the mirror takes none
        let p = plan(&heads, &rules(&[("B", mirror("A"))]), Some(1.0)).unwrap();
        assert_eq!(p[1].mirror.as_deref(), Some("A"));
        assert_eq!((p[1].position, p[1].mode, p[1].scale, p[1].turn), (p[0].position, 0, 1.0, Transform::Normal));
        assert_eq!(positions(&p), [(0, 0), (0, 0), (1280, 0)]);
        // by make, model and serial, and turned along with the screen it shows
        let named_a = Head { alias: Some("DEL U2719D CN0ABC".into()), ..head("A", 1280, 800) };
        let heads = vec![named_a, head("B", 1280, 800)];
        let turned = rules(&[("A", Wish { turn: Some(Transform::Flipped90), ..Default::default() }), ("B", mirror("DEL U2719D CN0ABC"))]);
        let p = plan(&heads, &turned, Some(1.0)).unwrap();
        assert_eq!((p[1].turn, p[1].mirror.as_deref()), (Transform::Flipped90, Some("A")));
    }

    #[test]
    fn what_cannot_be_mirrored_is_refused() {
        let mirror = |source: &str| Wish { mirror: Some(source.into()), ..Default::default() };
        let off = Wish { enabled: Some(false), ..Default::default() };
        let heads = two();
        for bad in [
            rules(&[("B", mirror("NOPE"))]),
            rules(&[("B", mirror("B"))]),
            rules(&[("A", off.clone()), ("B", mirror("A"))]),
            rules(&[("B", mirror("A")), ("A", mirror("B"))]),
            rules(&[("B", Wish { mirror: Some("A".into()), position: Some((5, 5)), ..Default::default() })]),
            rules(&[("B", Wish { mirror: Some("A".into()), scale: Some(2.0), ..Default::default() })]),
            rules(&[("B", Wish { mirror: Some("A".into()), turn: Some(Transform::_90), ..Default::default() })]),
        ] {
            assert!(plan(&heads, &bad, Some(1.0)).is_err(), "accepted: {bad:?}");
        }
        // a mirror of a screen that is off may be off itself
        let three = vec![head("A", 1280, 800), head("B", 1280, 800), head("C", 1024, 768)];
        let off_mirror = rules(&[("A", off.clone()), ("B", Wish { mirror: Some("A".into()), enabled: Some(false), ..Default::default() })]);
        assert!(plan(&three, &off_mirror, Some(1.0)).is_ok());
        // a mirror of a screen with no mode of the same size cannot be shown
        let small = vec![head("A", 1280, 800), Head { modes: vec![ModeInfo { width: 800, height: 600, refresh: 60_000 }], preferred: 0, ..head("B", 800, 600) }];
        assert!(plan(&small, &rules(&[("B", mirror("A"))]), Some(1.0)).is_err());
        // when refused, the fallback gives the mirror up and the others stay
        let (p, why) = plan_anyway(&two(), &rules(&[("B", mirror("NOPE"))]), Some(1.0));
        assert!(why.is_some() && p.iter().all(|p| p.mirror.is_none() && p.enabled));
    }

    #[test]
    fn a_layout_that_turns_a_screen_off_is_told_so() {
        assert!(turns_off(&[true, true], &[true, false]));
        assert!(!turns_off(&[true, false], &[true, true]), "turning on turns nothing off");
        assert!(!turns_off(&[true, false], &[true, false]));
    }

    #[test]
    fn the_dpi_gives_each_screen_its_scale() {
        // (size in mm, pixels, built in, scale): a 14 in 1080p panel, a 13.5 in 2560x1600 one, a 14 in 2880x1800 one,
        // a 24 in 1080p and a 27 in 4K outside screen, and the sizes that cannot be trusted
        let cases = [
            (Some((310, 174)), (1920, 1080), true, 1.25),
            (Some((290, 181)), (2560, 1600), true, 1.75),
            (Some((300, 187)), (2880, 1800), true, 2.0),
            (Some((531, 299)), (1920, 1080), false, 1.0),
            (Some((597, 336)), (3840, 2160), false, 1.5),
            (Some((300, 170)), (1366, 768), true, 1.0),
            (Some((0, 0)), (1920, 1080), true, 1.0),
            (None, (1920, 1080), false, 1.0),
            (Some((160, 90)), (1920, 1080), false, 1.0),
            (Some((160, 100)), (1920, 1080), true, 1.0),
            (Some((16, 9)), (1920, 1080), false, 1.0),
            // a 10 in panel built upright steps down by its long and short sides, not by its width
            (Some((135, 216)), (1200, 1920), true, 1.5),
        ];
        for (size, pixels, built_in, want) in cases {
            assert_eq!(dpi_scale(size, pixels, built_in), want, "{size:?} {pixels:?} built in {built_in}");
        }
        let d = dpi(Some((310, 174)), (1920, 1080)).unwrap();
        assert!((d - 157.4).abs() < 1.0, "{d}");
    }

    #[test]
    fn the_scale_steps_down_until_720_lines_fit() {
        // 200x125 mm at 1280x800 is about 163 DPI, which would be 1.5: at 1.25 only 1024 wide is left, so it is 1
        assert_eq!(dpi_scale(Some((200, 125)), (1280, 800), false), 1.0);
        // the same size at 2560x1600 is dense enough to keep 2
        assert_eq!(dpi_scale(Some((200, 125)), (2560, 1600), false), 2.0);
    }

    #[test]
    fn the_chosen_size_beats_the_dpi_and_a_screens_own_wish_beats_both() {
        let dense = Head { dpi_scale: 2.0, ..head("A", 1920, 1080) };
        let heads = [dense];
        assert_eq!(plan(&heads, &Rules::new(), None).unwrap()[0].scale, 2.0);
        assert_eq!(plan(&heads, &Rules::new(), Some(1.5)).unwrap()[0].scale, 1.5);
        let own = rules(&[("A", Wish { scale: Some(1.25), ..Default::default() })]);
        assert_eq!(plan(&heads, &own, Some(1.5)).unwrap()[0].scale, 1.25);
        assert_eq!(plan(&heads, &own, None).unwrap()[0].scale, 1.25);
    }
}
