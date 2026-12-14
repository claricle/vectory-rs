//! Measured correctness receipts.
//!
//! Every number in the document is produced by the code it describes. The
//! coverage counts are read back from the tables the parser and the transformer
//! are built from — [`TYPED_ELEMENTS`], [`PATH_COMMAND_LETTERS`],
//! [`TRANSFORM_FUNCTIONS`], [`GEOMETRY_KINDS`] and the named color table — and
//! each of those tables is then checked against the parser by probing it: every
//! ASCII letter is offered to the path grammar, and every transform function is
//! parsed. The corpus statistics come from parsing the committed fixtures and
//! comparing what the serializer and the transformer write back with what they
//! read.
//!
//! Nothing is written down by hand, and a value that cannot be measured is
//! omitted rather than estimated. Two omissions follow from that rule:
//!
//! * There is no spec-defined total for the SVG vocabulary — no count of every
//!   element, attribute or property the recommendation defines — because this
//!   repository holds tables only for what it implements. A denominator would be
//!   a guess dressed up as a measurement.
//! * There are no fuzz run counts and no timestamp. Run counts belong to the
//!   fuzzing workflow that produces them, and a timestamp would make two runs
//!   over identical code produce different documents.
//!
//! # Reading a receipt
//!
//! ```
//! use std::path::Path;
//!
//! let corpus = Path::new("../vectory-svg/tests/fixtures");
//! let targets = Path::new("../../fuzz/fuzz_targets");
//! if corpus.is_dir() && targets.is_dir() {
//!     let receipt = vectory_vim::receipts::document(corpus, targets)?;
//!     assert!(receipt.to_string().starts_with("{\"schema\":1,"));
//! }
//! # Ok::<(), std::io::Error>(())
//! ```

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fmt;
use std::fs;
use std::io;
use std::mem::{discriminant, Discriminant};
use std::path::{Path, PathBuf};

use vectory_svg::coverage::{
    GEOMETRY_ATTRIBUTES, PATH_COMMAND_LETTERS, SHAPE_ELEMENTS, TRANSFORM_FUNCTIONS, TYPED_ELEMENTS,
};
use vectory_svg::{
    AttributeValue, PathCommand, SvgDocument, SvgElementName, SvgError, TransformOp,
};

use crate::capability::{
    element_support, known_elements, Support, GEOMETRY_KINDS, STYLE_PROPERTIES,
};
use crate::color::{named_colors, parse_color};
use crate::ledger::LossKind;
use crate::{from_svg, to_svg_string, Geometry, VimError};

/// Version of the receipt's JSON schema.
///
/// A document whose fields change shape gets a new number, so a consumer can
/// tell whether it understands what it is reading.
pub const SCHEMA: u32 = 1;

/// A JSON value, as a receipt is assembled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Json {
    /// `null`.
    Null,
    /// `true` or `false`.
    Bool(bool),
    /// An unsigned number; every count a receipt holds is one.
    Number(u64),
    /// A string.
    String(String),
    /// An array.
    Array(Vec<Json>),
    /// An object, with its keys in the order they were added.
    Object(Vec<(String, Json)>),
}

impl Json {
    /// An object with the given keys, in the given order.
    pub fn object(keys: Vec<(&str, Json)>) -> Self {
        Self::Object(
            keys.into_iter()
                .map(|(key, value)| (key.to_string(), value))
                .collect(),
        )
    }

    /// An array of the given values.
    pub fn array(values: Vec<Json>) -> Self {
        Self::Array(values)
    }
}

impl fmt::Display for Json {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Null => f.write_str("null"),
            Self::Bool(true) => f.write_str("true"),
            Self::Bool(false) => f.write_str("false"),
            Self::Number(number) => write!(f, "{number}"),
            Self::String(text) => write_json_string(f, text),
            Self::Array(values) => {
                f.write_str("[")?;
                for (index, value) in values.iter().enumerate() {
                    if index > 0 {
                        f.write_str(",")?;
                    }
                    write!(f, "{value}")?;
                }
                f.write_str("]")
            }
            Self::Object(keys) => {
                f.write_str("{")?;
                for (index, (key, value)) in keys.iter().enumerate() {
                    if index > 0 {
                        f.write_str(",")?;
                    }
                    write_json_string(f, key)?;
                    f.write_str(":")?;
                    write!(f, "{value}")?;
                }
                f.write_str("}")
            }
        }
    }
}

