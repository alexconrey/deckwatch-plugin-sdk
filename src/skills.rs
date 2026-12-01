//! The rules for [`PluginSkill`]s, and the checks behind
//! [`PluginSkill::validate`],
//! [`PluginMetadata::validate_skills`](crate::PluginMetadata::validate_skills)
//! and [`validate`].
//!
//! A skill follows the [Agent Skills specification](https://agentskills.io/specification),
//! plus rules that let a host serve the skills of many plugins side by side.
//! Each rule has a [`SkillError`] variant:
//!
//! | Rule | Error |
//! |---|---|
//! | The plugin's name can itself start a skill name: [`is_valid_name`], and at most 62 characters | [`InvalidPluginName`](SkillError::InvalidPluginName) |
//! | The skill's name is valid: [`is_valid_name`] | [`InvalidName`](SkillError::InvalidName) |
//! | The skill's name starts with the plugin's name and `-` | [`MissingPrefix`](SkillError::MissingPrefix) |
//! | No two of a plugin's skills have the same name | [`DuplicateName`](SkillError::DuplicateName) |
//! | At most [`MAX_FILES`] files | [`TooManyFiles`](SkillError::TooManyFiles) |
//! | Each path is relative and stays inside the skill | [`InvalidPath`](SkillError::InvalidPath) |
//! | No two paths are the same file, or a file and a directory, ignoring ASCII case | [`PathConflict`](SkillError::PathConflict) |
//! | Every file is text | [`NotText`](SkillError::NotText) |
//! | At most [`MAX_FILE_BYTES`] per file | [`FileTooLarge`](SkillError::FileTooLarge) |
//! | At most [`MAX_SKILL_BYTES`] per skill | [`SkillTooLarge`](SkillError::SkillTooLarge) |
//! | At most [`MAX_PLUGIN_BYTES`] for all of a plugin's skills | [`PluginTooLarge`](SkillError::PluginTooLarge) |
//! | A [`SKILL_MD`] file at the skill's root | [`MissingSkillMd`](SkillError::MissingSkillMd) |
//! | `SKILL.md` starts with frontmatter this check can read | [`InvalidFrontmatter`](SkillError::InvalidFrontmatter) |
//! | The frontmatter has `name` and `description` | [`MissingField`](SkillError::MissingField) |
//! | `name`, `description` and `compatibility` aren't blank | [`EmptyField`](SkillError::EmptyField) |
//! | The frontmatter's `name` is the skill's name | [`NameMismatch`](SkillError::NameMismatch) |
//! | `description` is at most [`MAX_DESCRIPTION_CHARS`] characters, `compatibility` at most [`MAX_COMPATIBILITY_CHARS`] | [`FieldTooLong`](SkillError::FieldTooLong) |
//!
//! # The frontmatter check isn't a YAML parser
//!
//! The SDK depends on `serde` and `serde_json` only, so it reads `SKILL.md`'s
//! frontmatter (the lines between the first two `---` lines) with a small
//! parser of its own. It reads the top-level `name`, `description` and
//! `compatibility` values, written as plain, single-quoted, double-quoted or
//! block (`|`, `>`) scalars, and rejects anchors, aliases, tags, lists and
//! mappings there. Other keys' values are skipped, not checked. So a
//! frontmatter that passes here can still be invalid YAML: the host that
//! serves the skill parses the whole frontmatter and has the final say.
//! Keep the frontmatter simple and these checks agree with it.
//!
//! `SKILL.md` must start with `---`; a UTF-8 byte-order mark before it fails
//! the check.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::PluginSkill;

/// The file every skill has at its root.
pub const SKILL_MD: &str = "SKILL.md";

/// Most characters in a skill name (the Agent Skills specification).
pub const MAX_NAME_CHARS: usize = 64;

/// Most characters in the frontmatter's `description` (the specification).
pub const MAX_DESCRIPTION_CHARS: usize = 1024;

/// Most characters in the frontmatter's `compatibility`, when it's there (the
/// specification).
pub const MAX_COMPATIBILITY_CHARS: usize = 500;

/// Most files in one skill (the MCP Skills extension's limit).
pub const MAX_FILES: usize = 512;

/// Most bytes in one file: 100 KB, a common MCP client limit for a skill's
/// text files.
pub const MAX_FILE_BYTES: usize = 100_000;

/// Most bytes in one skill's files together: 400 KB, a common MCP client
/// limit per skill.
pub const MAX_SKILL_BYTES: usize = 400_000;

/// Most bytes in all of one plugin's skill files together: 1 MB. `metadata()`
/// returns every skill inline, and a host calls it each time it loads the
/// plugin.
pub const MAX_PLUGIN_BYTES: usize = 1_000_000;

/// Most bytes in a file's path.
pub const MAX_PATH_BYTES: usize = 255;

/// Whether `name` is a valid Agent Skills name: 1 to [`MAX_NAME_CHARS`]
/// characters, each `a`–`z`, `0`–`9` or `-`, with no hyphen at either end and
/// no two hyphens in a row.
///
/// ```
/// use deckwatch_plugin_sdk::skills::is_valid_name;
///
/// assert!(is_valid_name("aws-provision-rds"));
/// assert!(!is_valid_name("AWS-provision"));
/// assert!(!is_valid_name("aws--rds"));
/// assert!(!is_valid_name("aws-"));
/// ```
pub fn is_valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_NAME_CHARS
        && name
            .bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-'))
        && !name.starts_with('-')
        && !name.ends_with('-')
        && !name.contains("--")
}

