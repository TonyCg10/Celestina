//! The video keys a person may change: back, forward, slower, faster and normal speed, each a single character.

/// An action of the video keys, in the order the settings keep them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VideoKey {
    Back,
    Forward,
    Slower,
    Faster,
    Normal,
}

impl VideoKey {
    pub const ALL: [VideoKey; 5] = [
        Self::Back,
        Self::Forward,
        Self::Slower,
        Self::Faster,
        Self::Normal,
    ];

    /// The id of its row, and its word in the file.
    pub const fn id(self) -> &'static str {
        match self {
            Self::Back => "video_key_back",
            Self::Forward => "video_key_forward",
            Self::Slower => "video_key_slower",
            Self::Faster => "video_key_faster",
            Self::Normal => "video_key_normal",
        }
    }

    /// Whether a key may be this character: one the page script can name,
    /// written without Shift for a letter.
    pub fn usable(c: char) -> bool {
        !c.is_whitespace() && !c.is_control() && c.to_lowercase().eq(std::iter::once(c))
    }

    /// The key of a fresh Berilo.
    pub fn factory(self) -> char {
        match self {
            Self::Back => 'z',
            Self::Forward => 'x',
            Self::Slower => 's',
            Self::Faster => 'd',
            Self::Normal => 'r',
        }
    }
}
