//! Transform lists and two-dimensional affine algebra.
//!
//! A transform list such as `translate(10,20) scale(2) rotate(45)` is parsed
//! into [`TransformOp`] values that keep the authored structure, and composed
//! left to right into a single [`Transform`]. Composition follows SVG's rule
//! that the leftmost entry is the outermost, so for a list `t1 t2` a point is
//! mapped as `t1(t2(p))`.
//!
//! The matrix is stored as the six values SVG writes in `matrix(a,b,c,d,e,f)`:
//!
//! ```text
//! | a c e |     x' = a*x + c*y + e
//! | b d f |     y' = b*x + d*y + f
//! | 0 0 1 |
//! ```

use std::fmt;

use crate::geom::{Point, Rect};
use crate::number::{self, NumberError};

/// A two-dimensional affine transform.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Transform {
    /// Matrix entry `a`, the x scale component.
    pub a: f64,
    /// Matrix entry `b`, the y skew applied to x.
    pub b: f64,
    /// Matrix entry `c`, the x skew applied to y.
    pub c: f64,
    /// Matrix entry `d`, the y scale component.
    pub d: f64,
    /// Matrix entry `e`, the x translation.
    pub e: f64,
    /// Matrix entry `f`, the y translation.
    pub f: f64,
}

/// The identity transform.
pub const IDENTITY: Transform = Transform {
    a: 1.0,
    b: 0.0,
    c: 0.0,
    d: 1.0,
    e: 0.0,
    f: 0.0,
};

/// The radii and x-axis rotation an arc takes after a transform, together with
/// whether the arc's sweep flag has to flip.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MappedArc {
    /// Transformed x radius.
    pub rx: f64,
    /// Transformed y radius.
    pub ry: f64,
    /// Transformed x-axis rotation in degrees.
    pub rotation: f64,
    /// `true` when the transform reverses orientation and the sweep flag must
    /// therefore be inverted.
    pub flip_sweep: bool,
}

impl Transform {
    /// The identity transform.
    pub const fn identity() -> Self {
        IDENTITY
    }

    /// Builds a transform from the six SVG matrix entries.
    pub const fn new(a: f64, b: f64, c: f64, d: f64, e: f64, f: f64) -> Self {
        Self { a, b, c, d, e, f }
    }

    /// A translation.
    pub const fn translate(tx: f64, ty: f64) -> Self {
        Self::new(1.0, 0.0, 0.0, 1.0, tx, ty)
    }

    /// A scale.
    pub const fn scale(sx: f64, sy: f64) -> Self {
        Self::new(sx, 0.0, 0.0, sy, 0.0, 0.0)
    }

    /// A rotation about the origin, in degrees.
    pub fn rotate(degrees: f64) -> Self {
        let (sin, cos) = degrees.to_radians().sin_cos();
        Self::new(cos, sin, -sin, cos, 0.0, 0.0)
    }

    /// A rotation about `(cx, cy)`, in degrees.
    pub fn rotate_about(degrees: f64, cx: f64, cy: f64) -> Self {
        Self::translate(cx, cy)
            .multiply(Self::rotate(degrees))
            .multiply(Self::translate(-cx, -cy))
    }

    /// A skew of the x axis, in degrees.
    pub fn skew_x(degrees: f64) -> Self {
        Self::new(1.0, 0.0, degrees.to_radians().tan(), 1.0, 0.0, 0.0)
    }

    /// A skew of the y axis, in degrees.
    pub fn skew_y(degrees: f64) -> Self {
        Self::new(1.0, degrees.to_radians().tan(), 0.0, 1.0, 0.0, 0.0)
    }

    /// The matrix determinant `a*d - b*c`.
    pub fn determinant(self) -> f64 {
        self.a * self.d - self.b * self.c
    }

    /// Returns `true` when the transform is exactly the identity.
    pub fn is_identity(self) -> bool {
        self == IDENTITY
    }

    /// Returns `true` when the transform maps axis-aligned lines to
    /// axis-aligned lines, that is when both skew entries are zero.
    pub fn is_axis_aligned(self) -> bool {
        self.b == 0.0 && self.c == 0.0
    }

    /// Returns the transform equivalent to applying `other` first and `self`
    /// second.
    pub fn multiply(self, other: Self) -> Self {
        Self::new(
            self.a * other.a + self.c * other.b,
            self.b * other.a + self.d * other.b,
            self.a * other.c + self.c * other.d,
            self.b * other.c + self.d * other.d,
            self.a * other.e + self.c * other.f + self.e,
            self.b * other.e + self.d * other.f + self.f,
        )
    }