/// Writes `text` as a JSON string, escaping what JSON requires.
fn write_json_string(f: &mut fmt::Formatter<'_>, text: &str) -> fmt::Result {
    f.write_str("\"")?;
    for character in text.chars() {
        match character {
            '"' => f.write_str("\\\"")?,
            '\\' => f.write_str("\\\\")?,
            '\n' => f.write_str("\\n")?,
            '\r' => f.write_str("\\r")?,
            '\t' => f.write_str("\\t")?,
            '\u{8}' => f.write_str("\\b")?,
            '\u{c}' => f.write_str("\\f")?,
            control if control.is_control() => write!(f, "\\u{:04x}", u32::from(control))?,
            other => f.write_str(other.encode_utf8(&mut [0; 4]))?,
        }
    }
    f.write_str("\"")
}

/// Builds the receipt: what the crates implement, what the committed corpus does
/// under them, and which fuzz targets the repository carries.
///
/// `corpus_dir` is walked recursively for `.svg` files, and `fuzz_target_dir` is
/// read for its `.rs` files. Both live outside the crate, so a caller names
/// them: `examples/receipts.rs` passes the ones this repository holds.
pub fn document(corpus_dir: &Path, fuzz_target_dir: &Path) -> io::Result<Json> {
    let corpus = measure_corpus(corpus_dir).map_err(|error| at_path(error, corpus_dir))?;
    let fuzz = fuzz(fuzz_target_dir).map_err(|error| at_path(error, fuzz_target_dir))?;
    Ok(Json::object(vec![
        ("schema", Json::Number(u64::from(SCHEMA))),
        ("engine", Json::String(String::from("vectory"))),
        (
            "version",
            Json::String(String::from(env!("CARGO_PKG_VERSION"))),
        ),
        ("coverage", coverage(&corpus)),
        ("corpus", corpus_summary(&corpus)),
        ("fuzz", fuzz),
    ]))
}

/// Names the directory an error came from, so a caller is told which path was
/// wrong rather than only that something was.
fn at_path(error: io::Error, path: &Path) -> io::Error {
    io::Error::new(error.kind(), format!("{}: {error}", path.display()))
}

/// The coverage section: the path grammar, the transform grammar, the element
/// vocabulary, the vector image model and the color table.
fn coverage(corpus: &Corpus) -> Json {
    Json::object(vec![
        ("path_commands", path_commands(corpus)),
        ("transform_functions", transform_functions(corpus)),
        ("elements", elements(corpus)),
        ("vector_image_model", vector_image_model(corpus)),
        ("colors", colors()),
    ])
}

/// The path command grammar, probed letter by letter.
///
/// [`PATH_COMMAND_LETTERS`] is what the crate declares; the other counts come
/// from offering every ASCII letter to the parser and seeing which it accepts
/// and how many distinct commands it builds from them.
fn path_commands(corpus: &Corpus) -> Json {
    let probed = probe_path_letters();
    Json::object(vec![
        (
            "letters_in_grammar",
            Json::Number(PATH_COMMAND_LETTERS.len() as u64),
        ),
        (
            "letters_accepted",
            Json::Number(probed.accepted.len() as u64),
        ),
        (
            "accepted",
            Json::array(
                probed
                    .accepted
                    .iter()
                    .map(|letter| Json::String(letter.to_string()))
                    .collect(),
            ),
        ),
        ("command_kinds", Json::Number(probed.kinds as u64)),
        ("corpus_commands", Json::Number(corpus.path_commands as u64)),
        (
            "corpus_command_kinds",
            Json::Number(corpus.path_command_kinds as u64),
        ),
    ])
}

