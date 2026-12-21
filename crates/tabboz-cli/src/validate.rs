//! `tabboz validate`: check scenario files against the JSON Schema, the
//! `tabboz-core` loader, and the file-name rule.
//!
//! Each file goes through these checks in order, stopping at the first that
//! fails:
//!
//! 1. The file is read as UTF-8.
//! 2. Syntax errors and duplicate keys, as reported by the core's strict
//!    reader. They come first because `serde_json::Value`, which the schema
//!    check works on, would silently keep the last of two duplicate keys.
//!    Other errors of the strict reader (integers beyond `±(2^53-1)`) are
//!    also schema violations, so the schema check reports them. A
//!    `schema_version` other than `"5"` is reported here too, with the
//!    loader's message: the schema only says `"5"` was expected, while the
//!    loader tells how to migrate a retired version and does not report
//!    fields that a newer version may define.
//! 3. The embedded JSON Schema. All schema errors are reported, sorted by
//!    path.
//! 4. The rest of the core loader (`Scenario::from_json_str`).
//! 5. `id` equals the file stem (`docs/scenario-format.md`: the core does no
//!    I/O, so the CLI checks it).
//!
//! `tabboz validate` then runs [`check_images`]: every image the core lists
//! (`Scenario::images`) names a regular file, `<scenario dir>/<scenario
//! id>/<src>`. All missing files are reported, sorted by path. The other
//! commands (`play`, `balance`, `fmt`) skip this check: images never change
//! how a scenario plays, so they work on a scenario whose art is not drawn
//! yet.
//!
//! Errors are reported as `<path>: <message>` with core-style paths
//! (`stats[0].min`), so schema and loader errors read the same way.

use std::fmt;
use std::fs;
use std::path::Path;

use jsonschema::Validator;
use jsonschema::error::ValidationErrorKind;
use serde_json::Value;
use tabboz_core::{JsonPath, PathSegment, Scenario, ScenarioErrorKind};

/// The scenario JSON Schema, embedded so the binary works from any directory.
pub const SCHEMA: &str = include_str!("../../../schemas/scenario.schema.json");

/// One problem found in a file. It displays as `<path>: <message>`, or just
/// `<message>` when the problem is not located inside the document.
#[derive(Debug, Clone, PartialEq)]
pub struct FileError {
    /// Location inside the document, if any.
    pub path: Option<JsonPath>,
    /// What is wrong.
    pub message: String,
}

impl FileError {
    fn at(path: JsonPath, message: impl Into<String>) -> Self {
        Self {
            path: Some(path),
            message: message.into(),
        }
    }
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.path {
            Some(path) => write!(f, "{path}: {}", self.message),
            None => f.write_str(&self.message),
        }
    }
}

/// Compiles the embedded scenario schema.
///
/// The error is a plain message rather than an error enum: this module is
/// private to the binary, which only prints it.
///
/// # Errors
///
/// Returns the compiler's message if the embedded schema is not a valid JSON
/// Schema (a build defect, caught by the CLI tests and the metaschema CI
/// step).
pub fn schema_validator() -> Result<Validator, String> {
    let schema: Value = serde_json::from_str(SCHEMA)
        .map_err(|error| format!("embedded scenario schema is not valid JSON: {error}"))?;
    jsonschema::validator_for(&schema)
        .map_err(|error| format!("embedded scenario schema does not compile: {error}"))
}

/// A file that passed every check.
#[derive(Debug, Clone, PartialEq)]
pub struct Loaded {
    /// The file contents, as read.
    pub text: String,
    /// The contents parsed as a JSON value (keys sorted, no duplicates).
    pub document: Value,
    /// The scenario loaded by the core.
    pub scenario: Scenario,
}

/// Runs every check on the file at `path` and returns the loaded scenario.
///
/// # Errors
///
/// Returns every problem found by the first check that fails (see the module
/// documentation), never an empty list.
pub fn load(validator: &Validator, path: &Path) -> Result<Scenario, Vec<FileError>> {
    load_file(validator, path).map(|loaded| loaded.scenario)
}

/// Like [`load`], but also returns the text and the parsed JSON value, so
/// callers that need them read the file only once.
///
/// # Errors
///
/// Same as [`load`].
pub fn load_file(validator: &Validator, path: &Path) -> Result<Loaded, Vec<FileError>> {
    let text = fs::read_to_string(path).map_err(|error| {
        vec![FileError {
            path: None,
            message: format!("cannot read file: {error}"),
        }]
    })?;
    let loaded = Scenario::from_json_str(&text);
    if let Err(error) = &loaded
        && matches!(
            error.kind,
            ScenarioErrorKind::Syntax { .. }
                | ScenarioErrorKind::DuplicateKey { .. }
                | ScenarioErrorKind::RetiredVersion { .. }
                | ScenarioErrorKind::UnsupportedVersion { .. }
        )
    {
        return Err(vec![FileError::at(
            error.path.clone(),
            error.kind.to_string(),
        )]);
    }
    let document: Value = serde_json::from_str(&text).map_err(|error| {
        vec![FileError::at(
            JsonPath::root(),
            format!("invalid JSON: {error}"),
        )]
    })?;
    let schema_errors = schema_errors(validator, &document);
    if !schema_errors.is_empty() {
        return Err(schema_errors);
    }
    let scenario =
        loaded.map_err(|error| vec![FileError::at(error.path, error.kind.to_string())])?;
    check_stem(&scenario, path).map_err(|error| vec![error])?;
    Ok(Loaded {
        text,
        document,
        scenario,
    })
}