    /// Applies the transform to a point.
    pub fn apply(self, point: Point) -> Point {
        Point::new(
            self.a * point.x + self.c * point.y + self.e,
            self.b * point.x + self.d * point.y + self.f,
        )
    }

    /// The inverse transform, or `None` when the transform is singular.
    ///
    /// A singular transform, such as `scale(0)`, has no inverse; callers
    /// receive `None` rather than a division by zero or a panic. Transforms
    /// with a non-finite determinant are treated as singular.
    pub fn invert(self) -> Option<Self> {
        let determinant = self.determinant();
        if !determinant.is_finite() || determinant == 0.0 {
            return None;
        }
        let inverse = 1.0 / determinant;
        let a = self.d * inverse;
        let b = -self.b * inverse;
        let c = -self.c * inverse;
        let d = self.a * inverse;
        Some(Self::new(
            a,
            b,
            c,
            d,
            -(a * self.e + c * self.f),
            -(b * self.e + d * self.f),
        ))
    }

    /// The bounding box of a rectangle's four transformed corners.
    pub fn transform_rect(self, rect: Rect) -> Rect {
        Rect::from_points(&rect.corners().map(|corner| self.apply(corner))).unwrap_or(Rect::EMPTY)
    }

    /// Rewrites an arc's radii and x-axis rotation for this transform.
    ///
    /// An ellipse mapped by an affine transform is still an ellipse. Writing
    /// the arc's ellipse as `R(rotation) * diag(rx, ry)` acting on the unit
    /// circle, the transformed ellipse is `M * R(rotation) * diag(rx, ry)`,
    /// whose singular value decomposition yields the new radii and rotation.
    /// The sweep flag flips exactly when the transform reverses orientation.
    ///
    /// The result is exact up to floating point rounding: no Bézier
    /// approximation is involved.
    pub fn map_arc(self, rx: f64, ry: f64, rotation: f64) -> MappedArc {
        let (sin, cos) = rotation.to_radians().sin_cos();
        // R(rotation) * diag(rx, ry)
        let r00 = cos * rx;
        let r01 = -sin * ry;
        let r10 = sin * rx;
        let r11 = cos * ry;
        // M * (R * diag), where the linear part of M is [[a, c], [b, d]].
        let m00 = self.a * r00 + self.c * r10;
        let m01 = self.a * r01 + self.c * r11;
        let m10 = self.b * r00 + self.d * r10;
        let m11 = self.b * r01 + self.d * r11;
        // Eigenvalues of M * M^T give the squared radii.
        let e00 = m00 * m00 + m01 * m01;
        let e01 = m00 * m10 + m01 * m11;
        let e11 = m10 * m10 + m11 * m11;
        let trace = e00 + e11;
        let discriminant = ((e00 - e11).powi(2) + 4.0 * e01 * e01).sqrt();
        let first = 0.5 * (trace + discriminant);
        let second = 0.5 * (trace - discriminant);
        // Eigenvector of the larger eigenvalue, which is the direction of the
        // larger radius.
        let axis = if e01 == 0.0 && e00 >= e11 {
            Point::new(1.0, 0.0)
        } else if e01 == 0.0 {
            Point::new(0.0, 1.0)
        } else {
            let candidate = Point::new(e01, first - e00);
            let length = (candidate.x * candidate.x + candidate.y * candidate.y).sqrt();
            if length == 0.0 {
                Point::new(1.0, 0.0)
            } else {
                candidate * (1.0 / length)
            }
        };
        let mut degrees = axis.y.atan2(axis.x).to_degrees();
        // Normalize to (-90, 90] so the same ellipse always serializes alike.
        if degrees > 90.0 {
            degrees -= 180.0;
        } else if degrees <= -90.0 {
            degrees += 180.0;
        }
        MappedArc {
            rx: first.max(0.0).sqrt(),
            ry: second.max(0.0).sqrt(),
            rotation: degrees,
            flip_sweep: m00 * m11 - m01 * m10 < 0.0,
        }
    }
}

