//! A reader of the YAML tree of the project file, with the position of each
//! node for an error message (f0007).
//!
//! yqr parses the file and keeps its bytes (`fidelity::open`). Its value
//! tree has no positions, but the engine maps each path to the bytes of its
//! node. So an error can say `webdiff.yml:12:5: ...`.

use std::path::Path;

use yqr::Value;
use yqr::fidelity::{FidelityEngine, Path as NodePath, PathSeg, Resolved};

/// The YAML document of a project file, and its name for the messages.
pub struct Reader<'a> {
    /// The parsed file.
    engine: &'a dyn FidelityEngine,
    /// The file, for the messages.
    file: &'a Path,
}

/// One node of the document: its value and its path from the root.
#[derive(Clone)]
pub struct Node<'a> {
    /// The value of the node.
    pub value: &'a Value,
    /// The path of the node.
    pub path: NodePath,
}

impl<'a> Reader<'a> {
    /// A reader of the first document of `engine`, which comes from `file`.
    pub fn new(engine: &'a dyn FidelityEngine, file: &'a Path) -> Self {
        Self { engine, file }
    }

    /// The `file:line:column` of the node at `path`, or of its key when
    /// `key` is true. With no position, the file name only.
    pub fn position(&self, path: &NodePath, key: bool) -> String {
        let source = self.engine.source();
        let key_offset = || {
            self.engine
                .key_bytes(0, path)
                .ok()
                .flatten()
                .and_then(|bytes| offset_in(source, bytes))
        };
        // A value with no bytes of its own, for example a null with no
        // text, gets the position of its key.
        let offset = if key {
            key_offset()
        } else {
            match self.engine.resolve(0, path) {
                Ok(Resolved::Found { span, bytes }) if !bytes.is_empty() => Some(span.start),
                _ => key_offset(),
            }
        };
        match offset {
            Some(offset) => {
                let (line, column) = line_and_column(source, offset);
                format!("{}:{line}:{column}", self.file.display())
            }
            None => self.file.display().to_string(),
        }
    }

    /// An error message for the node at `path`.
    pub fn error(&self, path: &NodePath, message: &str) -> String {
        format!("{}: {message}", self.position(path, false))
    }

    /// The name of `path` in a message, for example `crawl.limit` or
    /// `map[1].to`.
    pub fn name(path: &NodePath) -> String {
        let mut name = String::new();
        for segment in path.segments() {
            match segment {
                PathSeg::Key(key) => {
                    if !name.is_empty() {
                        name.push('.');
                    }
                    name.push_str(key);
                }
                PathSeg::Index(index) => name.push_str(&format!("[{index}]")),
            }
        }
        name
    }

    /// The entries of the mapping at `node`, in their order. Each key must
    /// be one of `keys`.
    ///
    /// # Errors
    ///
    /// Returns a message when the node is not a mapping, when a key is not
    /// a string, or when a key is not in `keys`. The message of an unknown
    /// key names the key, its line, and the known keys.
    pub fn mapping(
        &self,
        node: &Node<'a>,
        keys: &[&str],
    ) -> Result<Vec<(&'a str, Node<'a>)>, String> {
        let entries = self.entries(node)?;
        if let Some((key, value)) = entries.iter().find(|(key, _)| !keys.contains(key)) {
            return Err(format!(
                "{}: unknown key `{key}` in {}. The keys are: {}",
                self.position(&value.path, true),
                describe(&node.path),
                keys.join(", ")
            ));
        }
        Ok(entries)
    }

    /// The entries of the mapping at `node`, in their order, with each key,
    /// for example the header names of `crawl.headers`.
    ///
    /// # Errors
    ///
    /// Returns a message when the node is not a mapping, or when a key is not
    /// a string.
    pub fn entries(&self, node: &Node<'a>) -> Result<Vec<(&'a str, Node<'a>)>, String> {
        // A section with each key in a comment is YAML null, an empty
        // mapping for the reader.
        if matches!(node.value, Value::Null) {
            return Ok(Vec::new());
        }
        let Value::Mapping(mapping) = node.value else {
            return Err(self.error(
                &node.path,
                &format!("{} must be a mapping", describe(&node.path)),
            ));
        };
        let mut entries = Vec::new();
        for (key, value) in mapping {
            let Value::String(key) = key else {
                return Err(self.error(
                    &node.path,
                    &format!("each key of {} must be a string", describe(&node.path)),
                ));
            };
            let path = node.path.child(PathSeg::Key(key.clone()));
            entries.push((key.as_str(), Node { value, path }));
        }
        Ok(entries)
    }