/// What probing the path grammar with every ASCII letter found.
struct PathProbe {
    /// The letters the parser accepted.
    accepted: Vec<char>,
    /// How many distinct commands the accepted letters build.
    kinds: usize,
}

/// Offers every ASCII letter to the path grammar.
///
/// A letter is accepted when some argument count makes it parse: the count is
/// searched from seven arguments down to none, so no table of arities is kept
/// here to drift away from the grammar.
fn probe_path_letters() -> PathProbe {
    let mut accepted: Vec<char> = Vec::new();
    let mut kinds: HashSet<_> = HashSet::new();
    for letter in ('A'..='Z').chain('a'..='z') {
        if let Some(commands) = parse_with_letter(letter) {
            accepted.push(letter);
            // The leading moveto is the probe's own, not the letter's.
            for command in commands.iter().skip(1) {
                kinds.insert(discriminant(command));
            }
        }
    }
    PathProbe {
        accepted,
        kinds: kinds.len(),
    }
}

/// Parses a path that opens with a moveto and then uses `letter`, trying the
/// argument counts the grammar could accept.
fn parse_with_letter(letter: char) -> Option<Vec<PathCommand>> {
    (0..=7).rev().find_map(|count| {
        let arguments = vec!["1"; count].join(" ");
        let text = if count == 0 {
            format!("M 0 0 {letter}")
        } else {
            format!("M 0 0 {letter} {arguments}")
        };
        vectory_svg::path::parse_path_data(&text).ok()
    })
}

/// The transform list grammar, probed function by function.
///
/// [`TRANSFORM_FUNCTIONS`] is what the crate declares; the other counts come
/// from parsing one valid call of each of those functions.
fn transform_functions(corpus: &Corpus) -> Json {
    let probed = probe_transform_functions();
    Json::object(vec![
        (
            "functions_in_grammar",
            Json::Number(TRANSFORM_FUNCTIONS.len() as u64),
        ),
        (
            "functions_implemented",
            Json::Number(probed.implemented.len() as u64),
        ),
        (
            "implemented",
            Json::array(
                probed
                    .implemented
                    .iter()
                    .map(|name| Json::String(String::from(*name)))
                    .collect(),
            ),
        ),
        ("operation_kinds", Json::Number(probed.kinds as u64)),
        (
            "corpus_operations",
            Json::Number(corpus.transform_operations as u64),
        ),
        (
            "corpus_operation_kinds",
            Json::Number(corpus.transform_operation_kinds as u64),
        ),
    ])
}

/// What probing the transform grammar found.
struct TransformProbe {
    /// The functions the parser accepted.
    implemented: Vec<&'static str>,
    /// How many distinct operations the accepted functions build.
    kinds: usize,
}

/// Parses one call of every function the grammar declares.
fn probe_transform_functions() -> TransformProbe {
    let mut implemented: Vec<&'static str> = Vec::new();
    let mut kinds: HashSet<_> = HashSet::new();
    for name in TRANSFORM_FUNCTIONS {
        if let Some(operations) = parse_with_function(name) {
            implemented.push(*name);
            for operation in &operations {
                kinds.insert(discriminant(operation));
            }
        }
    }
    TransformProbe {
        implemented,
        kinds: kinds.len(),
    }
}

/// Parses one call of `name`, trying the argument counts the grammar could
/// accept, so that no table of arities is kept here to drift away from it.
fn parse_with_function(name: &str) -> Option<Vec<TransformOp>> {
    (1..=6).rev().find_map(|count| {
        let arguments = vec!["1"; count].join(",");
        vectory_svg::transform::parse_transform_list(&format!("{name}({arguments})")).ok()
    })
}