/// Checks a plugin's skills: each one as [`PluginSkill::validate`] does, and
/// the rules about its skills together: no two have the same name
/// ([`SkillError::DuplicateName`]), and their files total at most
/// [`MAX_PLUGIN_BYTES`] ([`SkillError::PluginTooLarge`]).
///
/// `plugin_name` is the plugin's
/// [`PluginMetadata::name`](crate::PluginMetadata::name). An empty list is
/// always valid, whatever the name. Returns every problem found, in the order
/// of `skills`.
/// [`PluginMetadata::validate_skills`](crate::PluginMetadata::validate_skills)
/// calls this with the metadata's own name and skills.
pub fn validate(plugin_name: &str, skills: &[PluginSkill]) -> Result<(), Vec<SkillError>> {
    if skills.is_empty() {
        return Ok(());
    }
    let mut errors = Vec::new();
    let plugin = check_plugin_name(plugin_name, &mut errors);
    let mut names = BTreeSet::new();
    let mut bytes = 0;
    for skill in skills {
        check_skill_as(plugin, skill, &mut errors);
        if is_valid_name(&skill.name) && !names.insert(skill.name.as_str()) {
            errors.push(SkillError::DuplicateName {
                skill: skill.name.clone(),
            });
        }
        bytes += skill.files.iter().map(|f| f.content.len()).sum::<usize>();
    }
    if bytes > MAX_PLUGIN_BYTES {
        errors.push(SkillError::PluginTooLarge {
            plugin: plugin_name.to_string(),
            bytes,
        });
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// Why a skill breaks the rules. Returned by [`PluginSkill::validate`],
/// [`PluginMetadata::validate_skills`](crate::PluginMetadata::validate_skills)
/// and [`validate`].
///
/// `skill` is the skill's `name` as given, `plugin` the plugin name it was
/// checked against, and `path` a [`SkillFile::path`](crate::SkillFile::path).
/// `Display` quotes them the way `{:?}` does, so control characters in a name
/// or path can't break a log line.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum SkillError {
    /// The plugin's name can't start a skill name. It must itself be a valid
    /// skill name ([`is_valid_name`]) of at most 62 characters, leaving room
    /// for `-` and at least one more character.
    InvalidPluginName {
        /// The plugin name.
        plugin: String,
    },
    /// The skill's name isn't valid ([`is_valid_name`]).
    InvalidName {
        /// The skill's name.
        skill: String,
    },
    /// The skill's name doesn't start with the plugin's name followed by `-`.
    MissingPrefix {
        /// The skill's name.
        skill: String,
        /// The plugin name.
        plugin: String,
    },
    /// An earlier skill of the same plugin has this name. Reported by
    /// [`validate`] only.
    DuplicateName {
        /// The skill's name.
        skill: String,
    },
    /// The skill has more than [`MAX_FILES`] files. Its files aren't checked
    /// any further.
    TooManyFiles {
        /// The skill's name.
        skill: String,
        /// How many files it has.
        count: usize,
    },
    /// A path isn't a relative path inside the skill. Paths separate
    /// directories with `/`, and each part is one or more ASCII letters,
    /// digits, `.`, `_` and `-` that doesn't start with `.` (so no `..`, and
    /// no hidden files). A path has at most [`MAX_PATH_BYTES`] bytes.
    InvalidPath {
        /// The skill's name.
        skill: String,
        /// The path.
        path: String,
        /// What's wrong with it, e.g. `"is absolute"`.
        reason: &'static str,
    },
    /// Two paths would clash on disk: they're the same apart from ASCII case,
    /// or one is a file where the other needs a directory (`references` and
    /// `references/aws.md`).
    PathConflict {
        /// The skill's name.
        skill: String,
        /// The later path.
        path: String,
        /// The earlier path it clashes with.
        other: String,
    },
    /// A file contains a control character other than tab, line feed and
    /// carriage return, which usually means it isn't text.
    NotText {
        /// The skill's name.
        skill: String,
        /// The file's path.
        path: String,
        /// The line of the first such character, counting from 1.
        line: usize,
        /// The character.
        character: char,
    },
    /// A file has more than [`MAX_FILE_BYTES`] bytes.
    FileTooLarge {
        /// The skill's name.
        skill: String,
        /// The file's path.
        path: String,
        /// Its size in bytes.
        bytes: usize,
    },
    /// The skill's files have more than [`MAX_SKILL_BYTES`] bytes together.
    SkillTooLarge {
        /// The skill's name.
        skill: String,
        /// Their total size in bytes.
        bytes: usize,
    },
    /// The plugin's skill files have more than [`MAX_PLUGIN_BYTES`] bytes
    /// together. Reported by [`validate`] only.
    PluginTooLarge {
        /// The plugin name.
        plugin: String,
        /// Their total size in bytes.
        bytes: usize,
    },
    /// The skill has no file whose path is exactly [`SKILL_MD`].
    MissingSkillMd {
        /// The skill's name.
        skill: String,
    },
    /// `SKILL.md` doesn't start with frontmatter this check can read: a `---`
    /// line, then `key: value` lines, then another `---` line. See
    /// [the module docs](self#the-frontmatter-check-isnt-a-yaml-parser).
    InvalidFrontmatter {
        /// The skill's name.
        skill: String,
        /// The line of `SKILL.md` where reading failed, counting from 1.
        line: usize,
        /// Why, e.g. `"a key appears twice"`.
        reason: &'static str,
    },
    /// The frontmatter has no `name` or no `description`.
    MissingField {
        /// The skill's name.
        skill: String,
        /// `"name"` or `"description"`.
        field: &'static str,
    },
    /// `name`, `description` or `compatibility` is empty, null or only
    /// whitespace.
    EmptyField {
        /// The skill's name.
        skill: String,
        /// `"name"`, `"description"` or `"compatibility"`.
        field: &'static str,
    },
    /// The frontmatter's `name` isn't the skill's name.
    NameMismatch {
        /// The skill's name.
        skill: String,
        /// The frontmatter's `name`.
        frontmatter_name: String,
    },
    /// `description` has more than [`MAX_DESCRIPTION_CHARS`] characters, or
    /// `compatibility` more than [`MAX_COMPATIBILITY_CHARS`].
    FieldTooLong {
        /// The skill's name.
        skill: String,
        /// `"description"` or `"compatibility"`.
        field: &'static str,
        /// Its length in characters (Unicode scalar values).
        chars: usize,
        /// The field's limit.
        max: usize,
    },
}

impl fmt::Display for SkillError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPluginName { plugin } => write!(
                f,
                "plugin name {plugin:?} can't start a skill name: it must be 1 to {} \
                 lowercase letters, digits and single hyphens, with no hyphen at either end",
                MAX_NAME_CHARS - 2
            ),
            Self::InvalidName { skill } => write!(
                f,
                "skill name {skill:?} is invalid: it must be 1 to {MAX_NAME_CHARS} \
                 lowercase letters, digits and single hyphens, with no hyphen at either end"
            ),
            Self::MissingPrefix { skill, plugin } => write!(
                f,
                "skill {skill:?}: the name must start with {:?}, the plugin's name and `-`",
                format!("{plugin}-")
            ),
            Self::DuplicateName { skill } => {
                write!(f, "skill {skill:?}: another skill has the same name")
            }
            Self::TooManyFiles { skill, count } => write!(
                f,
                "skill {skill:?}: {count} files, more than the {MAX_FILES} allowed"
            ),
            Self::InvalidPath {
                skill,
                path,
                reason,
            } => write!(f, "skill {skill:?}: path {path:?} {reason}"),
            Self::PathConflict { skill, path, other } => {
                write!(f, "skill {skill:?}: path {path:?} clashes with {other:?}")
            }
            Self::NotText {
                skill,
                path,
                line,
                character,
            } => write!(
                f,
                "skill {skill:?}: {path:?} isn't text: line {line} has the control character U+{:04X}",
                u32::from(*character)
            ),
            Self::FileTooLarge { skill, path, bytes } => write!(
                f,
                "skill {skill:?}: {path:?} is {bytes} bytes, more than the {MAX_FILE_BYTES} allowed"
            ),
            Self::SkillTooLarge { skill, bytes } => write!(
                f,
                "skill {skill:?}: its files are {bytes} bytes, more than the {MAX_SKILL_BYTES} allowed"
            ),
            Self::PluginTooLarge { plugin, bytes } => write!(
                f,
                "plugin {plugin:?}: its skills' files are {bytes} bytes, more than the \
                 {MAX_PLUGIN_BYTES} allowed"
            ),
            Self::MissingSkillMd { skill } => write!(
                f,
                "skill {skill:?}: it has no {SKILL_MD} (the path is case-sensitive)"
            ),
            Self::InvalidFrontmatter {
                skill,
                line,
                reason,
            } => write!(f, "skill {skill:?}: {SKILL_MD} line {line}: {reason}"),
            Self::MissingField { skill, field } => write!(
                f,
                "skill {skill:?}: the {SKILL_MD} frontmatter has no `{field}`"
            ),
            Self::EmptyField { skill, field } => write!(
                f,
                "skill {skill:?}: the {SKILL_MD} frontmatter's `{field}` is empty"
            ),
            Self::NameMismatch {
                skill,
                frontmatter_name,
            } => write!(
                f,
                "skill {skill:?}: the {SKILL_MD} frontmatter's `name` is {frontmatter_name:?}"
            ),
            Self::FieldTooLong {
                skill,
                field,
                chars,
                max,
            } => write!(
                f,
                "skill {skill:?}: the {SKILL_MD} frontmatter's `{field}` is {chars} characters, \
                 more than the {max} allowed"
            ),
        }
    }
}

impl std::error::Error for SkillError {}

/// Checks one skill, including the plugin name. Behind
/// [`PluginSkill::validate`].
pub(crate) fn check_skill(plugin_name: &str, skill: &PluginSkill, errors: &mut Vec<SkillError>) {
    let plugin = check_plugin_name(plugin_name, errors);
    check_skill_as(plugin, skill, errors);
}

