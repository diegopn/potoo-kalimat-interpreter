//! A host-driven interpreter for the documented Kalimat reference baseline.
//!
//! The bundled grammar and examples are legacy references, not a formal
//! specification of every current distribution detail. GUI, drawing, file,
//! event, and process effects are delegated to the host.

mod syntax;
pub use syntax::{Diagnostic, Span};

mod implementation {
    use super::syntax;
    use super::{Diagnostic, Span};
    use std::cell::RefCell;
    use std::collections::{HashMap, HashSet};
    use std::fmt;
    use std::io::{self, Write};
    use std::rc::Rc;

    include!("implementation/model.rs");
    include!("implementation/syntax.rs");
    include!("implementation/runtime.rs");
    include!("implementation/builtins.rs");
}

pub use implementation::*;
