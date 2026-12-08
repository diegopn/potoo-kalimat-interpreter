//! A host-driven interpreter for the documented Kalimat reference baseline.
//!
//! The bundled grammar and examples are legacy references, not a formal
//! specification of every current distribution detail. GUI, drawing, file,
//! event, and process effects are delegated to the host.

mod syntax;
pub use syntax::model::{Diagnostic, Span};

mod implementation;
pub use implementation::*;