/// Reports an unusable plugin name, and returns the name if it's usable.
fn check_plugin_name<'a>(plugin_name: &'a str, errors: &mut Vec<SkillError>) -> Option<&'a str> {
    if is_valid_name(plugin_name) && plugin_name.len() <= MAX_NAME_CHARS - 2 {
        Some(plugin_name)
    } else {
        errors.push(SkillError::InvalidPluginName {
            plugin: plugin_name.to_string(),
        });
        None
    }
}

/// Checks one skill. `plugin` is `None` when the plugin name was already
/// reported as unusable; the prefix isn't checked then.
fn check_skill_as(plugin: Option<&str>, skill: &PluginSkill, errors: &mut Vec<SkillError>) {
    let name = || skill.name.clone();
    if !is_valid_name(&skill.name) {
        errors.push(SkillError::InvalidName { skill: name() });
    } else if let Some(plugin) = plugin {
        let prefixed = skill
            .name
            .strip_prefix(plugin)
            .is_some_and(|rest| rest.starts_with('-'));
        if !prefixed {
            errors.push(SkillError::MissingPrefix {
                skill: name(),
                plugin: plugin.to_string(),
            });
        }
    }

    if skill.files.len() > MAX_FILES {
        errors.push(SkillError::TooManyFiles {
            skill: name(),
            count: skill.files.len(),
        });
        return;
    }

    // Valid paths seen so far, lowercased, and the directories they need, each
    // with the first path that needs it.
    let mut files: BTreeMap<String, &str> = BTreeMap::new();
    let mut dirs: BTreeMap<String, &str> = BTreeMap::new();
    let mut bytes = 0;
    for file in &skill.files {
        let path = file.path.as_str();
        bytes += file.content.len();
        if let Some(reason) = path_problem(path) {
            errors.push(SkillError::InvalidPath {
                skill: name(),
                path: path.to_string(),
                reason,
            });
        } else {
            let key = path.to_ascii_lowercase();
            let parents: Vec<&str> = key.match_indices('/').map(|(i, _)| &key[..i]).collect();
            let other = files
                .get(&key)
                .or_else(|| dirs.get(&key))
                .or_else(|| parents.iter().find_map(|dir| files.get(*dir)));
            if let Some(other) = other {
                errors.push(SkillError::PathConflict {
                    skill: name(),
                    path: path.to_string(),
                    other: other.to_string(),
                });
            } else {
                for dir in parents {
                    dirs.entry(dir.to_string()).or_insert(path);
                }
                files.insert(key, path);
            }
        }
        if let Some((line, character)) = control_character(&file.content) {
            errors.push(SkillError::NotText {
                skill: name(),
                path: path.to_string(),
                line,
                character,
            });
        }
        if file.content.len() > MAX_FILE_BYTES {
            errors.push(SkillError::FileTooLarge {
                skill: name(),
                path: path.to_string(),
                bytes: file.content.len(),
            });
        }
    }
    if bytes > MAX_SKILL_BYTES {
        errors.push(SkillError::SkillTooLarge {
            skill: name(),
            bytes,
        });
    }

    match skill.files.iter().find(|f| f.path == SKILL_MD) {
        Some(file) => check_frontmatter(skill, &file.content, errors),
        None => errors.push(SkillError::MissingSkillMd { skill: name() }),
    }
}

/// What's wrong with a file path, if anything. See [`SkillError::InvalidPath`].
fn path_problem(path: &str) -> Option<&'static str> {
    if path.is_empty() {
        return Some("is empty");
    }
    if path.len() > MAX_PATH_BYTES {
        return Some("is longer than 255 bytes");
    }
    if path.starts_with('/') {
        return Some("is absolute");
    }
    if path.contains('\\') {
        return Some("contains `\\`: separate directories with `/`");
    }
    for part in path.split('/') {
        if part.is_empty() {
            return Some("has an empty part (`//`, or a `/` at the end)");
        }
        if part == "." || part == ".." {
            return Some("has a `.` or `..` part");
        }
        if part.starts_with('.') {
            return Some("has a part that starts with `.`");
        }
        if !part
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        {
            return Some("has a character other than ASCII letters, digits, `.`, `_`, `-` and `/`");
        }
    }
    None
}

/// The line (counting from 1) and character of the first control character
/// other than tab, line feed and carriage return.
fn control_character(content: &str) -> Option<(usize, char)> {
    let mut line = 1;
    for c in content.chars() {
        match c {
            '\n' => line += 1,
            '\t' | '\r' => {}
            c if c.is_control() => return Some((line, c)),
            _ => {}
        }
    }
    None
}

/// Checks `SKILL.md`'s frontmatter.
fn check_frontmatter(skill: &PluginSkill, content: &str, errors: &mut Vec<SkillError>) {
    let name = || skill.name.clone();
    let fields = match frontmatter::parse(content) {
        Ok(fields) => fields,
        Err((line, reason)) => {
            errors.push(SkillError::InvalidFrontmatter {
                skill: name(),
                line,
                reason,
            });
            return;
        }
    };
    let checks = [
        ("name", fields.name, true, None),
        (
            "description",
            fields.description,
            true,
            Some(MAX_DESCRIPTION_CHARS),
        ),
        (
            "compatibility",
            fields.compatibility,
            false,
            Some(MAX_COMPATIBILITY_CHARS),
        ),
    ];
    for (field, value, required, max) in checks {
        let Some(value) = value else {
            if required {
                errors.push(SkillError::MissingField {
                    skill: name(),
                    field,
                });
            }
            continue;
        };
        if value.trim().is_empty() {
            errors.push(SkillError::EmptyField {
                skill: name(),
                field,
            });
        } else if field == "name" && value != skill.name {
            errors.push(SkillError::NameMismatch {
                skill: name(),
                frontmatter_name: value,
            });
        } else if let Some(max) = max {
            let chars = value.chars().count();
            if chars > max {
                errors.push(SkillError::FieldTooLong {
                    skill: name(),
                    field,
                    chars,
                    max,
                });
            }
        }
    }
}

/// A deliberately small reader for `SKILL.md`'s frontmatter; see
/// [the module docs](super#the-frontmatter-check-isnt-a-yaml-parser).
mod frontmatter {
    use std::collections::BTreeSet;
    use std::str::CharIndices;

    /// The top-level values the check reads: `None` when the key isn't there.
    /// A null value (nothing, `~` or `null`) reads as empty.
    #[derive(Debug, Default, PartialEq, Eq)]
    pub(super) struct Fields {
        pub name: Option<String>,
        pub description: Option<String>,
        pub compatibility: Option<String>,
    }

    /// Where reading failed: the line of `SKILL.md`, counting from 1, and why.
    pub(super) type Problem = (usize, &'static str);

    const BLANKS: [char; 2] = [' ', '\t'];

    /// Reads the frontmatter at the start of `content`.
    pub(super) fn parse(content: &str) -> Result<Fields, Problem> {
        let mut lines = content
            .split('\n')
            .map(|line| line.strip_suffix('\r').unwrap_or(line))
            .enumerate()
            .map(|(i, line)| (i + 1, line));
        if !lines.next().is_some_and(|(_, line)| is_marker(line)) {
            return Err((1, "SKILL.md must start with a `---` line"));
        }
        let mut block = Vec::new();
        for (n, line) in lines {
            if is_marker(line) {
                return Reader {
                    lines: block,
                    next: 0,
                }
                .mapping();
            }
            block.push((n, line));
        }
        Err((1, "the frontmatter has no closing `---` line"))
    }

    fn is_marker(line: &str) -> bool {
        line.strip_prefix("---")
            .is_some_and(|rest| rest.trim_matches(BLANKS).is_empty())
    }

    fn is_blank_or_comment(line: &str) -> bool {
        let text = line.trim_start_matches(BLANKS);
        text.is_empty() || text.starts_with('#')
    }

    /// Whether a value starting with `text` is a list item (`- `).
    fn is_list_item(text: &str) -> bool {
        text.strip_prefix('-')
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(BLANKS))
    }

