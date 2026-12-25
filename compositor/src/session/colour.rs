//! Colour filters for the whole screen: invert, grey, and three filters for colour blindness (protan, deutan, tritan).
//! Each filter is a 3x4 matrix applied to every pixel, `[r, g, b]` times the matrix with a 1 added. The colour blindness
//! matrices are the severity-1 values of Machado, Oliveira and Fernandes (2009), applied to the screen's own values
//! (not linearised), so they are an approximation. The matrices are unit tested; the pass that applies them is in
//! `render/filter.rs`.

/// One filter. `Off` draws the screen as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Filter {
    #[default]
    Off,
    Invert,
    Grey,
    Protanopia,
    Deuteranopia,
    Tritanopia,
}

/// The order the shortcut goes through the filters in.
const ORDER: [Filter; 6] = [Filter::Off, Filter::Invert, Filter::Grey, Filter::Protanopia, Filter::Deuteranopia, Filter::Tritanopia];

impl Filter {
    /// The name the settings file and the shortcut use.
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "off" => Self::Off,
            "invert" => Self::Invert,
            "grey" | "gray" => Self::Grey,
            "protanopia" => Self::Protanopia,
            "deuteranopia" => Self::Deuteranopia,
            "tritanopia" => Self::Tritanopia,
            _ => return None,
        })
    }

    /// The name `named` reads.
    pub fn name(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Invert => "invert",
            Self::Grey => "grey",
            Self::Protanopia => "protanopia",
            Self::Deuteranopia => "deuteranopia",
            Self::Tritanopia => "tritanopia",
        }
    }

    /// The filter after this one, in the shortcut's order; after the last comes `Off` again.
    pub fn next(self) -> Self {
        let at = ORDER.iter().position(|f| *f == self).unwrap_or(0);
        ORDER[(at + 1) % ORDER.len()]
    }

    /// The three rows of the matrix: each is the weights of red, green, blue and a constant (the last column).
    pub fn rows(self) -> [[f32; 4]; 3] {
        match self {
            Self::Off => [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]],
            Self::Invert => [[-1.0, 0.0, 0.0, 1.0], [0.0, -1.0, 0.0, 1.0], [0.0, 0.0, -1.0, 1.0]],
            Self::Grey => {
                let luma = [0.2126, 0.7152, 0.0722, 0.0];
                [luma, luma, luma]
            }
            Self::Protanopia => [[0.152286, 1.052583, -0.204868, 0.0], [0.114503, 0.786281, 0.099216, 0.0], [-0.003882, -0.048116, 1.051998, 0.0]],
            Self::Deuteranopia => [[0.367322, 0.860646, -0.227968, 0.0], [0.280085, 0.672501, 0.047413, 0.0], [-0.011820, 0.042940, 0.968881, 0.0]],
            Self::Tritanopia => [[1.255528, -0.076749, -0.178779, 0.0], [-0.078411, 0.930809, 0.147602, 0.0], [0.004733, 0.691367, 0.303900, 0.0]],
        }
    }

    /// The colour of one pixel after the filter, as the shader works it out.
    #[cfg(test)]
    pub fn apply(self, colour: [f32; 3]) -> [f32; 3] {
        let rows = self.rows();
        let mut out = [0.0; 3];
        for (i, row) in rows.iter().enumerate() {
            out[i] = row[0] * colour[0] + row[1] * colour[1] + row[2] * colour[2] + row[3];
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f32; 3], b: [f32; 3]) -> bool {
        a.iter().zip(b.iter()).all(|(x, y)| (x - y).abs() < 1e-3)
    }

    #[test]
    fn the_names_are_read_and_others_are_not() {
        assert_eq!(Filter::named("invert"), Some(Filter::Invert));
        assert_eq!(Filter::named("gray"), Some(Filter::Grey));
        assert_eq!(Filter::named("protanopia"), Some(Filter::Protanopia));
        assert_eq!(Filter::named("sepia"), None);
        assert_eq!(Filter::named(""), None);
        assert!(ORDER.iter().all(|f| Filter::named(f.name()) == Some(*f)));
    }

    #[test]
    fn the_shortcut_goes_round_and_back_to_off() {
        let mut f = Filter::Off;
        let mut seen = Vec::new();
        for _ in 0..6 {
            f = f.next();
            seen.push(f);
        }
        assert_eq!(seen.last(), Some(&Filter::Off));
        assert_eq!(seen.len(), 6);
        assert_eq!(Filter::Tritanopia.next(), Filter::Off);
    }

    #[test]
    fn off_changes_nothing_and_invert_turns_white_black() {
        assert!(close(Filter::Off.apply([0.2, 0.5, 0.9]), [0.2, 0.5, 0.9]));
        assert!(close(Filter::Invert.apply([1.0, 1.0, 1.0]), [0.0, 0.0, 0.0]));
        assert!(close(Filter::Invert.apply([0.25, 0.0, 1.0]), [0.75, 1.0, 0.0]));
    }

    #[test]
    fn grey_gives_one_level_to_every_channel() {
        let g = Filter::Grey.apply([1.0, 0.0, 0.0]);
        assert!(close(g, [0.2126, 0.2126, 0.2126]));
        assert!(close(Filter::Grey.apply([1.0, 1.0, 1.0]), [1.0, 1.0, 1.0]), "white stays white");
    }

    #[test]
    fn the_colour_blindness_filters_keep_white_and_grey_as_they_are() {
        for f in [Filter::Protanopia, Filter::Deuteranopia, Filter::Tritanopia] {
            for row in f.rows() {
                let sum = row[0] + row[1] + row[2];
                assert!((sum - 1.0).abs() < 1e-3, "{f:?} row sums to {sum}");
            }
            assert!(close(f.apply([1.0, 1.0, 1.0]), [1.0, 1.0, 1.0]), "{f:?} keeps white");
            assert!(close(f.apply([0.5, 0.5, 0.5]), [0.5, 0.5, 0.5]), "{f:?} keeps grey");
        }
    }

    #[test]
    fn a_protan_filter_changes_pure_red_and_green() {
        let red = Filter::Protanopia.apply([1.0, 0.0, 0.0]);
        assert!(close(red, [0.152286, 0.114503, -0.003882]), "{red:?}");
        assert!(close(Filter::Off.apply([1.0, 0.0, 0.0]), [1.0, 0.0, 0.0]));
    }
}
