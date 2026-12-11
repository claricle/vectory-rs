//! Vector Image Model scaffold.

pub mod model {}
pub mod capability {}
pub mod ledger {}

#[cfg(test)]
mod tests {
    #[test]
    fn public_modules_are_available() {
        // These imports check the module surface while the modules are empty.
        #[allow(unused_imports)]
        use crate::{capability, ledger, model};
    }
}
