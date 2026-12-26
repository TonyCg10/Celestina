//! The label of an icon control: the name it shows in a popup, why it is off
//! while it is, and the key that does the same, joined in one line (spec
//! icon-labels §5.1). The words come from the app; this holds no copy.
#![forbid(unsafe_code)]

#[cfg(test)]
mod tests;

use std::borrow::Cow;

use celestina_ui::{Key, LabelText, View, ViewKind};

/// What separates the parts of a label's line.
pub const SEPARATOR: &str = " · ";

/// The words an icon control carries for its popup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label {
    name: Cow<'static, str>,
    key: Option<Cow<'static, str>>,
    off_because: Option<&'static str>,
    beside: bool,
}

impl Label {
    /// A label with a fixed name.
    pub fn new(name: &'static str) -> Label {
        Label {
            name: Cow::Borrowed(name),
            key: None,
            off_because: None,
            beside: false,
        }
    }

    /// A label whose name the app builds (a name that holds a device's, say).
    pub fn owned(name: String) -> Label {
        Label {
            name: Cow::Owned(name),
            key: None,
            off_because: None,
            beside: false,
        }
    }

    /// The key that does the same as the control, shown last.
    pub fn key(mut self, key: impl Into<Cow<'static, str>>) -> Label {
        self.key = Some(key.into());
        self
    }

    /// Why the control is off, shown after the name only while it is.
    pub fn off_because(mut self, why: &'static str) -> Label {
        self.off_because = Some(why);
        self
    }

    /// The popup sits to the right of the control, centred on it vertically,
    /// for a control in a column (spec icon-labels §5.3).
    pub fn beside(mut self) -> Label {
        self.beside = true;
        self
    }

    /// [`Label::text`] as a view's label, with the side the popup takes.
    pub fn label_text(&self, enabled: bool) -> LabelText {
        let text = LabelText::from(self.text(enabled));
        if self.beside {
            text.beside()
        } else {
            text
        }
    }

    /// The line the popup shows: name, then the reason while `enabled` is
    /// false, then the key.
    pub fn text(&self, enabled: bool) -> String {
        let reason = self.off_because.filter(|_| !enabled);
        let mut text = self.name.clone().into_owned();
        for part in [reason, self.key.as_deref()].into_iter().flatten() {
            text.push_str(SEPARATOR);
            text.push_str(part);
        }
        text
    }
}

/// The icon-only controls of a built view: those that answer the pointer
/// (or only its hover), draw an icon and show no words.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IconLabels {
    /// How many carry a label.
    pub labelled: usize,
    /// The keys of those that carry none (or an empty one): nothing would
    /// say what they do.
    pub unlabelled: Vec<Key>,
}

/// Walks `view` for its icon-only controls: what an app's tests check so
/// that none of them goes without a name.
pub fn icon_labels(view: &View) -> IconLabels {
    fn draws_icon(view: &View) -> bool {
        matches!(view.kind, ViewKind::Icon { .. }) || view.children.iter().any(draws_icon)
    }
    fn shows_words(view: &View) -> bool {
        matches!(
            view.kind,
            ViewKind::Text { .. } | ViewKind::Marquee { .. } | ViewKind::Field { .. }
        ) || view.children.iter().any(shows_words)
    }
    fn walk(view: &View, out: &mut IconLabels) {
        if (view.interactive || view.hover_only) && draws_icon(view) && !shows_words(view) {
            match &view.label {
                Some(label) if !label.as_str().is_empty() => out.labelled += 1,
                _ => out.unlabelled.push(view.key),
            }
        }
        for child in &view.children {
            walk(child, out);
        }
    }
    let mut out = IconLabels::default();
    walk(view, &mut out);
    out
}