    /// Whether `text` starts with a YAML indicator, so it can't start a plain
    /// scalar or a plain key.
    fn starts_with_indicator(text: &str) -> bool {
        let mut chars = text.chars();
        match chars.next() {
            Some('-' | '?' | ':') => matches!(chars.next(), None | Some(' ' | '\t')),
            Some(
                ',' | '[' | ']' | '{' | '}' | '#' | '&' | '*' | '!' | '|' | '>' | '\'' | '"' | '%'
                | '@' | '`',
            ) => true,
            _ => false,
        }
    }

    /// Splits a `key: value` line into the key and the text after the colon.
    fn split_key(line: &str) -> Option<(&str, &str)> {
        if starts_with_indicator(line) {
            return None;
        }
        let mut from = 0;
        while let Some(i) = line[from..].find(':').map(|i| i + from) {
            let rest = &line[i + 1..];
            if rest.is_empty() || rest.starts_with(BLANKS) {
                let key = line[..i].trim_end_matches(BLANKS);
                let commented = key.contains(" #") || key.contains("\t#");
                return (!key.is_empty() && !commented).then_some((key, rest));
            }
            from = i + 1;
        }
        None
    }

    /// After a closing quote or a block scalar's header, the rest of the line
    /// may only be a comment.
    fn only_comment(rest: &str) -> bool {
        let text = rest.trim_start_matches(BLANKS);
        text.is_empty() || (text.len() < rest.len() && text.starts_with('#'))
    }

    /// One line of a plain scalar: its text without a trailing comment, and
    /// whether a comment ended the scalar.
    fn plain_line(n: usize, text: &str) -> Result<(&str, bool), Problem> {
        let comment = text
            .char_indices()
            .find(|&(i, c)| c == '#' && text[..i].ends_with(BLANKS))
            .map(|(i, _)| i);
        let text = text[..comment.unwrap_or(text.len())].trim_end_matches(BLANKS);
        if text.contains(": ") || text.contains(":\t") || text.ends_with(':') {
            return Err((
                n,
                "a plain value can't contain `: ` or end with `:`; quote the value",
            ));
        }
        Ok((text, comment.is_some()))
    }

    /// Joins a multi-line plain scalar's lines, each with the number of blank
    /// lines before it, as YAML folds them: a line break becomes a space, and
    /// each blank line between two lines becomes a line feed.
    fn fold(lines: &[(usize, &str)]) -> String {
        let mut out = String::new();
        for &(blank, line) in lines {
            if !out.is_empty() {
                if blank == 0 {
                    out.push(' ');
                } else {
                    out.push_str(&"\n".repeat(blank));
                }
            }
            out.push_str(line);
        }
        out
    }

    /// Joins a folded (`>`) block scalar's lines, without their indentation:
    /// a line break between two text lines becomes a space, unless blank
    /// lines separate them; lines that start with whitespace keep their line
    /// breaks.
    fn fold_block(lines: &[&str]) -> String {
        let mut out = String::new();
        let mut started = false;
        let mut previous_text = false;
        let mut blank = 0;
        for line in lines {
            if line.is_empty() {
                blank += 1;
                continue;
            }
            let text = !line.starts_with(BLANKS);
            if !started {
                out.push_str(&"\n".repeat(blank));
            } else if previous_text && text {
                if blank == 0 {
                    out.push(' ');
                } else {
                    out.push_str(&"\n".repeat(blank));
                }
            } else {
                out.push_str(&"\n".repeat(blank + 1));
            }
            out.push_str(line);
            started = true;
            previous_text = text;
            blank = 0;
        }
        out
    }

    /// The character a double-quoted string's escape `\<e>` stands for,
    /// reading the hex digits `x`, `u` and `U` need from `rest`.
    fn unescape(e: char, rest: &mut CharIndices<'_>) -> Option<char> {
        let mut hex = |digits: usize| {
            let mut code = 0;
            for _ in 0..digits {
                code = code * 16 + rest.next()?.1.to_digit(16)?;
            }
            char::from_u32(code)
        };
        Some(match e {
            '0' => '\0',
            'a' => '\u{7}',
            'b' => '\u{8}',
            't' | '\t' => '\t',
            'n' => '\n',
            'v' => '\u{b}',
            'f' => '\u{c}',
            'r' => '\r',
            'e' => '\u{1b}',
            ' ' => ' ',
            '"' => '"',
            '/' => '/',
            '\\' => '\\',
            'N' => '\u{85}',
            '_' => '\u{a0}',
            'L' => '\u{2028}',
            'P' => '\u{2029}',
            'x' => return hex(2),
            'u' => return hex(4),
            'U' => return hex(8),
            _ => return None,
        })
    }

    /// The frontmatter's lines (numbered, without line endings) and a cursor.
    struct Reader<'a> {
        lines: Vec<(usize, &'a str)>,
        next: usize,
    }

    impl<'a> Reader<'a> {
        fn peek(&self) -> Option<(usize, &'a str)> {
            self.lines.get(self.next).copied()
        }

        /// The top-level mapping: a `key: value` line at the left margin for
        /// each key, with any continuation lines indented under it.
        fn mapping(mut self) -> Result<Fields, Problem> {
            let mut fields = Fields::default();
            let mut keys = BTreeSet::new();
            while let Some((n, line)) = self.peek() {
                self.next += 1;
                if is_blank_or_comment(line) {
                    continue;
                }
                if line.starts_with('\t') {
                    return Err((n, "a tab indents this line; YAML indents with spaces"));
                }
                if line.starts_with(' ') {
                    return Err((n, "unexpected indentation"));
                }
                let (key, rest) = split_key(line).ok_or((n, "expected a `key: value` line"))?;
                if !keys.insert(key) {
                    return Err((n, "a key appears twice"));
                }
                let field = match key {
                    "name" => &mut fields.name,
                    "description" => &mut fields.description,
                    "compatibility" => &mut fields.compatibility,
                    _ => {
                        self.skip(n, rest)?;
                        continue;
                    }
                };
                *field = Some(self.scalar(n, rest)?);
            }
            Ok(fields)
        }

        /// Skips the value of a key the check doesn't read: a quoted string,
        /// or everything indented under the key.
        fn skip(&mut self, n: usize, rest: &'a str) -> Result<(), Problem> {
            let text = rest.trim_start_matches(BLANKS);
            if text.starts_with(['\'', '"']) {
                self.quoted(n, text)?;
                return Ok(());
            }
            while let Some((_, line)) = self.peek() {
                if !(line.starts_with(BLANKS) || is_blank_or_comment(line)) {
                    break;
                }
                self.next += 1;
            }
            Ok(())
        }

        /// The value of a key the check reads. `rest` is the text after the
        /// key's colon on line `n`.
        fn scalar(&mut self, n: usize, rest: &'a str) -> Result<String, Problem> {
            let text = rest.trim_start_matches(BLANKS);
            if !text.is_empty() && !text.starts_with('#') {
                return self.value(n, text);
            }
            // Nothing on the key's line: the value is on the next indented
            // line, or it's null.
            let mut ahead = self.next;
            while let Some(&(m, line)) = self.lines.get(ahead) {
                let text = line.trim_start_matches(' ');
                if is_blank_or_comment(line) && (text.is_empty() || text.len() < line.len()) {
                    ahead += 1;
                    continue;
                }
                if text.len() == line.len() || text.starts_with('\t') {
                    break;
                }
                self.next = ahead + 1;
                if text.starts_with(['|', '>']) {
                    return Err((m, "put a block scalar's `|` or `>` on the key's line"));
                }
                return self.value(m, text);
            }
            Ok(String::new())
        }

