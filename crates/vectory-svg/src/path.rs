//! The SVG `d` attribute grammar.
//!
//! [`parse_path_data`] implements the complete grammar of SVG 1.1 section 8.3
//! and SVG 2 section 9.5: the twenty command letters `M/m L/l H/h V/v C/c S/s
//! Q/q T/t A/a Z/z`, implicit command repetition, and the compact arc-flag form
//! the specification describes in its arc-argument note.
//!
//! Two normalizations are applied while parsing, and both are lossless for
//! drawing purposes:
//!
//! * Relative commands are resolved against the current point, so every
//!   coordinate in the output is absolute.
//! * A `moveto` followed by several coordinate pairs emits one [`PathCommand::MoveTo`]
//!   and then [`PathCommand::LineTo`] commands, as the grammar requires.
//!
//! `horizto` and `vertto` keep their one-coordinate form, because their
//! implicit coordinate is derivable from the preceding command.

use std::fmt;

use crate::geom::{Point, Rect};
use crate::number::{self, NumberError};
use crate::transform::Transform;

/// One command of a path, with absolute coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum PathCommand {
    /// `M` — start a new subpath.
    MoveTo(Point),
    /// `L` — straight line.
    LineTo(Point),
    /// `H` — horizontal line to the given x, at the current y.
    HorizTo(f64),
    /// `V` — vertical line to the given y, at the current x.
    VertTo(f64),
    /// `C` — cubic Bézier segment.
    CurveTo {
        /// First control point.
        c1: Point,
        /// Second control point.
        c2: Point,
        /// Segment end point.
        end: Point,
    },
    /// `S` — cubic Bézier segment whose first control point is reflected.
    SmoothCurveTo {
        /// Second control point.
        c2: Point,
        /// Segment end point.
        end: Point,
    },
    /// `Q` — quadratic Bézier segment.
    QuadTo {
        /// Control point.
        control: Point,
        /// Segment end point.
        end: Point,
    },
    /// `T` — quadratic Bézier segment whose control point is reflected.
    SmoothQuadTo(Point),
    /// `A` — elliptical arc segment.
    ArcTo {
        /// X radius.
        rx: f64,
        /// Y radius.
        ry: f64,
        /// Rotation of the x axis in degrees.
        x_axis_rotation: f64,
        /// Whether the arc covers more than half of the ellipse.
        large_arc: bool,
        /// Whether the arc is drawn in the positive angle direction.
        sweep: bool,
        /// Segment end point.
        end: Point,
    },
    /// `Z` — close the current subpath.
    Close,
}

impl PathCommand {
    /// The point the command leaves the pen at, when the command alone
    /// determines it.
    ///
    /// [`PathCommand::HorizTo`] and [`PathCommand::VertTo`] leave one
    /// coordinate implicit, and [`PathCommand::Close`] returns to the start of
    /// the subpath, so all three yield `None`.
    pub fn end_point(self) -> Option<Point> {
        match self {
            Self::MoveTo(point) | Self::LineTo(point) | Self::SmoothQuadTo(point) => Some(point),
            Self::HorizTo(_) | Self::VertTo(_) | Self::Close => None,
            Self::CurveTo { end, .. }
            | Self::SmoothCurveTo { end, .. }
            | Self::QuadTo { end, .. }
            | Self::ArcTo { end, .. } => Some(end),
        }
    }
}