/// The element vocabulary the SVG model types.
fn elements(corpus: &Corpus) -> Json {
    let geometry_attributes: Vec<Json> = GEOMETRY_ATTRIBUTES
        .iter()
        .map(|attribute| Json::String(String::from(attribute.as_str())))
        .collect();
    Json::object(vec![
        ("typed", Json::Number(TYPED_ELEMENTS.len() as u64)),
        (
            "typed_names",
            Json::array(
                TYPED_ELEMENTS
                    .iter()
                    .map(|name| Json::String(String::from(*name)))
                    .collect(),
            ),
        ),
        ("shapes", Json::Number(SHAPE_ELEMENTS.len() as u64)),
        (
            "geometry_attributes",
            Json::Number(GEOMETRY_ATTRIBUTES.len() as u64),
        ),
        ("geometry_attribute_names", Json::array(geometry_attributes)),
        ("corpus_elements", Json::Number(corpus.elements as u64)),
        (
            "corpus_typed_elements",
            Json::Number(corpus.typed_elements as u64),
        ),
        ("corpus_shapes", Json::Number(corpus.shapes as u64)),
        (
            "corpus_untyped_elements",
            Json::object(
                corpus
                    .untyped_elements
                    .iter()
                    .map(|(name, count)| (name.as_str(), Json::Number(*count as u64)))
                    .collect(),
            ),
        ),
    ])
}

/// What the Vector Image Model carries, counted from its capability tables.
fn vector_image_model(corpus: &Corpus) -> Json {
    let mut full: Vec<Json> = Vec::new();
    let mut partial: Vec<Json> = Vec::new();
    let mut none: Vec<Json> = Vec::new();
    for name in known_elements() {
        let entry = Json::String(String::from(name));
        match element_support(name) {
            Support::Full => full.push(entry),
            Support::Partial => partial.push(entry),
            Support::None => none.push(entry),
        }
    }
    // The kinds are counted off the drawings the corpus produced, so a kind no
    // fixture draws is not in the list, however much the model supports it.
    let geometry_kinds: BTreeSet<&'static str> = corpus.geometry_kinds.iter().copied().collect();
    Json::object(vec![
        (
            "known_elements",
            Json::Number(known_elements().len() as u64),
        ),
        ("fully_supported", Json::Number(full.len() as u64)),
        ("partially_supported", Json::Number(partial.len() as u64)),
        ("unsupported", Json::Number(none.len() as u64)),
        ("fully_supported_names", Json::array(full)),
        ("partially_supported_names", Json::array(partial)),
        ("geometry_kinds", Json::Number(GEOMETRY_KINDS.len() as u64)),
        (
            "geometry_kind_names",
            Json::array(
                GEOMETRY_KINDS
                    .iter()
                    .map(|kind| Json::String(String::from(*kind)))
                    .collect(),
            ),
        ),
        (
            "style_properties",
            Json::Number(STYLE_PROPERTIES.len() as u64),
        ),
        (
            "style_property_names",
            Json::array(
                STYLE_PROPERTIES
                    .iter()
                    .map(|property| Json::String(String::from(*property)))
                    .collect(),
            ),
        ),
        (
            "corpus_geometry_kinds",
            Json::Number(geometry_kinds.len() as u64),
        ),
        (
            "corpus_geometry_kind_names",
            Json::array(
                geometry_kinds
                    .into_iter()
                    .map(|kind| Json::String(String::from(kind)))
                    .collect(),
            ),
        ),
        (
            "corpus_losses_by_kind",
            Json::object(
                corpus
                    .losses
                    .iter()
                    .map(|(kind, count)| (*kind, Json::Number(*count as u64)))
                    .collect(),
            ),
        ),
    ])
}

/// The named color table, counted, and checked against the parser.
fn colors() -> Json {
    let table = named_colors();
    let distinct: BTreeSet<&str> = table.iter().map(|(name, _)| *name).collect();
    let parsed = table
        .iter()
        .filter(|(name, value)| parse_color(name) == Some(*value))
        .count();
    Json::object(vec![
        ("named_colors", Json::Number(table.len() as u64)),
        ("distinct_names", Json::Number(distinct.len() as u64)),
        (
            "names_that_parse_to_the_table_value",
            Json::Number(parsed as u64),
        ),
    ])
}

/// What one corpus file did under the parser, the serializer and the
/// transformer.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Fixture {
    /// Path of the file, relative to the corpus root.
    path: String,
    /// What the parser did with it.
    parsed: Result<Serialized, &'static str>,
}