        /// A value that starts with `text` on line `n`.
        fn value(&mut self, n: usize, text: &'a str) -> Result<String, Problem> {
            match text.chars().next() {
                Some('\'' | '"') => self.quoted(n, text),
                Some('|' | '>') => self.block(n, text),
                Some('[' | '{') => Err((n, "expected text, not a list or a mapping")),
                Some('&' | '*' | '!') => {
                    Err((n, "anchors, aliases and tags aren't supported here"))
                }
                _ if is_list_item(text) => Err((n, "expected text, not a list or a mapping")),
                _ if starts_with_indicator(text) => Err((
                    n,
                    "a plain value can't start with this character; quote the value",
                )),
                _ => self.plain(n, text),
            }
        }

        /// A plain scalar: `text` on line `n`, then any more-indented lines.
        fn plain(&mut self, n: usize, text: &'a str) -> Result<String, Problem> {
            let (first, mut ended) = plain_line(n, text)?;
            let mut lines = vec![(0, first)];
            let mut blank = 0;
            while !ended {
                let Some((m, line)) = self.peek() else { break };
                let text = line.trim_matches(BLANKS);
                if text.is_empty() {
                    blank += 1;
                    self.next += 1;
                    continue;
                }
                if !line.starts_with(' ') || text.starts_with('#') {
                    break;
                }
                self.next += 1;
                let (text, comment) = plain_line(m, text)?;
                lines.push((blank, text));
                blank = 0;
                ended = comment;
            }
            let value = fold(&lines);
            Ok(match value.as_str() {
                "~" | "null" | "Null" | "NULL" => String::new(),
                _ => value,
            })
        }

        /// A single- or double-quoted scalar that starts with `text` on line
        /// `n`, folded as YAML folds quoted scalars that span lines.
        fn quoted(&mut self, n: usize, text: &'a str) -> Result<String, Problem> {
            let double = text.starts_with('"');
            let mut out = String::new();
            // `out`'s length up to its last character that a line break
            // keeps: the break drops unescaped whitespace before it.
            let mut kept = 0;
            let mut line = &text[1..];
            let mut at = n;
            loop {
                let mut chars = line.char_indices();
                let mut escaped_break = false;
                while let Some((i, c)) = chars.next() {
                    match c {
                        '\'' if !double => {
                            if line[i + 1..].starts_with('\'') {
                                chars.next();
                                out.push('\'');
                                kept = out.len();
                            } else if only_comment(&line[i + 1..]) {
                                return Ok(out);
                            } else {
                                return Err((at, "unexpected text after a quoted value"));
                            }
                        }
                        '"' if double => {
                            return if only_comment(&line[i + 1..]) {
                                Ok(out)
                            } else {
                                Err((at, "unexpected text after a quoted value"))
                            };
                        }
                        '\\' if double => match chars.next() {
                            None => escaped_break = true,
                            Some((_, e)) => {
                                let c = unescape(e, &mut chars)
                                    .ok_or((at, "invalid escape in a double-quoted value"))?;
                                out.push(c);
                                kept = out.len();
                            }
                        },
                        ' ' | '\t' => out.push(c),
                        _ => {
                            out.push(c);
                            kept = out.len();
                        }
                    }
                }
                // The value continues on the next line that isn't blank.
                if !escaped_break {
                    out.truncate(kept);
                }
                let mut blank = 0;
                loop {
                    let Some((m, next)) = self.peek() else {
                        return Err((n, "a quoted value isn't closed"));
                    };
                    self.next += 1;
                    at = m;
                    line = next.trim_start_matches(BLANKS);
                    if !line.is_empty() {
                        break;
                    }
                    blank += 1;
                }
                if blank > 0 {
                    out.push_str(&"\n".repeat(blank));
                } else if !escaped_break {
                    out.push(' ');
                }
                kept = out.len();
            }
        }