impl fmt::Display for PathCommand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use crate::number::format_number as number;
        match self {
            Self::MoveTo(point) => write!(f, "M {} {}", number(point.x), number(point.y)),
            Self::LineTo(point) => write!(f, "L {} {}", number(point.x), number(point.y)),
            Self::HorizTo(x) => write!(f, "H {}", number(*x)),
            Self::VertTo(y) => write!(f, "V {}", number(*y)),
            Self::CurveTo { c1, c2, end } => write!(
                f,
                "C {} {} {} {} {} {}",
                number(c1.x),
                number(c1.y),
                number(c2.x),
                number(c2.y),
                number(end.x),
                number(end.y)
            ),
            Self::SmoothCurveTo { c2, end } => write!(
                f,
                "S {} {} {} {}",
                number(c2.x),
                number(c2.y),
                number(end.x),
                number(end.y)
            ),
            Self::QuadTo { control, end } => write!(
                f,
                "Q {} {} {} {}",
                number(control.x),
                number(control.y),
                number(end.x),
                number(end.y)
            ),
            Self::SmoothQuadTo(point) => {
                write!(f, "T {} {}", number(point.x), number(point.y))
            }
            Self::ArcTo {
                rx,
                ry,
                x_axis_rotation,
                large_arc,
                sweep,
                end,
            } => write!(
                f,
                "A {} {} {} {} {} {} {}",
                number(*rx),
                number(*ry),
                number(*x_axis_rotation),
                u8::from(*large_arc),
                u8::from(*sweep),
                number(end.x),
                number(end.y)
            ),
            Self::Close => write!(f, "Z"),
        }
    }
}

/// What went wrong while parsing path data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathErrorKind {
    /// A letter that is not one of the twenty path commands.
    UnknownCommand(char),
    /// A character that cannot appear at that position.
    UnexpectedCharacter(char),
    /// An exponent marker was not followed by any digit.
    UnterminatedNumber,
    /// A number outside the finite `f64` range.
    NumberOutOfRange,
    /// An arc flag that is not the single character `0` or `1`.
    InvalidArcFlag(char),
    /// The data ended before the command's arguments were complete.
    UnexpectedEndOfInput,
    /// The data does not begin with a `moveto`, which the SVG specification
    /// defines as an error.
    MissingMoveTo,
}

/// A path data error with its byte offset.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("malformed path data at byte {offset}: {kind}")]
pub struct PathError {
    /// What went wrong.
    pub kind: PathErrorKind,
    /// Byte offset inside the `d` attribute value.
    pub offset: usize,
}

impl fmt::Display for PathErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownCommand(character) => write!(f, "unknown command `{character}`"),
            Self::UnexpectedCharacter(character) => {
                write!(f, "unexpected character `{character}`")
            }
            Self::UnterminatedNumber => write!(f, "exponent without digits"),
            Self::NumberOutOfRange => write!(f, "number outside the finite range"),
            Self::InvalidArcFlag(character) => {
                write!(f, "arc flag `{character}` is not `0` or `1`")
            }
            Self::UnexpectedEndOfInput => write!(f, "unexpected end of input"),
            Self::MissingMoveTo => write!(f, "path data does not begin with a moveto"),
        }
    }
}

/// Parses an SVG `d` attribute value.
///
/// An empty or whitespace-only value is valid and yields an empty command list.
pub fn parse_path_data(input: &str) -> Result<Vec<PathCommand>, PathError> {
    let bytes = input.as_bytes();
    let mut parser = Parser {
        bytes,
        position: 0,
        commands: Vec::new(),
        current: Point::ZERO,
        subpath_start: Point::ZERO,
    };
    parser.run()?;
    Ok(parser.commands)
}

/// Formats a command list canonically: a space between arguments, a space
/// between commands, no commas.
pub fn format_path_commands(commands: &[PathCommand]) -> String {
    commands
        .iter()
        .map(std::string::ToString::to_string)
        .collect::<Vec<String>>()
        .join(" ")
}

