use super::expression::diagnostic;
use super::*;
use std::sync::Arc;

mod blocks;
mod control;
mod declarations;
mod helpers;
mod statements;

use helpers::*;

#[derive(Clone, Debug)]
struct SourceLine {
    number: usize,
    column: usize,
    text: String,
}

pub fn parse(source: &str) -> Result<ParsedProgram, Vec<Diagnostic>> {
    Parser::new(source).parse_program()
}

fn trim_source_line(source: &str) -> &str {
    let bytes = source.as_bytes();
    let has_ascii_whitespace_at_edge = bytes.first().is_some_and(|byte| byte.is_ascii_whitespace())
        || bytes.last().is_some_and(|byte| byte.is_ascii_whitespace());

    if has_ascii_whitespace_at_edge {
        source.trim_ascii().trim()
    } else {
        source.trim()
    }
}

#[cfg(test)]
mod whitespace_tests {
    use super::trim_source_line;

    #[test]
    fn line_trimming_matches_unicode_whitespace_semantics() {
        for source in [
            " \tНАЧАЛО \r\n",
            "\u{2003}НАЧАЛО\u{00a0}",
            " \u{2003}НАЧАЛО\u{00a0}\t",
            "\u{2003} \t",
        ] {
            assert_eq!(trim_source_line(source), source.trim());
        }
    }
}

struct Parser {
    lines: Vec<SourceLine>,
    at: usize,
    statement_depth: usize,
    main: Vec<Stmt>,
    procedures: HashMap<String, Procedure>,
    functions: HashMap<String, Procedure>,
    classes: HashMap<String, ClassDef>,
    methods: Vec<MethodDef>,
    units: Vec<String>,
    unit_globals: Vec<Stmt>,
    in_unit: bool,
}

impl Parser {
    fn new(source: &str) -> Self {
        let lines = source
            .lines()
            .enumerate()
            .filter_map(|(index, line)| {
                let trimmed = trim_source_line(strip_line_comment(line));
                (!trimmed.is_empty()).then(|| SourceLine {
                    number: index + 1,
                    column: line[..(trimmed.as_ptr() as usize - line.as_ptr() as usize)]
                        .chars()
                        .count()
                        + 1,
                    text: trimmed.to_owned(),
                })
            })
            .collect();
        Self {
            lines,
            at: 0,
            statement_depth: 0,
            main: Vec::new(),
            procedures: HashMap::new(),
            functions: HashMap::new(),
            classes: HashMap::new(),
            methods: Vec::new(),
            units: Vec::new(),
            unit_globals: Vec::new(),
            in_unit: false,
        }
    }

    fn parse_program(mut self) -> Result<ParsedProgram, Vec<Diagnostic>> {
        while let Some(line) = self.current().cloned() {
            let lower = line.text.to_lowercase();
            if starts_any(&lower, &["إجراء ", "proc "]) {
                let (name, procedure) = self.parse_procedure(false)?;
                if self.functions.contains_key(&name) {
                    return Err(vec![diagnostic(
                        line.number,
                        line.column,
                        format!("duplicate definition `{name}`"),
                    )]);
                }
                insert_unique(&mut self.procedures, name, procedure, &line)?;
            } else if starts_any(&lower, &["دالة ", "func "]) {
                let (name, function) = self.parse_procedure(true)?;
                if self.procedures.contains_key(&name) {
                    return Err(vec![diagnostic(
                        line.number,
                        line.column,
                        format!("duplicate definition `{name}`"),
                    )]);
                }
                insert_unique(&mut self.functions, name, function, &line)?;
            } else if starts_any(&lower, &["فصيلة ", "class "]) {
                let (name, class) = self.parse_class()?;
                insert_unique(&mut self.classes, name, class, &line)?;
            } else if starts_any(&lower, &["استجابة ", "رد ", "response ", "reply "]) {
                let method = self.parse_method()?;
                if self.methods.iter().any(|existing| {
                    existing.class_name == method.class_name && existing.name == method.name
                }) {
                    return Err(vec![diagnostic(
                        method.span.line,
                        method.span.column,
                        format!("duplicate method `{}`", method.name),
                    )]);
                }
                self.methods.push(method);
            } else if starts_any(&lower, &["وحدة ", "unit "]) {
                self.in_unit = true;
                self.at += 1;
            } else {
                let statement = self.parse_statement()?;
                if let StmtKind::UseUnit(name) = &statement.kind {
                    self.units.push(name.clone());
                } else if self.in_unit {
                    self.unit_globals.push(statement);
                } else {
                    self.main.push(statement);
                }
            }
        }
        blocks::validate_labels(&self.main)?;
        blocks::validate_labels(&self.unit_globals)?;
        Ok(ParsedProgram {
            main: Arc::new(self.main),
            unit_globals: Arc::new(self.unit_globals),
            procedures: self.procedures,
            functions: self.functions,
            classes: self.classes,
            methods: self.methods,
            units: self.units,
        })
    }

    fn current(&self) -> Option<&SourceLine> {
        self.lines.get(self.at)
    }

    fn line_span(line: &SourceLine) -> Span {
        Span {
            line: line.number,
            column: line.column,
        }
    }
}

pub(super) fn matching_delimiter(
    source: &str,
    open: usize,
    opener: char,
    closer: char,
) -> Option<usize> {
    let mut depth = 0usize;
    let mut quote = None;
    let mut escaped = false;
    for (offset, ch) in source[open..].char_indices() {
        if let Some(active) = quote {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == active {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            value if value == opener => depth += 1,
            value if value == closer => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(open + offset);
                }
            }
            _ => {}
        }
    }
    None
}

fn strip_line_comment(source: &str) -> &str {
    let mut quote = None;
    let mut escaped = false;
    for (index, ch) in source.char_indices() {
        if let Some(active) = quote {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == active {
                quote = None;
            }
        } else if ch == '"' || ch == '\'' {
            quote = Some(ch);
        } else if source[index..].starts_with("--") {
            return &source[..index];
        }
    }
    source
}
