//! The fixed lists Explorar shows: the featured applications and the AppStream categories.
//! Edit them here; nothing else decides what is featured (the catalog has no popularity).

/// A featured slot: the catalog keys it may be found under, first match wins (an
/// application's key is its lower-cased id without `.desktop`).
pub struct Featured {
    pub keys: &'static [&'static str],
}

/// The slots of «Destacados», in order; a slot with no match in the catalog is skipped.
pub const FEATURED: [Featured; 3] = [
    Featured {
        keys: &["blender", "org.blender.blender"],
    },
    Featured {
        keys: &["org.godotengine.godot", "godot"],
    },
    Featured {
        keys: &["md.obsidian.obsidian"],
    },
];

/// An AppStream main category and its icon.
pub struct Category {
    pub key: &'static str,
    pub icon: &'static str,
}

/// The nine categories of the preview, in order.
pub const CATEGORIES: [Category; 9] = [
    Category {
        key: "Game",
        icon: "gamepad-2",
    },
    Category {
        key: "AudioVideo",
        icon: "film",
    },
    Category {
        key: "Graphics",
        icon: "image",
    },
    Category {
        key: "Development",
        icon: "folder-code",
    },
    Category {
        key: "Office",
        icon: "file-text",
    },
    Category {
        key: "Network",
        icon: "globe",
    },
    Category {
        key: "Utility",
        icon: "toolbox",
    },
    Category {
        key: "System",
        icon: "cpu",
    },
    Category {
        key: "Education",
        icon: "calculator",
    },
];

/// The category with this AppStream key.
pub fn category(key: &str) -> Option<&'static Category> {
    CATEGORIES.iter().find(|category| category.key == key)
}