        /// A literal (`|`) or folded (`>`) block scalar: the header `text` on
        /// line `n`, then the more-indented lines after it.
        fn block(&mut self, n: usize, text: &str) -> Result<String, Problem> {
            let literal = text.starts_with('|');
            let mut chomp = None;
            let mut indent = None;
            let mut header = &text[1..];
            for _ in 0..2 {
                match header.chars().next() {
                    Some(c @ ('-' | '+')) if chomp.is_none() => chomp = Some(c),
                    Some(c @ '1'..='9') if indent.is_none() => indent = c.to_digit(10),
                    _ => break,
                }
                header = &header[1..];
            }
            if !only_comment(header) {
                return Err((n, "invalid block scalar header"));
            }
            let mut indent = indent.map(|i| i as usize);
            let mut lines = Vec::new();
            while let Some((_, line)) = self.peek() {
                let spaces = line.len() - line.trim_start_matches(' ').len();
                let blank = line.trim_matches(BLANKS).is_empty();
                let width = match indent {
                    Some(width) => width,
                    None if blank => {
                        lines.push("");
                        self.next += 1;
                        continue;
                    }
                    None if spaces == 0 => break,
                    None => *indent.insert(spaces),
                };
                if spaces >= width {
                    lines.push(&line[width..]);
                } else if blank {
                    lines.push("");
                } else {
                    break;
                }
                self.next += 1;
            }
            let end = lines
                .iter()
                .rposition(|line| !line.is_empty())
                .map_or(0, |i| i + 1);
            let mut out = if literal {
                lines[..end].join("\n")
            } else {
                fold_block(&lines[..end])
            };
            if end > 0 && chomp != Some('-') {
                out.push('\n');
            }
            if chomp == Some('+') {
                out.push_str(&"\n".repeat(lines.len() - end));
            }
            Ok(out)
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn read(frontmatter: &str) -> Result<Fields, Problem> {
            parse(&format!("---\n{frontmatter}---\n# Body\n"))
        }

        fn description(frontmatter: &str) -> String {
            read(frontmatter)
                .unwrap_or_else(|e| panic!("{frontmatter:?}: {e:?}"))
                .description
                .unwrap()
        }

        #[test]
        fn reads_the_three_fields_and_skips_the_rest() {
            let fields = read(
                "name: aws-provision-rds\n\
                 description: Provision an RDS database. # a comment\n\
                 license: Apache-2.0\n\
                 metadata:\n  author: example-org\n  name: not-this-one\n  version: \"1.0\"\n\
                 # a comment\n\
                 allowed-tools: Bash(aws:*) Read\n\
                 compatibility: Needs network access\n",
            )
            .unwrap();
            assert_eq!(
                fields,
                Fields {
                    name: Some("aws-provision-rds".into()),
                    description: Some("Provision an RDS database.".into()),
                    compatibility: Some("Needs network access".into()),
                }
            );
            assert_eq!(read("license: MIT\n").unwrap(), Fields::default());
        }

        #[test]
        fn plain_values_fold_across_indented_lines() {
            assert_eq!(
                description("description: Provision a database\n  for an application.\n\n  Use when asked.\n"),
                "Provision a database for an application.\nUse when asked."
            );
            assert_eq!(
                description("description:\n  On the next line,\n  folded.\nname: x\n"),
                "On the next line, folded."
            );
            assert_eq!(
                description("description: C# and URLs like http://x.io/a#b\n"),
                "C# and URLs like http://x.io/a#b"
            );
            for null in [
                "description:\n",
                "description: ~\n",
                "description: null # c\n",
            ] {
                assert_eq!(description(null), "", "{null:?}");
            }
        }

        #[test]
        fn quoted_values_unescape_and_fold() {
            assert_eq!(
                description("description: 'It''s: quoted'\n"),
                "It's: quoted"
            );
            assert_eq!(
                description("description: \"Tab\\there, \\\"quotes\\\", \\u00e9 \\x41\" # c\n"),
                "Tab\there, \"quotes\", é A"
            );
            assert_eq!(
                description("description: 'one\n  two  \n\n  three'\n"),
                "one two\nthree"
            );
            assert_eq!(
                description("description: \"joined\\\n   up\"\n"),
                "joinedup"
            );
            assert_eq!(
                description("description: \"kept \\ \n  space\"\n"),
                "kept   space"
            );
            assert_eq!(
                read("license: \"spans\nlines\"\ndescription: d\n")
                    .unwrap()
                    .description
                    .as_deref(),
                Some("d")
            );
        }

        #[test]
        fn block_values_follow_indentation_and_chomping() {
            let text = "  First line\n  second line\n\n    indented\n  last\n\n";
            assert_eq!(
                description(&format!("description: |\n{text}name: x\n")),
                "First line\nsecond line\n\n  indented\nlast\n"
            );
            assert_eq!(
                description(&format!("description: >\n{text}name: x\n")),
                "First line second line\n\n  indented\nlast\n"
            );
            assert_eq!(
                description(&format!("description: >-\n{text}")),
                "First line second line\n\n  indented\nlast"
            );
            assert_eq!(
                description(&format!("description: |+ # keep\n{text}")),
                "First line\nsecond line\n\n  indented\nlast\n\n"
            );
            assert_eq!(
                description("description: |2\n    two more\n"),
                "  two more\n"
            );
            assert_eq!(description("description: >\nname: x\n"), "");
        }

        #[test]
        fn crlf_line_endings() {
            let fields = parse("---\r\nname: a-b\r\ndescription: d\r\n---\r\nBody\r\n").unwrap();
            assert_eq!(fields.name.as_deref(), Some("a-b"));
            assert_eq!(fields.description.as_deref(), Some("d"));
        }

        #[test]
        fn rejects_what_it_cant_read() {
            for (frontmatter, line, reason) in [
                ("name: a\nname: b\n", 3, "a key appears twice"),
                ("  name: a\n", 2, "unexpected indentation"),
                (
                    "\tname: a\n",
                    2,
                    "a tab indents this line; YAML indents with spaces",
                ),
                ("just text\n", 2, "expected a `key: value` line"),
                ("- name: a\n", 2, "expected a `key: value` line"),
                (
                    "description: Use when: asked\n",
                    2,
                    "a plain value can't contain `: ` or end with `:`; quote the value",
                ),
                (
                    "description: Use when\n  asked:\n",
                    3,
                    "a plain value can't contain `: ` or end with `:`; quote the value",
                ),
                (
                    "description: [a, b]\n",
                    2,
                    "expected text, not a list or a mapping",
                ),
                (
                    "description:\n  - a\n",
                    3,
                    "expected text, not a list or a mapping",
                ),
                (
                    "description: &d text\n",
                    2,
                    "anchors, aliases and tags aren't supported here",
                ),
                (
                    "description: @at\n",
                    2,
                    "a plain value can't start with this character; quote the value",
                ),
                ("description: 'open\n", 2, "a quoted value isn't closed"),
                (
                    "description: \"bad \\q\"\n",
                    2,
                    "invalid escape in a double-quoted value",
                ),
                (
                    "description: \"a\" b\n",
                    2,
                    "unexpected text after a quoted value",
                ),
                ("description: |x\n  a\n", 2, "invalid block scalar header"),
                (
                    "description:\n  |\n  a\n",
                    3,
                    "put a block scalar's `|` or `>` on the key's line",
                ),
                ("name: \"a\"\n  more\n", 3, "unexpected indentation"),
            ] {
                assert_eq!(read(frontmatter), Err((line, reason)), "{frontmatter:?}");
            }
            assert_eq!(
                parse("# Title\n---\n"),
                Err((1, "SKILL.md must start with a `---` line"))
            );
            assert_eq!(
                parse("\u{feff}---\nname: a\n---\n"),
                Err((1, "SKILL.md must start with a `---` line"))
            );
            assert_eq!(
                parse("---\nname: a\n"),
                Err((1, "the frontmatter has no closing `---` line"))
            );
            assert_eq!(parse(""), Err((1, "SKILL.md must start with a `---` line")));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PluginMetadata, SkillFile};

    const SKILL_MD_TEXT: &str =
        "---\nname: aws-provision-rds\ndescription: Provision an RDS database.\n---\n# Steps\n";

    fn skill() -> PluginSkill {
        PluginSkill::new("aws-provision-rds")
            .with_file(SKILL_MD, SKILL_MD_TEXT)
            .with_file("references/engines.md", "# Engines\n\tpostgres\r\n")
    }

    fn with_skill_md(name: &str, frontmatter: &str) -> PluginSkill {
        PluginSkill::new(name).with_file(SKILL_MD, format!("---\n{frontmatter}---\n"))
    }

    fn errors(plugin: &str, skill: &PluginSkill) -> Vec<SkillError> {
        skill.validate(plugin).err().unwrap_or_default()
    }

    #[test]
    fn a_valid_skill_passes() {
        assert_eq!(skill().validate("aws"), Ok(()));
        assert_eq!(validate("aws", &[skill()]), Ok(()));
        let long = format!("aws-{}", "x".repeat(MAX_NAME_CHARS - 4));
        let s = with_skill_md(&long, &format!("name: {long}\ndescription: d\n"));
        assert_eq!(s.validate("aws"), Ok(()));
    }

    #[test]
    fn names() {
        for bad in [
            "", "AWS-x", "aws_x", "aws-", "-aws", "aws--x", "aws-é", "aws x",
        ] {
            assert!(!is_valid_name(bad), "{bad:?}");
        }
        assert!(!is_valid_name(&"a".repeat(MAX_NAME_CHARS + 1)));
        assert!(is_valid_name("a") && is_valid_name("0-9") && is_valid_name(&"a".repeat(64)));

        let s = with_skill_md("AWS-x", "name: AWS-x\ndescription: d\n");
        assert_eq!(
            errors("aws", &s),
            [SkillError::InvalidName {
                skill: "AWS-x".into()
            }]
        );
        for name in ["aws", "awsx-y", "aw-x", "rds-aws"] {
            let s = with_skill_md(name, &format!("name: {name}\ndescription: d\n"));
            assert_eq!(
                errors("aws", &s),
                [SkillError::MissingPrefix {
                    skill: name.into(),
                    plugin: "aws".into()
                }]
            );
        }
        let s = with_skill_md(
            "nginx-proxy-setup",
            "name: nginx-proxy-setup\ndescription: d\n",
        );
        assert_eq!(s.validate("nginx-proxy"), Ok(()));
    }

    #[test]
    fn plugin_names() {
        for bad in ["", "AWS", "my_plugin", "-aws", "a--b"] {
            assert_eq!(
                errors(bad, &skill()),
                [SkillError::InvalidPluginName { plugin: bad.into() }],
                "{bad:?}"
            );
        }
        let long = "a".repeat(MAX_NAME_CHARS - 1);
        assert_eq!(
            errors(&long, &skill()),
            [SkillError::InvalidPluginName { plugin: long }]
        );
        // Reported once for the list; a plugin without skills is always valid.
        let other = with_skill_md("aws-other", "name: aws-other\ndescription: d\n");
        assert_eq!(
            validate("AWS", &[skill(), other]),
            Err(vec![SkillError::InvalidPluginName {
                plugin: "AWS".into()
            }])
        );
        assert_eq!(validate("", &[]), Ok(()));
    }

    #[test]
    fn duplicate_names_and_the_plugin_total() {
        assert_eq!(
            validate("aws", &[skill(), skill()]),
            Err(vec![SkillError::DuplicateName {
                skill: "aws-provision-rds".into()
            }])
        );
        let big = |name: &str| {
            let mut s = with_skill_md(name, &format!("name: {name}\ndescription: d\n"));
            for i in 0..4 {
                s = s.with_file(format!("references/{i}.md"), "x".repeat(90_000));
            }
            s
        };
        let skills = [big("aws-a"), big("aws-b"), big("aws-c")];
        let bytes: usize = skills
            .iter()
            .flat_map(|s| &s.files)
            .map(|f| f.content.len())
            .sum();
        assert!(bytes > MAX_PLUGIN_BYTES);
        assert_eq!(
            validate("aws", &skills),
            Err(vec![SkillError::PluginTooLarge {
                plugin: "aws".into(),
                bytes
            }])
        );
        let metadata = PluginMetadata {
            name: "aws".into(),
            skills: skills.to_vec(),
            ..Default::default()
        };
        assert_eq!(metadata.validate_skills(), validate("aws", &skills));
    }

    #[test]
    fn paths() {
        for (path, reason) in [
            ("", "is empty"),
            ("/etc/passwd", "is absolute"),
            (
                "references\\aws.md",
                "contains `\\`: separate directories with `/`",
            ),
            (
                "references//aws.md",
                "has an empty part (`//`, or a `/` at the end)",
            ),
            (
                "references/",
                "has an empty part (`//`, or a `/` at the end)",
            ),
            ("../secrets.md", "has a `.` or `..` part"),
            ("references/../../x.md", "has a `.` or `..` part"),
            ("./SKILL2.md", "has a `.` or `..` part"),
            (".hidden", "has a part that starts with `.`"),
            ("references/.env", "has a part that starts with `.`"),
            (
                "C:/x.md",
                "has a character other than ASCII letters, digits, `.`, `_`, `-` and `/`",
            ),
            (
                "my notes.md",
                "has a character other than ASCII letters, digits, `.`, `_`, `-` and `/`",
            ),
            (
                "résumé.md",
                "has a character other than ASCII letters, digits, `.`, `_`, `-` and `/`",
            ),
        ] {
            let s = skill().with_file(path, "x");
            assert_eq!(
                errors("aws", &s),
                [SkillError::InvalidPath {
                    skill: "aws-provision-rds".into(),
                    path: path.into(),
                    reason
                }],
                "{path:?}"
            );
        }
        let long = format!("{}.md", "a".repeat(MAX_PATH_BYTES - 2));
        assert_eq!(
            errors("aws", &skill().with_file(long.clone(), "x")),
            [SkillError::InvalidPath {
                skill: "aws-provision-rds".into(),
                path: long,
                reason: "is longer than 255 bytes"
            }]
        );
        let ok = skill()
            .with_file("scripts/check_quota-v2.sh", "#!/bin/sh\n")
            .with_file("assets/Template.JSON", "{}");
        assert_eq!(ok.validate("aws"), Ok(()));
    }

    #[test]
    fn path_conflicts() {
        let conflict = |path: &str, other: &str| SkillError::PathConflict {
            skill: "aws-provision-rds".into(),
            path: path.into(),
            other: other.into(),
        };
        let s = skill().with_file("references/engines.md", "again");
        assert_eq!(
            errors("aws", &s),
            [conflict("references/engines.md", "references/engines.md")]
        );
        let s = skill().with_file("References/Engines.md", "case");
        assert_eq!(
            errors("aws", &s),
            [conflict("References/Engines.md", "references/engines.md")]
        );
        let s = skill().with_file("references", "a file where a directory is");
        assert_eq!(
            errors("aws", &s),
            [conflict("references", "references/engines.md")]
        );
        let s = skill().with_file("SKILL.md/x.md", "under a file");
        assert_eq!(errors("aws", &s), [conflict("SKILL.md/x.md", "SKILL.md")]);
    }

    #[test]
    fn text_only() {
        for (content, line, character) in [
            ("a\0b", 1, '\0'),
            ("line 1\nline 2 \u{1b}[31m", 2, '\u{1b}'),
            ("\n\n\u{7f}", 3, '\u{7f}'),
            ("a\u{85}", 1, '\u{85}'),
        ] {
            let s = skill().with_file("references/bin.md", content);
            assert_eq!(
                errors("aws", &s),
                [SkillError::NotText {
                    skill: "aws-provision-rds".into(),
                    path: "references/bin.md".into(),
                    line,
                    character
                }]
            );
        }
        let s = skill().with_file(
            "references/ok.md",
            "tab\t, CRLF\r\n, emoji 🦀, BOM \u{feff}",
        );
        assert_eq!(s.validate("aws"), Ok(()));
    }

    #[test]
    fn sizes_and_file_count() {
        let s = skill().with_file("references/max.md", "x".repeat(MAX_FILE_BYTES));
        assert_eq!(s.validate("aws"), Ok(()));
        let s = skill().with_file("references/big.md", "x".repeat(MAX_FILE_BYTES + 1));
        assert_eq!(
            errors("aws", &s),
            [SkillError::FileTooLarge {
                skill: "aws-provision-rds".into(),
                path: "references/big.md".into(),
                bytes: MAX_FILE_BYTES + 1
            }]
        );
        let mut s = skill();
        for i in 0..4 {
            s = s.with_file(format!("references/{i}.md"), "x".repeat(MAX_FILE_BYTES));
        }
        let bytes: usize = s.files.iter().map(|f| f.content.len()).sum();
        assert_eq!(
            errors("aws", &s),
            [SkillError::SkillTooLarge {
                skill: "aws-provision-rds".into(),
                bytes
            }]
        );
        let mut s = skill();
        for i in 0..MAX_FILES {
            s = s.with_file(format!("r/{i}.md"), "\0");
        }
        assert_eq!(
            errors("aws", &s),
            [SkillError::TooManyFiles {
                skill: "aws-provision-rds".into(),
                count: MAX_FILES + 2
            }],
            "the files aren't checked any further"
        );
    }

    #[test]
    fn skill_md_and_frontmatter() {
        let name = "aws-provision-rds";
        let err = |frontmatter: &str| errors("aws", &with_skill_md(name, frontmatter));
        let s = PluginSkill::new(name).with_file("skill.md", SKILL_MD_TEXT);
        assert_eq!(
            errors("aws", &s),
            [SkillError::MissingSkillMd { skill: name.into() }]
        );
        let s = PluginSkill::new(name).with_file(SKILL_MD, "# No frontmatter\n");
        assert_eq!(
            errors("aws", &s),
            [SkillError::InvalidFrontmatter {
                skill: name.into(),
                line: 1,
                reason: "SKILL.md must start with a `---` line"
            }]
        );
        assert_eq!(
            err("description: d\n"),
            [SkillError::MissingField {
                skill: name.into(),
                field: "name"
            }]
        );
        assert_eq!(
            err(&format!("name: {name}\n")),
            [SkillError::MissingField {
                skill: name.into(),
                field: "description"
            }]
        );
        assert_eq!(
            err(&format!(
                "name: {name}\ndescription: '  '\ncompatibility:\n"
            )),
            [
                SkillError::EmptyField {
                    skill: name.into(),
                    field: "description"
                },
                SkillError::EmptyField {
                    skill: name.into(),
                    field: "compatibility"
                },
            ]
        );
        assert_eq!(
            err("name: aws-other\ndescription: d\n"),
            [SkillError::NameMismatch {
                skill: name.into(),
                frontmatter_name: "aws-other".into()
            }]
        );
        let ok = format!(
            "name: '{name}'\ndescription: {}\ncompatibility: {}\n",
            "d".repeat(1024),
            "c".repeat(500)
        );
        assert!(err(&ok).is_empty(), "{:?}", err(&ok));
        assert_eq!(
            err(&format!(
                "name: {name}\ndescription: {}\ncompatibility: \"{}\"\n",
                "é".repeat(1025),
                "c".repeat(501)
            )),
            [
                SkillError::FieldTooLong {
                    skill: name.into(),
                    field: "description",
                    chars: 1025,
                    max: 1024
                },
                SkillError::FieldTooLong {
                    skill: name.into(),
                    field: "compatibility",
                    chars: 501,
                    max: 500
                },
            ]
        );
        assert_eq!(
            err(&format!("name: {name}\ndescription: Use when: asked\n")),
            [SkillError::InvalidFrontmatter {
                skill: name.into(),
                line: 3,
                reason: "a plain value can't contain `: ` or end with `:`; quote the value"
            }]
        );
    }

    #[test]
    fn every_problem_is_reported() {
        let s = PluginSkill::new("Bad")
            .with_file("../x.md", "\0".repeat(MAX_FILE_BYTES + 1))
            .with_file("a", "")
            .with_file("A", "");
        let found = errors("aws", &s);
        assert_eq!(found.len(), 6, "{found:#?}");
        assert!(matches!(found[0], SkillError::InvalidName { .. }));
        assert!(matches!(found[1], SkillError::InvalidPath { .. }));
        assert!(matches!(found[2], SkillError::NotText { .. }));
        assert!(matches!(found[3], SkillError::FileTooLarge { .. }));
        assert!(matches!(found[4], SkillError::PathConflict { .. }));
        assert!(matches!(found[5], SkillError::MissingSkillMd { .. }));
    }

    #[test]
    fn display_quotes_names_and_paths() {
        let e = SkillError::InvalidPath {
            skill: "aws-x".into(),
            path: "a\nb".into(),
            reason: "has a character other than ASCII letters, digits, `.`, `_`, `-` and `/`",
        };
        assert_eq!(
            e.to_string(),
            "skill \"aws-x\": path \"a\\nb\" has a character other than ASCII letters, digits, `.`, `_`, `-` and `/`"
        );
        let e = SkillError::MissingPrefix {
            skill: "rds".into(),
            plugin: "aws".into(),
        };
        assert_eq!(
            e.to_string(),
            "skill \"rds\": the name must start with \"aws-\", the plugin's name and `-`"
        );
        let e = SkillError::NotText {
            skill: "aws-x".into(),
            path: "a.md".into(),
            line: 2,
            character: '\0',
        };
        assert_eq!(
            e.to_string(),
            "skill \"aws-x\": \"a.md\" isn't text: line 2 has the control character U+0000"
        );
    }

    /// One value of each variant. The exhaustive `match` in `variant` stops
    /// compiling when a variant is added, so it gets added here and in the
    /// README too.
    fn one_of_each() -> Vec<SkillError> {
        let (skill, plugin, path) = (String::new, String::new, String::new);
        vec![
            SkillError::InvalidPluginName { plugin: plugin() },
            SkillError::InvalidName { skill: skill() },
            SkillError::MissingPrefix {
                skill: skill(),
                plugin: plugin(),
            },
            SkillError::DuplicateName { skill: skill() },
            SkillError::TooManyFiles {
                skill: skill(),
                count: 0,
            },
            SkillError::InvalidPath {
                skill: skill(),
                path: path(),
                reason: "",
            },
            SkillError::PathConflict {
                skill: skill(),
                path: path(),
                other: path(),
            },
            SkillError::NotText {
                skill: skill(),
                path: path(),
                line: 0,
                character: '\0',
            },
            SkillError::FileTooLarge {
                skill: skill(),
                path: path(),
                bytes: 0,
            },
            SkillError::SkillTooLarge {
                skill: skill(),
                bytes: 0,
            },
            SkillError::PluginTooLarge {
                plugin: plugin(),
                bytes: 0,
            },
            SkillError::MissingSkillMd { skill: skill() },
            SkillError::InvalidFrontmatter {
                skill: skill(),
                line: 0,
                reason: "",
            },
            SkillError::MissingField {
                skill: skill(),
                field: "",
            },
            SkillError::EmptyField {
                skill: skill(),
                field: "",
            },
            SkillError::NameMismatch {
                skill: skill(),
                frontmatter_name: skill(),
            },
            SkillError::FieldTooLong {
                skill: skill(),
                field: "",
                chars: 0,
                max: 0,
            },
        ]
    }

    fn variant(e: &SkillError) -> &'static str {
        match e {
            SkillError::InvalidPluginName { .. } => "InvalidPluginName",
            SkillError::InvalidName { .. } => "InvalidName",
            SkillError::MissingPrefix { .. } => "MissingPrefix",
            SkillError::DuplicateName { .. } => "DuplicateName",
            SkillError::TooManyFiles { .. } => "TooManyFiles",
            SkillError::InvalidPath { .. } => "InvalidPath",
            SkillError::PathConflict { .. } => "PathConflict",
            SkillError::NotText { .. } => "NotText",
            SkillError::FileTooLarge { .. } => "FileTooLarge",
            SkillError::SkillTooLarge { .. } => "SkillTooLarge",
            SkillError::PluginTooLarge { .. } => "PluginTooLarge",
            SkillError::MissingSkillMd { .. } => "MissingSkillMd",
            SkillError::InvalidFrontmatter { .. } => "InvalidFrontmatter",
            SkillError::MissingField { .. } => "MissingField",
            SkillError::EmptyField { .. } => "EmptyField",
            SkillError::NameMismatch { .. } => "NameMismatch",
            SkillError::FieldTooLong { .. } => "FieldTooLong",
        }
    }

