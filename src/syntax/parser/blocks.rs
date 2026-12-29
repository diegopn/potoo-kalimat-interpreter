use super::*;

impl Parser {
    pub(super) fn parse_block(
        &mut self,
        terminators: &[&str],
    ) -> Result<Vec<Stmt>, Vec<Diagnostic>> {
        let mut statements = Vec::new();
        while let Some(line) = self.current() {
            if matches_word(&line.text, terminators) {
                validate_labels(&statements)?;
                return Ok(statements);
            }
            statements.push(self.parse_statement()?);
        }
        let (line, column) = self
            .lines
            .last()
            .map_or((1, 1), |line| (line.number, line.column));
        Err(vec![diagnostic(
            line,
            column,
            format!("missing `{}`", terminators[0]),
        )])
    }

    pub(super) fn consume_terminator(
        &mut self,
        terminators: &[&str],
        fallback_line: usize,
    ) -> Result<(), Vec<Diagnostic>> {
        let Some(line) = self.current() else {
            return Err(vec![diagnostic(
                fallback_line,
                1,
                format!("missing `{}`", terminators[0]),
            )]);
        };
        if !matches_word(&line.text, terminators) {
            return Err(vec![diagnostic(
                line.number,
                line.column,
                format!("expected `{}`", terminators[0]),
            )]);
        }
        self.at += 1;
        Ok(())
    }
}

pub(super) fn validate_labels(statements: &[Stmt]) -> Result<(), Vec<Diagnostic>> {
    let mut labels = std::collections::HashSet::new();
    for statement in statements {
        if let StmtKind::Label(name) = &statement.kind
            && !labels.insert(name)
        {
            return Err(vec![diagnostic(
                statement.span.line,
                statement.span.column,
                format!("duplicate label `{name}`"),
            )]);
        }
    }
    Ok(())
}
