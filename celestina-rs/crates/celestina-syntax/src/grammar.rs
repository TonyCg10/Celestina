//! The grammar set (bat's, plus the suite's own, all embedded) and role selectors.

use std::fmt;
use std::str::FromStr;

use syntect::highlighting::ScopeSelectors;
use syntect::parsing::{Scope, SyntaxDefinition, SyntaxReference, SyntaxSet};

use crate::Role;

/// A grammar of one [`Grammars`] set; meaningless for any other set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GrammarId(usize);

#[derive(Debug)]
pub enum SyntaxError {
    /// One of the embedded grammars or a role selector did not parse.
    Grammar { name: &'static str, message: String },
}

impl fmt::Display for SyntaxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SyntaxError::Grammar { name, message } => write!(f, "grammar {name}: {message}"),
        }
    }
}

impl std::error::Error for SyntaxError {}

const OWN: [(&str, &str); 4] = [
    ("KDL", include_str!("../syntaxes/KDL.sublime-syntax")),
    (
        "Desktop",
        include_str!("../syntaxes/Desktop.sublime-syntax"),
    ),
    (
        "Systemd",
        include_str!("../syntaxes/Systemd.sublime-syntax"),
    ),
    ("Meson", include_str!("../syntaxes/Meson.sublime-syntax")),
];

// Later entries win a tie in match power, as later theme items do.
const ROLES: [(Role, &str); 12] = [
    (Role::Keyword, "keyword, storage.type, storage.modifier, keyword.control"),
    (Role::Function, "entity.name.function, support.function, variable.function, support.macro, entity.name.macro"),
    (
        Role::Type,
        "entity.name.type, entity.name.class, entity.name.struct, entity.name.enum, entity.name.section, support.type, support.class, entity.other.inherited-class",
    ),
    (Role::BuiltIn, "support.function.builtin, constant.language, support.constant"),
    (
        Role::Attribute,
        "meta.annotation, meta.attribute, meta.preprocessor, keyword.control.import, entity.name.tag, entity.other.attribute-name",
    ),
    (Role::String, "string"),
    (Role::Escape, "constant.character.escape, constant.other.placeholder"),
    (Role::Number, "constant.numeric, constant.other"),
    (Role::Comment, "comment, comment.block.documentation"),
    (Role::Operator, "keyword.operator"),
    (Role::Warning, "invalid.deprecated"),
    (Role::Error, "invalid, invalid.illegal"),
];

pub struct Grammars {
    set: SyntaxSet,
    roles: Vec<(Role, ScopeSelectors)>,
}

impl Grammars {
    /// Builds the set from what is compiled into the binary. Blocking and
    /// heavy: call it on a worker.
    pub fn load() -> Result<Grammars, SyntaxError> {
        let mut builder = two_face::syntax::extra_no_newlines().into_builder();
        for (name, source) in OWN {
            let definition = SyntaxDefinition::load_from_str(source, false, None).map_err(|e| {
                SyntaxError::Grammar {
                    name,
                    message: e.to_string(),
                }
            })?;
            builder.add(definition);
        }
        let mut roles = Vec::with_capacity(ROLES.len());
        for (role, selectors) in ROLES {
            let parsed = ScopeSelectors::from_str(selectors).map_err(|e| SyntaxError::Grammar {
                name: "roles",
                message: format!("{e:?}"),
            })?;
            roles.push((role, parsed));
        }
        Ok(Grammars {
            set: builder.build(),
            roles,
        })
    }

    /// The grammar for a file name (whole name, then extension), else for its
    /// first line (a shebang, a prolog); `None` is plain text.
    pub fn pick(&self, file_name: &str, first_line: &str) -> Option<GrammarId> {
        let by_name = |key: &str| {
            if key.is_empty() {
                None
            } else {
                self.set.find_syntax_by_extension(key)
            }
        };
        let found = by_name(file_name)
            .or_else(|| {
                file_name
                    .rsplit_once('.')
                    .and_then(|(_, extension)| by_name(extension))
            })
            .or_else(|| self.set.find_syntax_by_first_line(first_line))?;
        self.set
            .syntaxes()
            .iter()
            .position(|s| std::ptr::eq(s, found))
            .map(GrammarId)
    }

    pub(crate) fn set(&self) -> &SyntaxSet {
        &self.set
    }

    pub(crate) fn syntax(&self, id: GrammarId) -> Option<&SyntaxReference> {
        self.set.syntaxes().get(id.0)
    }

    pub(crate) fn role_of(&self, scopes: &[Scope]) -> Option<Role> {
        let mut best: Option<(Role, f64)> = None;
        for (role, selectors) in &self.roles {
            if let Some(power) = selectors.does_match(scopes) {
                if best.is_none_or(|(_, held)| power.0 >= held) {
                    best = Some((*role, power.0));
                }
            }
        }
        best.map(|(role, _)| role)
    }
}