    /// The items of the sequence at `node`.
    ///
    /// # Errors
    ///
    /// Returns a message when the node is not a sequence.
    pub fn sequence(&self, node: &Node<'a>) -> Result<Vec<Node<'a>>, String> {
        let Value::Sequence(items) = node.value else {
            return Err(self.error(
                &node.path,
                &format!("{} must be a list", describe(&node.path)),
            ));
        };
        Ok(items
            .iter()
            .enumerate()
            .map(|(index, value)| Node {
                value,
                path: node.path.child(PathSeg::Index(index)),
            })
            .collect())
    }

    /// The string at `node`.
    ///
    /// # Errors
    ///
    /// Returns a message when the node is not a string.
    pub fn string(&self, node: &Node<'a>) -> Result<&'a str, String> {
        match node.value {
            Value::String(text) => Ok(text),
            _ => Err(self.error(
                &node.path,
                &format!("{} must be a string", describe(&node.path)),
            )),
        }
    }

    /// The strings of the list at `node`.
    ///
    /// # Errors
    ///
    /// Returns a message when the node is not a list of strings.
    pub fn strings(&self, node: &Node<'a>) -> Result<Vec<String>, String> {
        self.sequence(node)?
            .iter()
            .map(|item| self.string(item).map(str::to_owned))
            .collect()
    }

    /// The boolean at `node`.
    ///
    /// # Errors
    ///
    /// Returns a message when the node is not `true` or `false`.
    pub fn boolean(&self, node: &Node<'a>) -> Result<bool, String> {
        match node.value {
            Value::Bool(value) => Ok(*value),
            _ => Err(self.error(
                &node.path,
                &format!("{} must be true or false", describe(&node.path)),
            )),
        }
    }

    /// The number from 0 to 1 at `node`, for example `0.95`. A whole
    /// number 0 or 1 is valid too.
    ///
    /// # Errors
    ///
    /// Returns a message when the node is not a number from 0 to 1.
    pub fn fraction(&self, node: &Node<'a>) -> Result<f64, String> {
        let value = match node.value {
            Value::Float(value) => Some(*value),
            Value::Int(value) => i32::try_from(*value).ok().map(f64::from),
            _ => None,
        };
        value
            .filter(|value| (0.0..=1.0).contains(value))
            .ok_or_else(|| {
                self.error(
                    &node.path,
                    &format!("{} must be a number from 0 to 1", describe(&node.path)),
                )
            })
    }

    /// The whole number at `node`, from `min` to `max`.
    ///
    /// # Errors
    ///
    /// Returns a message when the node is not a whole number in the range.
    pub fn number(&self, node: &Node<'a>, min: i64, max: i64) -> Result<i64, String> {
        match node.value {
            Value::Int(value) if (min..=max).contains(value) => Ok(*value),
            _ => Err(self.error(
                &node.path,
                &format!(
                    "{} must be a whole number from {min} to {max}",
                    describe(&node.path)
                ),
            )),
        }
    }
}

/// `path` for a message, for example "`crawl.limit`", or "the file" for the
/// root.
fn describe(path: &NodePath) -> String {
    if path.is_root() {
        "the file".to_owned()
    } else {
        format!("`{}`", Reader::name(path))
    }
}

/// The byte offset of `part` in `source`, when `part` is a slice of it.
fn offset_in(source: &str, part: &str) -> Option<usize> {
    let start = (part.as_ptr() as usize).checked_sub(source.as_ptr() as usize)?;
    (start + part.len() <= source.len()).then_some(start)
}

/// The 1-based line and column of the byte `offset` of `source`. The column
/// counts characters, not bytes.
fn line_and_column(source: &str, offset: usize) -> (usize, usize) {
    let before = &source[..offset.min(source.len())];
    let line = before.matches('\n').count() + 1;
    let column = before
        .rsplit('\n')
        .next()
        .map_or(0, |text| text.chars().count())
        + 1;
    (line, column)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The reader of `text`, and its root node, for `check`.
    fn with_root(text: &str, check: impl FnOnce(&Reader<'_>, Node<'_>)) {
        let engine = yqr::fidelity::open(text).unwrap();
        let value = engine.value(0).unwrap();
        let file = Path::new("webdiff.yml");
        let reader = Reader::new(engine.as_ref(), file);
        check(
            &reader,
            Node {
                value: &value,
                path: NodePath::root(),
            },
        );
    }

    #[test]
    fn an_unknown_key_names_its_line_and_the_known_keys() {
        with_root("crawl:\n  limit: 5\n  limt: 6\n", |reader, root| {
            let crawl = reader.mapping(&root, &["crawl"]).unwrap().remove(0).1;
            let error = reader
                .mapping(&crawl, &["limit", "delay_ms"])
                .err()
                .unwrap();
            assert_eq!(
                error,
                "webdiff.yml:3:3: unknown key `limt` in `crawl`. The keys are: limit, delay_ms"
            );
        });
    }

    #[test]
    fn a_value_of_the_wrong_type_names_its_line() {
        with_root("crawl:\n  limit: many\n", |reader, root| {
            let crawl = reader.mapping(&root, &["crawl"]).unwrap().remove(0).1;
            let limit = reader.mapping(&crawl, &["limit"]).unwrap().remove(0).1;
            let error = reader.number(&limit, 1, 10).err().unwrap();
            assert_eq!(
                error,
                "webdiff.yml:2:10: `crawl.limit` must be a whole number from 1 to 10"
            );
        });
    }

    #[test]
    fn the_names_of_the_paths_are_readable() {
        let path = NodePath::root()
            .child(PathSeg::Key("map".to_owned()))
            .child(PathSeg::Index(1))
            .child(PathSeg::Key("to".to_owned()));
        assert_eq!(Reader::name(&path), "map[1].to");
    }

    #[test]
    fn the_column_counts_characters() {
        assert_eq!(line_and_column("a: ü\nb: x", 8), (2, 3));
        assert_eq!(line_and_column("größe: 1", 8), (1, 7));
    }
}
