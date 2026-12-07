use super::*;

mod lexer;
mod parser;

use lexer::*;

pub(super) fn parse_expression(line: usize, source: &str) -> Result<Expr, Vec<Diagnostic>> {
    parser::parse_expression(line, source)
}

pub(super) fn matching_close(source: &str, open: usize) -> Option<usize> {
    parser::matching_close(source, open)
}

pub(super) fn diagnostic(line: usize, column: usize, message: impl Into<String>) -> Diagnostic {
    parser::diagnostic(line, column, message)
}