/// One entry of a transform list.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TransformOp {
    /// `matrix(a,b,c,d,e,f)`.
    Matrix {
        /// Matrix entry `a`.
        a: f64,
        /// Matrix entry `b`.
        b: f64,
        /// Matrix entry `c`.
        c: f64,
        /// Matrix entry `d`.
        d: f64,
        /// Matrix entry `e`.
        e: f64,
        /// Matrix entry `f`.
        f: f64,
    },
    /// `translate(tx)` or `translate(tx,ty)`.
    Translate {
        /// Horizontal translation.
        tx: f64,
        /// Vertical translation.
        ty: f64,
    },
    /// `scale(sx)` or `scale(sx,sy)`.
    Scale {
        /// Horizontal scale.
        sx: f64,
        /// Vertical scale.
        sy: f64,
    },
    /// `rotate(angle)` or `rotate(angle,cx,cy)`, in degrees.
    Rotate {
        /// Rotation in degrees.
        angle: f64,
        /// Center x, `None` when the one-argument form was written.
        cx: Option<f64>,
        /// Center y, `None` when the one-argument form was written.
        cy: Option<f64>,
    },
    /// `skewX(angle)`, in degrees.
    SkewX {
        /// Skew angle in degrees.
        angle: f64,
    },
    /// `skewY(angle)`, in degrees.
    SkewY {
        /// Skew angle in degrees.
        angle: f64,
    },
}

impl TransformOp {
    /// The function name this entry serializes with.
    pub fn function_name(self) -> &'static str {
        match self {
            Self::Matrix { .. } => "matrix",
            Self::Translate { .. } => "translate",
            Self::Scale { .. } => "scale",
            Self::Rotate { .. } => "rotate",
            Self::SkewX { .. } => "skewX",
            Self::SkewY { .. } => "skewY",
        }
    }

    /// The transform this entry denotes.
    pub fn to_transform(self) -> Transform {
        match self {
            Self::Matrix { a, b, c, d, e, f } => Transform::new(a, b, c, d, e, f),
            Self::Translate { tx, ty } => Transform::translate(tx, ty),
            Self::Scale { sx, sy } => Transform::scale(sx, sy),
            Self::Rotate { angle, cx, cy } => match (cx, cy) {
                (Some(cx), Some(cy)) => Transform::rotate_about(angle, cx, cy),
                _ => Transform::rotate(angle),
            },
            Self::SkewX { angle } => Transform::skew_x(angle),
            Self::SkewY { angle } => Transform::skew_y(angle),
        }
    }
}

impl fmt::Display for TransformOp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use crate::number::format_number as number;
        match self {
            Self::Matrix {
                a,
                b,
                c,
                d,
                e,
                f: f6,
            } => write!(
                f,
                "matrix({},{},{},{},{},{})",
                number(*a),
                number(*b),
                number(*c),
                number(*d),
                number(*e),
                number(*f6)
            ),
            Self::Translate { tx, ty } => {
                if *ty == 0.0 {
                    write!(f, "translate({})", number(*tx))
                } else {
                    write!(f, "translate({},{})", number(*tx), number(*ty))
                }
            }
            Self::Scale { sx, sy } => {
                if sx == sy {
                    write!(f, "scale({})", number(*sx))
                } else {
                    write!(f, "scale({},{})", number(*sx), number(*sy))
                }
            }
            Self::Rotate { angle, cx, cy } => match (cx, cy) {
                (Some(cx), Some(cy)) => write!(
                    f,
                    "rotate({},{},{})",
                    number(*angle),
                    number(*cx),
                    number(*cy)
                ),
                _ => write!(f, "rotate({})", number(*angle)),
            },
            Self::SkewX { angle } => write!(f, "skewX({})", number(*angle)),
            Self::SkewY { angle } => write!(f, "skewY({})", number(*angle)),
        }
    }
}

/// Composes a transform list into a single transform.
///
/// The list is applied in written order, so `translate(1,2) scale(3)` equals
/// `translate(1,2) * scale(3)`. An empty list composes to the identity.
pub fn compose(ops: &[TransformOp]) -> Transform {
    ops.iter().fold(Transform::identity(), |accumulator, op| {
        accumulator.multiply(op.to_transform())
    })
}

/// Formats a transform list canonically, with a single space between entries.
pub fn format_transform_ops(ops: &[TransformOp]) -> String {
    ops.iter()
        .map(std::string::ToString::to_string)
        .collect::<Vec<String>>()
        .join(" ")
}

