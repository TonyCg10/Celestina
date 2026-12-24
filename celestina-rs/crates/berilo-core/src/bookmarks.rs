//! Bookmarks: a bounded JSON tree of folders and bookmarks, web addresses only.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::store::{read_bounded, write_atomic, StoreError, MAX_FILE_BYTES};
use crate::tab::{clamp_title, is_restorable_url};

/// Deepest folder nesting kept.
pub const MAX_DEPTH: usize = 32;
/// Most nodes (folders and bookmarks) kept.
pub const MAX_NODES: usize = 100_000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Node {
    Folder {
        #[serde(default)]
        title: String,
        #[serde(default)]
        children: Vec<Node>,
    },
    Bookmark {
        #[serde(default)]
        title: String,
        url: String,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bookmarks {
    #[serde(default)]
    pub roots: Vec<Node>,
}

impl Bookmarks {
    /// Reads at most 16 MiB, then drops non-web URLs, clamps titles and caps
    /// depth and node count.
    pub fn load(path: &Path) -> Result<Bookmarks, StoreError> {
        let bytes = read_bounded(path, MAX_FILE_BYTES)?;
        let mut bookmarks: Bookmarks =
            serde_json::from_slice(&bytes).map_err(|source| StoreError::Decode {
                path: path.to_path_buf(),
                source,
            })?;
        bookmarks.sanitize();
        Ok(bookmarks)
    }

    pub fn save(&self, path: &Path) -> Result<(), StoreError> {
        let bytes = serde_json::to_vec_pretty(self).map_err(StoreError::Encode)?;
        write_atomic(path, &bytes, MAX_FILE_BYTES)
    }

    /// Applies the web-address rule and the size caps in place.
    pub fn sanitize(&mut self) {
        let mut budget = MAX_NODES;
        sanitize_nodes(&mut self.roots, 1, &mut budget);
    }

    /// Bookmarks whose URL or title contains `query` (case-insensitive), in tree order.
    pub fn matches(&self, query: &str, limit: usize) -> Vec<(&str, &str)> {
        let needle = query.to_lowercase();
        let mut found = Vec::new();
        collect(&self.roots, &needle, limit, &mut found);
        found
    }
}

fn sanitize_nodes(nodes: &mut Vec<Node>, depth: usize, budget: &mut usize) {
    nodes.retain_mut(|node| {
        let keep = match node {
            Node::Bookmark { title, url } => {
                clamp_title(title);
                is_restorable_url(url)
            }
            Node::Folder { title, .. } => {
                clamp_title(title);
                depth <= MAX_DEPTH
            }
        };
        if !keep || *budget == 0 {
            return false;
        }
        *budget -= 1;
        if let Node::Folder { children, .. } = node {
            sanitize_nodes(children, depth + 1, budget);
        }
        true
    });
}

fn collect<'a>(nodes: &'a [Node], needle: &str, limit: usize, out: &mut Vec<(&'a str, &'a str)>) {
    for node in nodes {
        if out.len() >= limit {
            return;
        }
        match node {
            Node::Bookmark { title, url } => {
                if url.to_lowercase().contains(needle) || title.to_lowercase().contains(needle) {
                    out.push((title, url));
                }
            }
            Node::Folder { children, .. } => collect(children, needle, limit, out),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    struct Dir(std::path::PathBuf);

    impl Dir {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "berilo-core-bookmarks-{tag}-{}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("test dir");
            Self(dir)
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn bookmarks_drop_non_http() {
        let dir = Dir::new("nonhttp");
        let path = dir.0.join("marcadores.json");
        let text = r#"{"roots":[
            {"type":"bookmark","title":"js","url":"javascript:alert(1)"},
            {"type":"folder","title":"f","children":[
              {"type":"bookmark","title":"file","url":"file:///etc/passwd"},
              {"type":"bookmark","title":"ok","url":"https://ok.example/"}]},
            {"type":"bookmark","title":"blank","url":"about:blank"}]}"#;
        fs::write(&path, text).expect("write");
        let loaded = Bookmarks::load(&path).expect("load");
        let urls: Vec<&str> = loaded.matches("", 10).iter().map(|(_, u)| *u).collect();
        assert_eq!(urls, ["https://ok.example/", "about:blank"]);
        let out = dir.0.join("out.json");
        loaded.save(&out).expect("save");
        assert_eq!(Bookmarks::load(&out).expect("reload"), loaded);
    }

    #[test]
    fn bookmarks_depth_capped() {
        let dir = Dir::new("depth");
        let path = dir.0.join("marcadores.json");
        let mut json =
            String::from(r#"{"type":"bookmark","title":"deep","url":"https://deep.example/"}"#);
        for _ in 0..40 {
            json = format!(r#"{{"type":"folder","title":"f","children":[{json}]}}"#);
        }
        fs::write(&path, format!(r#"{{"roots":[{json}]}}"#)).expect("write");
        let loaded = Bookmarks::load(&path).expect("load");
        let mut depth = 0;
        let mut nodes = &loaded.roots;
        while let Some(Node::Folder { children, .. }) = nodes.first() {
            depth += 1;
            nodes = children;
        }
        assert_eq!(depth, MAX_DEPTH);
        assert!(loaded.matches("deep", 10).is_empty());
    }

    #[test]
    fn bookmarks_cap_nodes_and_clamp_titles() {
        let mut b = Bookmarks {
            roots: (0..MAX_NODES + 5)
                .map(|i| Node::Bookmark {
                    title: String::new(),
                    url: format!("https://a.example/{i}"),
                })
                .collect(),
        };
        b.roots.push(Node::Bookmark {
            title: "\u{e9}".repeat(1000),
            url: "https://t.example/".into(),
        });
        b.sanitize();
        assert_eq!(b.roots.len(), MAX_NODES);
        let mut t = Bookmarks {
            roots: vec![Node::Bookmark {
                title: "\u{e9}".repeat(1000),
                url: "https://t.example/".into(),
            }],
        };
        t.sanitize();
        assert!(t.matches("", 1)[0].0.len() <= 1024);
    }
}