/// Rewrites every command for a transform.
///
/// Coordinates are mapped through the transform. Arc commands stay arcs: their
/// radii and x-axis rotation are recomputed with [`Transform::map_arc`], and the
/// sweep flag flips when the transform reverses orientation. Horizontal and
/// vertical lines become [`PathCommand::LineTo`] commands, because their
/// implicit coordinate is the current point, which the transform may move.
pub fn transform_path_commands(commands: &[PathCommand], transform: Transform) -> Vec<PathCommand> {
    let mut source_current = Point::ZERO;
    let mut source_subpath_start = Point::ZERO;
    let mut output = Vec::with_capacity(commands.len());
    for command in commands {
        match *command {
            PathCommand::MoveTo(point) => {
                source_current = point;
                source_subpath_start = point;
                output.push(PathCommand::MoveTo(transform.apply(point)));
            }
            PathCommand::LineTo(point) => {
                source_current = point;
                output.push(PathCommand::LineTo(transform.apply(point)));
            }
            PathCommand::HorizTo(x) => {
                source_current = Point::new(x, source_current.y);
                output.push(PathCommand::LineTo(transform.apply(source_current)));
            }
            PathCommand::VertTo(y) => {
                source_current = Point::new(source_current.x, y);
                output.push(PathCommand::LineTo(transform.apply(source_current)));
            }
            PathCommand::CurveTo { c1, c2, end } => {
                source_current = end;
                output.push(PathCommand::CurveTo {
                    c1: transform.apply(c1),
                    c2: transform.apply(c2),
                    end: transform.apply(end),
                });
            }
            PathCommand::SmoothCurveTo { c2, end } => {
                source_current = end;
                output.push(PathCommand::SmoothCurveTo {
                    c2: transform.apply(c2),
                    end: transform.apply(end),
                });
            }
            PathCommand::QuadTo { control, end } => {
                source_current = end;
                output.push(PathCommand::QuadTo {
                    control: transform.apply(control),
                    end: transform.apply(end),
                });
            }
            PathCommand::SmoothQuadTo(point) => {
                source_current = point;
                output.push(PathCommand::SmoothQuadTo(transform.apply(point)));
            }
            PathCommand::ArcTo {
                rx,
                ry,
                x_axis_rotation,
                large_arc,
                sweep,
                end,
            } => {
                source_current = end;
                let mapped = transform.map_arc(rx, ry, x_axis_rotation);
                output.push(PathCommand::ArcTo {
                    rx: mapped.rx,
                    ry: mapped.ry,
                    x_axis_rotation: mapped.rotation,
                    large_arc,
                    sweep: if mapped.flip_sweep { !sweep } else { sweep },
                    end: transform.apply(end),
                });
            }
            PathCommand::Close => {
                source_current = source_subpath_start;
                output.push(PathCommand::Close);
            }
        }
    }
    output
}

/// The bounding box of a command list's anchor and control points.
///
/// This is the convex hull of the control polygon, not the tight box of the
/// rendered curve: a Bézier segment lies inside its control polygon, so the
/// result is an upper bound that is exact for lines. `None` is returned when the
/// list holds no coordinate or a non-finite one.
pub fn control_point_bounds(commands: &[PathCommand]) -> Option<Rect> {
    let mut points = Vec::new();
    let mut current = Point::ZERO;
    let mut subpath_start = Point::ZERO;
    for command in commands {
        match *command {
            PathCommand::MoveTo(point) => {
                current = point;
                subpath_start = point;
                points.push(point);
            }
            PathCommand::LineTo(point) => {
                current = point;
                points.push(point);
            }
            PathCommand::HorizTo(x) => {
                current = Point::new(x, current.y);
                points.push(current);
            }
            PathCommand::VertTo(y) => {
                current = Point::new(current.x, y);
                points.push(current);
            }
            PathCommand::CurveTo { c1, c2, end } => {
                current = end;
                points.extend_from_slice(&[c1, c2, end]);
            }
            PathCommand::SmoothCurveTo { c2, end } => {
                current = end;
                points.extend_from_slice(&[c2, end]);
            }
            PathCommand::QuadTo { control, end } => {
                current = end;
                points.extend_from_slice(&[control, end]);
            }
            PathCommand::SmoothQuadTo(point) => {
                current = point;
                points.push(point);
            }
            PathCommand::ArcTo { end, .. } => {
                current = end;
                points.push(end);
            }
            PathCommand::Close => {
                current = subpath_start;
                points.push(current);
            }
        }
    }
    Rect::from_points(&points)
}

/// Working state of the path data parser.
struct Parser<'a> {
    bytes: &'a [u8],
    position: usize,
    commands: Vec<PathCommand>,
    current: Point,
    subpath_start: Point,
}

/// Returns `true` for the twenty path command letters.
fn is_command_letter(byte: u8) -> bool {
    matches!(
        byte,
        b'M' | b'm'
            | b'L'
            | b'l'
            | b'H'
            | b'h'
            | b'V'
            | b'v'
            | b'C'
            | b'c'
            | b'S'
            | b's'
            | b'Q'
            | b'q'
            | b'T'
            | b't'
            | b'A'
            | b'a'
            | b'Z'
            | b'z'
    )
}