/// Reason a transform list could not be parsed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransformErrorKind {
    /// A name that is not one of the six transform functions.
    UnknownFunction(String),
    /// A character that cannot start or continue a transform list.
    UnexpectedCharacter(char),
    /// An exponent marker was not followed by any digit.
    UnterminatedNumber,
    /// A number outside the finite `f64` range.
    NumberOutOfRange,
    /// The text ended before the list was complete.
    UnexpectedEndOfInput,
    /// A function was given a number of arguments it does not accept.
    InvalidArgumentCount {
        /// The function name.
        function: String,
        /// How many arguments were present.
        count: usize,
    },
}

/// A transform list error with its byte offset.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("malformed transform list at byte {offset}: {kind}")]
pub struct TransformError {
    /// What went wrong.
    pub kind: TransformErrorKind,
    /// Byte offset inside the transform list text.
    pub offset: usize,
}

impl fmt::Display for TransformErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownFunction(name) => write!(f, "unknown transform function `{name}`"),
            Self::UnexpectedCharacter(character) => {
                write!(f, "unexpected character `{character}`")
            }
            Self::UnterminatedNumber => write!(f, "exponent without digits"),
            Self::NumberOutOfRange => write!(f, "number outside the finite range"),
            Self::UnexpectedEndOfInput => write!(f, "unexpected end of input"),
            Self::InvalidArgumentCount { function, count } => {
                write!(f, "`{function}` does not accept {count} arguments")
            }
        }
    }
}

/// Parses an SVG transform list.
///
/// An empty or whitespace-only list is valid and yields an empty vector, as the
/// grammar's `transforms?` production requires.
pub fn parse_transform_list(input: &str) -> Result<Vec<TransformOp>, TransformError> {
    let bytes = input.as_bytes();
    let mut position = number::skip_whitespace(bytes, 0);
    let mut ops = Vec::new();
    while let Some(&byte) = bytes.get(position) {
        let name_start = position;
        let name_end = name_end(bytes, position);
        if name_end == position {
            return Err(TransformError {
                kind: TransformErrorKind::UnexpectedCharacter(byte as char),
                offset: position,
            });
        }
        let name = match input.get(position..name_end) {
            Some(name) => name,
            None => {
                return Err(TransformError {
                    kind: TransformErrorKind::UnexpectedCharacter(byte as char),
                    offset: position,
                })
            }
        };
        position = number::skip_whitespace(bytes, name_end);
        if bytes.get(position) != Some(&b'(') {
            return Err(TransformError {
                kind: TransformErrorKind::UnexpectedEndOfInput,
                offset: name_end,
            });
        }
        position += 1;
        position = number::skip_whitespace(bytes, position);
        let (arguments, after) = scan_arguments(bytes, position, name, name_start)?;
        position = after;
        let op = build_op(name, &arguments, name_start)?;
        ops.push(op);
        position = number::skip_separator(bytes, position);
    }
    Ok(ops)
}

/// Finds the end of a function name: ASCII letters only.
fn name_end(bytes: &[u8], start: usize) -> usize {
    let mut position = start;
    while bytes.get(position).is_some_and(u8::is_ascii_alphabetic) {
        position += 1;
    }
    position
}

/// The largest number of arguments a transform function accepts.
fn max_arguments(name: &str) -> usize {
    match name {
        "matrix" => 6,
        "rotate" => 3,
        "translate" | "scale" => 2,
        "skewX" | "skewY" => 1,
        _ => 0,
    }
}

/// Scans comma-separated numbers up to a closing parenthesis.
///
/// Angles are read for the functions that take them, so that `rotate(1.5708rad)`
/// and `rotate(90grad)` are accepted.
fn scan_arguments(
    bytes: &[u8],
    start: usize,
    name: &str,
    name_start: usize,
) -> Result<(Vec<f64>, usize), TransformError> {
    let max = max_arguments(name);
    if max == 0 {
        return Err(TransformError {
            kind: TransformErrorKind::UnknownFunction(name.to_string()),
            offset: name_start,
        });
    }
    let angular = matches!(name, "rotate" | "skewX" | "skewY");
    let mut arguments = Vec::new();
    let mut position = start;
    loop {
        if position >= bytes.len() {
            return Err(TransformError {
                kind: TransformErrorKind::UnexpectedEndOfInput,
                offset: position,
            });
        }
        if bytes.get(position) == Some(&b')') {
            position += 1;
            break;
        }
        if arguments.len() == max {
            return Err(TransformError {
                kind: TransformErrorKind::InvalidArgumentCount {
                    function: name.to_string(),
                    count: arguments.len() + 1,
                },
                offset: position,
            });
        }
        let scanned = if angular {
            number::angle(bytes, position)
        } else {
            number::number(bytes, position)
        };
        let (value, after) = scanned.map_err(|(kind, offset)| TransformError {
            kind: map_number_error(bytes, kind, offset),
            offset,
        })?;
        arguments.push(value);
        position = number::skip_separator(bytes, after);
    }
    Ok((arguments, position))
}