/// A file that parsed, and what the serializer and the transformer did with it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Serialized {
    /// Whether serializing and re-parsing the document reproduces the bytes.
    idempotent: bool,
    /// What the transformer did with the document.
    vim: Result<bool, &'static str>,
    /// Losses the conversion reported.
    losses: usize,
}

/// The corpus, measured.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct Corpus {
    /// Every fixture, in path order.
    fixtures: Vec<Fixture>,
    /// Files in the tree that are not SVG.
    skipped: usize,
    /// Elements in the parsed documents, and how many of them were typed.
    elements: usize,
    /// Elements whose name the model types.
    typed_elements: usize,
    /// Elements that draw a shape.
    shapes: usize,
    /// How often each untyped element name occurs.
    untyped_elements: BTreeMap<String, usize>,
    /// Path commands in the parsed documents.
    path_commands: usize,
    /// Distinct path commands in the parsed documents.
    path_command_kinds: usize,
    /// Transform operations in the parsed documents.
    transform_operations: usize,
    /// Distinct transform operations in the parsed documents.
    transform_operation_kinds: usize,
    /// The geometry kinds the corpus builds drawings from.
    geometry_kinds: Vec<&'static str>,
    /// Losses reported by the conversions, by kind.
    losses: BTreeMap<&'static str, usize>,
}

/// Parses every fixture under `dir` and records what the crates did with each.
fn measure_corpus(dir: &Path) -> io::Result<Corpus> {
    let mut corpus = Corpus::default();
    let mut files: Vec<(PathBuf, String)> = Vec::new();
    collect_fixtures(dir, dir, &mut files, &mut corpus.skipped)?;

    let mut path_command_kinds: HashSet<_> = HashSet::new();
    let mut transform_operation_kinds: HashSet<_> = HashSet::new();

    for (path, relative) in files {
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::InvalidData => {
                corpus.fixtures.push(Fixture {
                    path: relative,
                    parsed: Err("NotUtf8"),
                });
                continue;
            }
            Err(error) => return Err(error),
        };
        let parsed = match SvgDocument::parse(&text) {
            Err(error) => Err(svg_error_kind(&error)),
            Ok(document) => {
                count_elements(
                    &mut corpus,
                    &mut path_command_kinds,
                    &mut transform_operation_kinds,
                    &document,
                );
                let (vim, losses) = vim_round_trip(&document, &mut corpus);
                Ok(Serialized {
                    idempotent: serialization_is_idempotent(&document),
                    vim,
                    losses,
                })
            }
        };
        corpus.fixtures.push(Fixture {
            path: relative,
            parsed,
        });
    }
    corpus.path_command_kinds = path_command_kinds.len();
    corpus.transform_operation_kinds = transform_operation_kinds.len();
    Ok(corpus)
}