/// Returns the schema errors of `document`, sorted by path then message,
/// without duplicates.
fn schema_errors(validator: &Validator, document: &Value) -> Vec<FileError> {
    let mut errors: Vec<(Vec<SortSegment>, FileError)> = validator
        .iter_errors(document)
        .map(|error| {
            let mut path = core_path(document, error.instance_path().as_str());
            let message = match error.kind() {
                // Report at the missing field, with the core's wording.
                ValidationErrorKind::Required { property } => {
                    let key = property
                        .as_str()
                        .map_or_else(|| property.to_string(), str::to_owned);
                    let mut segments = path.segments().to_vec();
                    segments.push(PathSegment::Key(key));
                    path = JsonPath::from(segments);
                    ScenarioErrorKind::MissingField.to_string()
                }
                _ => error.to_string(),
            };
            (sort_key(&path), FileError::at(path, message))
        })
        .collect();
    errors
        .sort_by(|(a, a_err), (b, b_err)| a.cmp(b).then_with(|| a_err.message.cmp(&b_err.message)));
    errors.dedup_by(|(_, a), (_, b)| a == b);
    errors.into_iter().map(|(_, error)| error).collect()
}

/// Converts a JSON pointer into a core path, walking `document` so that a
/// numeric segment is an index only inside an array.
fn core_path(document: &Value, pointer: &str) -> JsonPath {
    let mut segments = Vec::new();
    let mut current = Some(document);
    for raw in pointer.split('/').skip(1) {
        let token = raw.replace("~1", "/").replace("~0", "~");
        let index = match current {
            Some(Value::Array(_)) => token.parse::<usize>().ok(),
            _ => None,
        };
        current = match (current, index) {
            (Some(Value::Array(items)), Some(index)) => items.get(index),
            (Some(Value::Object(members)), None) => members.get(&token),
            _ => None,
        };
        segments.push(index.map_or(PathSegment::Key(token), PathSegment::Index));
    }
    JsonPath::from(segments)
}

/// Orderable form of a path segment. Indices sort numerically, so
/// `stats[2]` comes before `stats[10]`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum SortSegment {
    Index(usize),
    Key(String),
}

fn sort_key(path: &JsonPath) -> Vec<SortSegment> {
    path.segments()
        .iter()
        .map(|segment| match segment {
            PathSegment::Index(index) => SortSegment::Index(*index),
            PathSegment::Key(key) => SortSegment::Key(key.clone()),
        })
        .collect()
}

/// Checks that every image of `scenario`, loaded from the file at `path`,
/// names a regular file in the scenario's image directory,
/// `<directory of path>/<scenario id>/`.
///
/// # Errors
///
/// Returns one `<json path>.src: image file not found: <path looked for>`
/// error per missing file, sorted by path, never an empty list. A path that
/// cannot be inspected (a dangling link, an unreadable directory) counts as
/// missing.
pub fn check_images(scenario: &Scenario, path: &Path) -> Result<(), Vec<FileError>> {
    let dir = path
        .parent()
        .unwrap_or_else(|| Path::new(""))
        .join(scenario.id().as_str());
    let mut missing: Vec<(Vec<SortSegment>, FileError)> = scenario
        .images()
        .into_iter()
        .filter_map(|(image_path, image)| {
            let file = dir.join(image.src());
            if file.is_file() {
                return None;
            }
            let mut segments = image_path.segments().to_vec();
            segments.push(PathSegment::Key("src".to_owned()));
            let src_path = JsonPath::from(segments);
            let error = FileError::at(
                src_path.clone(),
                format!("image file not found: {}", file.display()),
            );
            Some((sort_key(&src_path), error))
        })
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    missing.sort_by(|(a, _), (b, _)| a.cmp(b));
    Err(missing.into_iter().map(|(_, error)| error).collect())
}

/// Checks that the scenario `id` equals the stem of the file name.
fn check_stem(scenario: &Scenario, path: &Path) -> Result<(), FileError> {
    let id = scenario.id().as_str();
    if path.file_stem().and_then(|stem| stem.to_str()) == Some(id) {
        return Ok(());
    }
    let file_name = path
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    Err(FileError::at(
        JsonPath::from(vec![PathSegment::Key("id".to_owned())]),
        format!("{id:?} does not match the file name {file_name:?}"),
    ))
}