/// Builds the operation named `name` from its scanned arguments.
fn build_op(
    name: &str,
    arguments: &[f64],
    name_start: usize,
) -> Result<TransformOp, TransformError> {
    let count = arguments.len();
    let invalid = || TransformError {
        kind: TransformErrorKind::InvalidArgumentCount {
            function: name.to_string(),
            count,
        },
        offset: name_start,
    };
    let argument = |index: usize| arguments.get(index).copied();
    match name {
        "matrix" => {
            if count != 6 {
                return Err(invalid());
            }
            Ok(TransformOp::Matrix {
                a: argument(0).unwrap_or(0.0),
                b: argument(1).unwrap_or(0.0),
                c: argument(2).unwrap_or(0.0),
                d: argument(3).unwrap_or(0.0),
                e: argument(4).unwrap_or(0.0),
                f: argument(5).unwrap_or(0.0),
            })
        }
        "translate" => match count {
            1 => Ok(TransformOp::Translate {
                tx: argument(0).unwrap_or(0.0),
                ty: 0.0,
            }),
            2 => Ok(TransformOp::Translate {
                tx: argument(0).unwrap_or(0.0),
                ty: argument(1).unwrap_or(0.0),
            }),
            _ => Err(invalid()),
        },
        "scale" => match count {
            1 => Ok(TransformOp::Scale {
                sx: argument(0).unwrap_or(0.0),
                sy: argument(0).unwrap_or(0.0),
            }),
            2 => Ok(TransformOp::Scale {
                sx: argument(0).unwrap_or(0.0),
                sy: argument(1).unwrap_or(0.0),
            }),
            _ => Err(invalid()),
        },
        "rotate" => match count {
            1 => Ok(TransformOp::Rotate {
                angle: argument(0).unwrap_or(0.0),
                cx: None,
                cy: None,
            }),
            3 => Ok(TransformOp::Rotate {
                angle: argument(0).unwrap_or(0.0),
                cx: argument(1),
                cy: argument(2),
            }),
            _ => Err(invalid()),
        },
        "skewX" | "skewY" => {
            if count != 1 {
                return Err(invalid());
            }
            let angle = argument(0).unwrap_or(0.0);
            if name == "skewX" {
                Ok(TransformOp::SkewX { angle })
            } else {
                Ok(TransformOp::SkewY { angle })
            }
        }
        _ => Err(TransformError {
            kind: TransformErrorKind::UnknownFunction(name.to_string()),
            offset: name_start,
        }),
    }
}

/// Converts a shared number error into the transform error of the same meaning.
fn map_number_error(bytes: &[u8], kind: NumberError, offset: usize) -> TransformErrorKind {
    match kind {
        NumberError::Missing | NumberError::UnknownUnit => match bytes.get(offset) {
            Some(&byte) => TransformErrorKind::UnexpectedCharacter(byte as char),
            None => TransformErrorKind::UnexpectedEndOfInput,
        },
        NumberError::ExponentWithoutDigits => TransformErrorKind::UnterminatedNumber,
        NumberError::OutOfRange => TransformErrorKind::NumberOutOfRange,
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_transform_list, TransformErrorKind};

    #[test]
    fn truncated_arguments_report_end_of_input() {
        for input in ["translate(", "translate(1", "matrix(1 2 3 4 5", "rotate(1,"] {
            let error = parse_transform_list(input).expect_err("incomplete arguments");
            assert_eq!(error.kind, TransformErrorKind::UnexpectedEndOfInput);
            assert_eq!(error.offset, input.len());
        }
    }

    #[test]
    fn non_ascii_function_name_reports_the_offending_byte() {
        let error = parse_transform_list(" é(1)").expect_err("non-ASCII function");
        assert_eq!(error.kind, TransformErrorKind::UnexpectedCharacter('Ã'));
        assert_eq!(error.offset, 1);
    }
}
