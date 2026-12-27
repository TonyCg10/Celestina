//! The address bar's guess of the width a site and its port take, before the
//! text is measured: the bar stays one line, so it decides what gives way.

/// An upper bound of a glyph's advance in ems, so that a site is cut a little
/// early rather than run past the field, but only just.
fn em(c: char) -> f32 {
    // Geist Semibold, `a` to `z`, in thousandths.
    const LOWER: [u16; 26] = [
        580, 621, 580, 621, 591, 429, 620, 601, 269, 308, 628, 297, 892, 601, 603, 621, 621, 409,
        553, 427, 597, 584, 839, 628, 570, 567,
    ];
    match c {
        'a'..='z' => f32::from(LOWER[c as usize - 'a' as usize]) / 1000.0,
        '0'..='9' => 0.69,
        '.' => 0.26,
        '-' | ':' => 0.42,
        'M' | 'W' => 0.98,
        c if !c.is_ascii() => 1.0,
        c if c.is_ascii_uppercase() => 0.75,
        _ => 0.62,
    }
}

/// The guessed width of `text` at type size `size`.
pub fn of(text: &str, size: f32) -> f32 {
    text.chars().map(em).sum::<f32>() * size
}

/// `site` as it shows in `room` px: whole when it fits, else cut on the left,
/// so that its end (the part that says whose site it is) stays in sight.
pub fn tail(site: &str, room: f32, size: f32) -> String {
    if of(site, size) <= room {
        return site.to_owned();
    }
    // The ellipsis is narrower than one em.
    let mut left = room - size;
    let kept = site.chars().rev().take_while(|c| {
        left -= em(*c) * size;
        left >= 0.0
    });
    let mut out: Vec<char> = kept.collect();
    out.push('\u{2026}');
    out.into_iter().rev().collect()
}

#[cfg(test)]
mod tests {
    /// Widths Geist Semibold 13 px really takes; the guess must not fall short,
    /// nor be so long that a site that fits the narrowest bar (90 px) drops.
    #[test]
    fn the_site_width_guess_is_never_short_for_wide_glyphs() {
        for (site, real) in [
            ("mmmmmmmmmmm.com", 154.0),
            ("wmwmwmwmwm.com", 138.0),
            ("wwwwwwwwwwwww.com", 169.0),
            ("libertycity.net", 85.8),
        ] {
            assert!(
                site.chars().map(super::em).sum::<f32>() * 13.0 >= real,
                "{site}"
            );
            assert!(real > 90.0 || site.chars().map(super::em).sum::<f32>() * 13.0 <= 90.0);
        }
    }

    #[test]
    fn a_site_that_does_not_fit_keeps_its_end() {
        assert_eq!(super::tail("github.com", 200.0, 14.0), "github.com");
        let cut = super::tail("secure-bank.accounts-check.com", 100.0, 14.0);
        assert!(
            cut.starts_with('\u{2026}') && cut.ends_with("check.com"),
            "{cut}"
        );
        assert!(super::of(&cut, 14.0) <= 100.0 + 14.0, "{cut}");
    }
}