    /// The README's rules table and this module's docs list every variant
    /// once (in the first and last column respectively).
    #[test]
    fn docs_list_every_error() {
        let all = one_of_each();
        let names: BTreeSet<&str> = all.iter().map(variant).collect();
        assert_eq!(names.len(), all.len(), "one value per variant");
        for e in &all {
            assert!(!e.to_string().is_empty());
        }

        let readme = include_str!("../README.md");
        let section = &readme[readme
            .find("\n## Agent Skills\n")
            .expect("README has `## Agent Skills`")..];
        let table = &section[section
            .find("\n### Rules\n")
            .expect("`### Rules` under `## Agent Skills`")..];
        let documented: BTreeSet<&str> = table
            .lines()
            .skip_while(|l| !l.starts_with("|---"))
            .skip(1)
            .take_while(|l| l.starts_with('|'))
            .map(|l| {
                l.split('`')
                    .nth(1)
                    .expect("a backticked variant in the first column")
            })
            .collect();
        assert_eq!(documented, names, "README `### Rules` table");

        let module = include_str!("skills.rs");
        let rows = module
            .lines()
            .filter(|l| l.starts_with("//! | ") && !l.starts_with("//! | Rule"));
        let linked: BTreeSet<&str> = rows
            .map(|l| {
                let cell = l.rsplit('|').nth(1).unwrap();
                cell.split('`')
                    .nth(1)
                    .expect("a linked variant in the last column")
            })
            .collect();
        assert_eq!(linked, names, "module docs table");
    }

    #[test]
    fn with_file_adds_a_skill_file() {
        let s = PluginSkill::new("aws-x").with_file("a.md", "b");
        assert_eq!(s.files, [SkillFile::new("a.md", "b")]);
    }
}