impl<'a> Parser<'a> {
    /// Reads commands until the input is exhausted.
    fn run(&mut self) -> Result<(), PathError> {
        loop {
            self.position = number::skip_whitespace(self.bytes, self.position);
            let Some(&letter) = self.bytes.get(self.position) else {
                return Ok(());
            };
            if !is_command_letter(letter) {
                let kind = if letter.is_ascii_alphabetic() {
                    PathErrorKind::UnknownCommand(letter as char)
                } else {
                    PathErrorKind::UnexpectedCharacter(letter as char)
                };
                return Err(self.error(kind, self.position));
            }
            let letter_offset = self.position;
            self.position += 1;
            self.position = number::skip_whitespace(self.bytes, self.position);
            self.command(letter, letter_offset)?;
        }
    }

    /// Reads one command letter together with every argument group that
    /// implicitly repeats it.
    fn command(&mut self, letter: u8, letter_offset: usize) -> Result<(), PathError> {
        if self.commands.is_empty() && letter != b'M' && letter != b'm' {
            return Err(self.error(PathErrorKind::MissingMoveTo, letter_offset));
        }
        if letter == b'Z' || letter == b'z' {
            self.current = self.subpath_start;
            self.commands.push(PathCommand::Close);
            return Ok(());
        }
        let relative = letter.is_ascii_lowercase();
        let mut effective = letter;
        let mut effective_relative = relative;
        let mut first_group = true;
        loop {
            self.argument_group(effective, effective_relative, letter_offset)?;
            if first_group && (letter == b'M' || letter == b'm') {
                effective = if relative { b'l' } else { b'L' };
                effective_relative = relative;
            }
            first_group = false;
            self.position = number::skip_separator(self.bytes, self.position);
            if self
                .bytes
                .get(self.position)
                .is_none_or(|&byte| is_command_letter(byte))
            {
                return Ok(());
            }
        }
    }

    /// Reads the arguments of one command and pushes the resulting command.
    ///
    /// `letter` is the command as written, or the letter its implicit
    /// repetition takes: a `moveto` repeats as a `lineto`.
    fn argument_group(
        &mut self,
        letter: u8,
        relative: bool,
        letter_offset: usize,
    ) -> Result<(), PathError> {
        match letter {
            b'M' | b'm' => {
                let point = self.point(relative)?;
                self.current = point;
                self.subpath_start = point;
                self.commands.push(PathCommand::MoveTo(point));
                Ok(())
            }
            b'L' | b'l' => {
                let point = self.point(relative)?;
                self.current = point;
                self.commands.push(PathCommand::LineTo(point));
                Ok(())
            }
            b'H' | b'h' => {
                let value = self.number()?;
                let x = if relative {
                    self.current.x + value
                } else {
                    value
                };
                self.current = Point::new(x, self.current.y);
                self.commands.push(PathCommand::HorizTo(x));
                Ok(())
            }
            b'V' | b'v' => {
                let value = self.number()?;
                let y = if relative {
                    self.current.y + value
                } else {
                    value
                };
                self.current = Point::new(self.current.x, y);
                self.commands.push(PathCommand::VertTo(y));
                Ok(())
            }
            b'C' | b'c' => {
                let c1 = self.point(relative)?;
                self.separator();
                let c2 = self.point(relative)?;
                self.separator();
                let end = self.point(relative)?;
                self.current = end;
                self.commands.push(PathCommand::CurveTo { c1, c2, end });
                Ok(())
            }
            b'S' | b's' => {
                let c2 = self.point(relative)?;
                self.separator();
                let end = self.point(relative)?;
                self.current = end;
                self.commands.push(PathCommand::SmoothCurveTo { c2, end });
                Ok(())
            }
            b'Q' | b'q' => {
                let control = self.point(relative)?;
                self.separator();
                let end = self.point(relative)?;
                self.current = end;
                self.commands.push(PathCommand::QuadTo { control, end });
                Ok(())
            }
            b'T' | b't' => {
                let end = self.point(relative)?;
                self.current = end;
                self.commands.push(PathCommand::SmoothQuadTo(end));
                Ok(())
            }
            b'A' | b'a' => self.arc(relative),
            _ => Err(self.error(PathErrorKind::UnknownCommand(letter as char), letter_offset)),
        }
    }

