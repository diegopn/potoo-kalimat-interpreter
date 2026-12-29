use crate::syntax::{self, Diagnostic, Span};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::io::{self, Write};
use std::rc::Rc;
use std::sync::Arc;

mod builtins;
mod model;
mod runtime;

use builtins::*;
use model::*;
pub use model::{
    ArrayValue, ChannelOperation, DictionaryValue, Execution, Host, LaunchRequest, ObjectReference,
    ObjectValue, RuntimeError, SelectedOperation, Value,
};
pub use runtime::Interpreter;

#[derive(Clone, Debug)]
pub struct Program {
    pub(super) parsed: Arc<syntax::ParsedProgram>,
}

pub fn parse(source: &str) -> Result<Program, Vec<Diagnostic>> {
    syntax::parse(source).map(|parsed| Program {
        parsed: Arc::new(parsed),
    })
}