/// Collects the SVG files under `dir`, and counts the files that are not.
fn collect_fixtures(
    root: &Path,
    dir: &Path,
    files: &mut Vec<(PathBuf, String)>,
    skipped: &mut usize,
) -> io::Result<()> {
    let mut entries: Vec<PathBuf> = Vec::new();
    for entry in fs::read_dir(dir)? {
        entries.push(entry?.path());
    }
    entries.sort();

    for path in entries {
        if path.is_dir() {
            collect_fixtures(root, &path, files, skipped)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("svg") {
            let relative = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            files.push((path, relative));
        } else {
            *skipped += 1;
        }
    }
    Ok(())
}

/// Counts the elements, shapes, path commands and transform operations of one
/// parsed document.
fn count_elements(
    corpus: &mut Corpus,
    path_command_kinds: &mut HashSet<Discriminant<PathCommand>>,
    transform_operation_kinds: &mut HashSet<Discriminant<TransformOp>>,
    document: &SvgDocument,
) {
    for node in document.root.descendants() {
        corpus.elements += 1;
        if node.name.is_typed() {
            corpus.typed_elements += 1;
        }
        if node.name.is_shape() {
            corpus.shapes += 1;
        }
        if let SvgElementName::Other(name) = &node.name {
            *corpus.untyped_elements.entry(name.clone()).or_default() += 1;
        }
        for (_, value) in &node.attributes {
            match value {
                AttributeValue::Path(commands) => {
                    corpus.path_commands += commands.len();
                    for command in commands {
                        path_command_kinds.insert(discriminant(command));
                    }
                }
                AttributeValue::TransformList(operations) => {
                    corpus.transform_operations += operations.len();
                    for operation in operations {
                        transform_operation_kinds.insert(discriminant(operation));
                    }
                }
                _ => {}
            }
        }
    }
}

/// Whether serializing a document and parsing the result reproduces the bytes,
/// which is the idempotence the crate promises.
fn serialization_is_idempotent(document: &SvgDocument) -> bool {
    let first = document.to_svg_string();
    match SvgDocument::parse(&first) {
        Ok(reparsed) => reparsed.to_svg_string() == first,
        Err(_) => false,
    }
}

/// Converts a document to the Vector Image Model and back, and reports whether
/// the second conversion equals the first, with how many losses the first
/// conversion reported.
fn vim_round_trip(
    document: &SvgDocument,
    corpus: &mut Corpus,
) -> (Result<bool, &'static str>, usize) {
    let (drawing, losses) = match from_svg(document) {
        Ok(converted) => converted,
        Err(error) => return (Err(vim_error_kind(&error)), 0),
    };
    for loss in &losses {
        *corpus.losses.entry(loss_kind(loss.kind)).or_default() += 1;
    }
    for shape in &drawing.shapes {
        count_geometry_kinds(&mut corpus.geometry_kinds, &shape.geometry);
    }
    let emitted = to_svg_string(&drawing);
    let reparsed = match SvgDocument::parse(&emitted) {
        Ok(document) => document,
        Err(_) => return (Ok(false), losses.len()),
    };
    let identical = match from_svg(&reparsed) {
        Ok((again, _)) => again == drawing,
        Err(_) => false,
    };
    (Ok(identical), losses.len())
}

/// Records which geometry kinds a shape uses, groups included.
fn count_geometry_kinds(kinds: &mut Vec<&'static str>, geometry: &Geometry) {
    let kind = match geometry {
        Geometry::Path(_) => "path",
        Geometry::Rect { .. } => "rect",
        Geometry::Circle { .. } => "circle",
        Geometry::Ellipse { .. } => "ellipse",
        Geometry::Line { .. } => "line",
        Geometry::Polyline(_) => "polyline",
        Geometry::Polygon(_) => "polygon",
        Geometry::Group(children) => {
            for child in children {
                count_geometry_kinds(kinds, &child.geometry);
            }
            "group"
        }
    };
    if !kinds.contains(&kind) {
        kinds.push(kind);
    }
}

/// The receipt's name for an SVG error, which is its variant name.
fn svg_error_kind(error: &SvgError) -> &'static str {
    match error {
        SvgError::Xml(_) => "Xml",
        SvgError::MissingSvgRoot { .. } => "MissingSvgRoot",
        SvgError::Path(_) => "Path",
        SvgError::Transform(_) => "Transform",
        SvgError::Numeric { .. } => "Numeric",
    }
}

/// The receipt's name for a conversion error, which is its variant name.
fn vim_error_kind(error: &VimError) -> &'static str {
    match error {
        VimError::Svg(_) => "Svg",
        VimError::UnexpectedRoot { .. } => "UnexpectedRoot",
        VimError::MissingViewport => "MissingViewport",
        VimError::UnresolvablePercentage { .. } => "UnresolvablePercentage",
    }
}

/// The receipt's name for a loss kind.
fn loss_kind(kind: LossKind) -> &'static str {
    match kind {
        LossKind::UnsupportedElement => "UnsupportedElement",
        LossKind::UnsupportedAttribute => "UnsupportedAttribute",
        LossKind::UnsupportedStyleValue => "UnsupportedStyleValue",
        LossKind::UnsupportedPaintDefinition => "UnsupportedPaintDefinition",
        LossKind::UnresolvedReference => "UnresolvedReference",
        LossKind::UnrenderableElement => "UnrenderableElement",
        LossKind::UnresolvableUnit => "UnresolvableUnit",
    }
}