    /// Reads one elliptical arc argument group.
    ///
    /// The two flags are read as single characters, which is how the
    /// specification resolves the arc-argument ambiguity: in `a1 1 0 011 1` the
    /// characters `0`, `1`, `1` are the large-arc flag, the sweep flag, and the
    /// start of the end x. A flag that is not exactly `0` or `1` is an error, so
    /// `a 1 1 0 1 10 10` fails instead of being read as a two-digit flag.
    fn arc(&mut self, relative: bool) -> Result<(), PathError> {
        let rx = self.number()?;
        self.separator();
        let ry = self.number()?;
        self.separator();
        let x_axis_rotation = self.number()?;
        self.separator();
        let large_arc = self.flag()?;
        self.separator();
        let sweep = self.flag()?;
        self.separator();
        let end = self.point(relative)?;
        self.current = end;
        self.commands.push(PathCommand::ArcTo {
            rx,
            ry,
            x_axis_rotation,
            large_arc,
            sweep,
            end,
        });
        Ok(())
    }

    /// Reads an absolute or relative coordinate pair.
    fn point(&mut self, relative: bool) -> Result<Point, PathError> {
        let x = self.number()?;
        self.separator();
        let y = self.number()?;
        if relative {
            Ok(Point::new(self.current.x + x, self.current.y + y))
        } else {
            Ok(Point::new(x, y))
        }
    }

    /// Reads a single-character arc flag.
    fn flag(&mut self) -> Result<bool, PathError> {
        let byte = match self.bytes.get(self.position) {
            Some(byte) => *byte,
            None => return Err(self.error(PathErrorKind::UnexpectedEndOfInput, self.position)),
        };
        match byte {
            b'0' => {
                self.position += 1;
                Ok(false)
            }
            b'1' => {
                self.position += 1;
                Ok(true)
            }
            _ => Err(self.error(PathErrorKind::InvalidArcFlag(byte as char), self.position)),
        }
    }

    /// Reads one number.
    fn number(&mut self) -> Result<f64, PathError> {
        if self.position >= self.bytes.len() {
            return Err(self.error(PathErrorKind::UnexpectedEndOfInput, self.position));
        }
        number::number(self.bytes, self.position)
            .map(|(value, position)| {
                self.position = position;
                value
            })
            .map_err(|(kind, offset)| self.error(self.map_number_error(kind, offset), offset))
    }

    /// Skips the optional separator between two arguments.
    fn separator(&mut self) {
        self.position = number::skip_separator(self.bytes, self.position);
    }

    /// Converts a shared number error into the path error of the same meaning.
    fn map_number_error(&self, kind: NumberError, offset: usize) -> PathErrorKind {
        match kind {
            NumberError::Missing | NumberError::UnknownUnit => match self.bytes.get(offset) {
                Some(&byte) => PathErrorKind::UnexpectedCharacter(byte as char),
                None => PathErrorKind::UnexpectedEndOfInput,
            },
            NumberError::ExponentWithoutDigits => PathErrorKind::UnterminatedNumber,
            NumberError::OutOfRange => PathErrorKind::NumberOutOfRange,
        }
    }

    /// Builds an error at the given offset.
    fn error(&self, kind: PathErrorKind, offset: usize) -> PathError {
        PathError { kind, offset }
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_path_data, PathErrorKind};

    #[test]
    fn truncated_arguments_report_end_of_input() {
        for input in ["M", "M0", "M0 0L", "M0 0L1", "M0 0A1 1 0 0 0"] {
            let error = parse_path_data(input).expect_err("incomplete arguments");
            assert_eq!(error.kind, PathErrorKind::UnexpectedEndOfInput);
            assert_eq!(error.offset, input.len());
        }
    }
}
