//! SVG model and processing scaffold.

pub mod model {}
pub mod parse {}
pub mod path {}
pub mod transform {}
pub mod coverage {}

#[cfg(test)]
mod tests {
    #[test]
    fn public_modules_are_available() {
        // These imports check the module surface while the modules are empty.
        #[allow(unused_imports)]
        use crate::{coverage, model, parse, path, transform};
    }
}