/// The corpus section of the receipt.
fn corpus_summary(corpus: &Corpus) -> Json {
    let parsed: Vec<&Serialized> = corpus
        .fixtures
        .iter()
        .filter_map(|fixture| fixture.parsed.as_ref().ok())
        .collect();
    let rejected = corpus.fixtures.len() - parsed.len();
    let idempotent = parsed.iter().filter(|f| f.idempotent).count();
    let vim_converted: Vec<&Result<bool, &'static str>> = parsed
        .iter()
        .map(|fixture| &fixture.vim)
        .filter(|outcome| outcome.is_ok())
        .collect();
    let vim_identical = vim_converted
        .iter()
        .filter(|outcome| matches!(outcome, Ok(true)))
        .count();
    let losses: usize = parsed.iter().map(|fixture| fixture.losses).sum();

    let mut by_error: BTreeMap<&'static str, usize> = BTreeMap::new();
    for fixture in &corpus.fixtures {
        if let Err(kind) = fixture.parsed {
            *by_error.entry(kind).or_default() += 1;
        }
    }

    Json::object(vec![
        ("files", Json::Number(corpus.fixtures.len() as u64)),
        ("skipped_non_svg", Json::Number(corpus.skipped as u64)),
        ("parsed_ok", Json::Number(parsed.len() as u64)),
        ("rejected_typed_error", Json::Number(rejected as u64)),
        ("serialize_idempotent", Json::Number(idempotent as u64)),
        ("vim_converted", Json::Number(vim_converted.len() as u64)),
        (
            "vim_round_trip_identical",
            Json::Number(vim_identical as u64),
        ),
        ("losses_reported", Json::Number(losses as u64)),
        (
            "rejected_by_error",
            Json::object(
                by_error
                    .into_iter()
                    .map(|(kind, count)| (kind, Json::Number(count as u64)))
                    .collect(),
            ),
        ),
        (
            "fixtures",
            Json::array(corpus.fixtures.iter().map(fixture_row).collect()),
        ),
    ])
}

/// One row of the fixture list.
///
/// Every key holds one type whatever happened: a fixture that the transformer
/// refused reports `vim_converted: false` and the reason, and a fixture that did
/// not parse reports `parsed: false` and the reason.
fn fixture_row(fixture: &Fixture) -> Json {
    let mut row = vec![("path", Json::String(fixture.path.clone()))];
    match &fixture.parsed {
        Ok(serialized) => {
            row.push(("parsed", Json::Bool(true)));
            row.push(("serialize_idempotent", Json::Bool(serialized.idempotent)));
            row.push(("losses_reported", Json::Number(serialized.losses as u64)));
            match &serialized.vim {
                Ok(identical) => {
                    row.push(("vim_converted", Json::Bool(true)));
                    row.push(("vim_round_trip_identical", Json::Bool(*identical)));
                }
                Err(kind) => {
                    row.push(("vim_converted", Json::Bool(false)));
                    row.push(("vim_error", Json::String(String::from(*kind))));
                }
            }
        }
        Err(kind) => {
            row.push(("parsed", Json::Bool(false)));
            row.push(("error", Json::String(String::from(*kind))));
        }
    }
    Json::object(row)
}

/// The fuzz section of the receipt: which targets the repository carries.
///
/// Run counts are deliberately absent, because they are produced by the fuzzing
/// workflow rather than by building these crates, and cannot be measured here.
fn fuzz(dir: &Path) -> io::Result<Json> {
    let mut targets: Vec<String> = Vec::new();
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        let is_target = path.is_file()
            && path.extension().and_then(|extension| extension.to_str()) == Some("rs");
        if is_target {
            if let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) {
                targets.push(String::from(stem));
            }
        }
    }
    targets.sort();
    Ok(Json::object(vec![(
        "targets",
        Json::array(targets.into_iter().map(Json::String).collect()),
    )]))
}
