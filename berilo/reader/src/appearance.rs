//! How the reading view looks: face, text size, column width and background, as the approved card offers them.

/// The text size's bounds, in CSS px.
pub const SIZE_MIN: u8 = 14;
pub const SIZE_MAX: u8 = 28;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Face {
    #[default]
    Serif,
    Sans,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Width {
    Narrow,
    #[default]
    Medium,
    Wide,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Background {
    #[default]
    Dark,
    Sepia,
    Light,
}

impl Face {
    /// In the order the card shows them.
    pub const ALL: [Self; 2] = [Self::Serif, Self::Sans];

    fn word(self) -> &'static str {
        match self {
            Self::Serif => "serif",
            Self::Sans => "sans",
        }
    }
}

impl Width {
    /// In the order the card shows them.
    pub const ALL: [Self; 3] = [Self::Narrow, Self::Medium, Self::Wide];

    fn word(self) -> &'static str {
        match self {
            Self::Narrow => "narrow",
            Self::Medium => "medium",
            Self::Wide => "wide",
        }
    }
}

impl Background {
    /// In the order the card shows them.
    pub const ALL: [Self; 3] = [Self::Dark, Self::Sepia, Self::Light];

    fn word(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Sepia => "sepia",
            Self::Light => "light",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Appearance {
    pub face: Face,
    size: u8,
    pub width: Width,
    pub background: Background,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            face: Face::default(),
            size: 19,
            width: Width::default(),
            background: Background::default(),
        }
    }
}

impl Appearance {
    /// The text size, within [`SIZE_MIN`] and [`SIZE_MAX`].
    pub fn size(self) -> u8 {
        self.size
    }

    /// The same look at `size`, held within the bounds.
    #[must_use]
    pub fn sized(self, size: u8) -> Self {
        Self {
            size: size.clamp(SIZE_MIN, SIZE_MAX),
            ..self
        }
    }

    /// The word `ajustes.toml` keeps: `serif 19 medium dark`.
    pub fn word(self) -> String {
        let (face, width, background) = self.words();
        format!("{face} {} {width} {background}", self.size)
    }

    /// The look of exactly that word; a size out of bounds is not one.
    pub fn named(word: &str) -> Option<Self> {
        let [face, size, width, background] = word.split(' ').collect::<Vec<_>>()[..] else {
            return None;
        };
        let size = size.parse().ok()?;
        Some(Self {
            face: Face::ALL.into_iter().find(|f| f.word() == face)?,
            size: (SIZE_MIN..=SIZE_MAX).contains(&size).then_some(size)?,
            width: Width::ALL.into_iter().find(|w| w.word() == width)?,
            background: Background::ALL
                .into_iter()
                .find(|b| b.word() == background)?,
        })
    }

    pub(crate) fn words(self) -> (&'static str, &'static str, &'static str) {
        (self.face.word(), self.width.word(), self.background.word())
    }

    /// `A+`.
    #[must_use]
    pub fn larger(self) -> Self {
        self.sized(self.size.saturating_add(1))
    }

    /// `A−`.
    #[must_use]
    pub fn smaller(self) -> Self {
        self.sized(self.size.saturating_sub(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_word_of_the_file_reads_back() {
        let look = Appearance {
            face: Face::Sans,
            width: Width::Wide,
            background: Background::Sepia,
            ..Appearance::default().larger()
        };
        assert_eq!(look.word(), "sans 20 wide sepia");
        assert_eq!(Appearance::named(&look.word()), Some(look));
        for bad in [
            "",
            "sans 20 wide",
            "sans 99 wide sepia",
            "mono 20 wide sepia",
        ] {
            assert_eq!(Appearance::named(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_size_stays_within_its_bounds() {
        let look = Appearance::default();
        assert_eq!(look.sized(1).smaller().size(), SIZE_MIN);
        assert_eq!(look.sized(u8::MAX).larger().size(), SIZE_MAX);
        assert_eq!(look.larger().size(), 20);
    }
}
