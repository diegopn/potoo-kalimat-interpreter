use super::*;

pub(super) fn insert_unique<T>(
    map: &mut HashMap<String, T>,
    name: String,
    value: T,
    span: Span,
) -> Result<(), Vec<Diagnostic>> {
    if map.insert(name.clone(), value).is_some() {
        Err(vec![diagnostic(
            span.line,
            span.column,
            format!("duplicate definition `{name}`"),
        )])
    } else {
        Ok(())
    }
}

pub(super) fn starts_any(source: &str, prefixes: &[&str]) -> bool {
    // Both source and the command literals are already lowercase.
    prefixes.iter().any(|prefix| source.starts_with(prefix))
}

pub(super) fn matches_word(source: &str, words: &[&str]) -> bool {
    words
        .iter()
        .any(|word| source.trim().eq_ignore_ascii_case(word))
}

pub(super) fn strip_keyword<'a>(source: &'a str, keywords: &[&str]) -> &'a str {
    let trimmed = source.trim_start();
    for keyword in keywords {
        if trimmed
            .get(..keyword.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(keyword))
        {
            return trimmed[keyword.len()..].trim_start();
        }
    }
    trimmed
}

pub(super) fn split_first_word(source: &str) -> (&str, &str) {
    source
        .find(char::is_whitespace)
        .map(|at| (&source[..at], source[at..].trim_start()))
        .unwrap_or((source, ""))
}

pub(super) fn split_once_top_level(source: &str, delimiter: char) -> Option<(&str, &str)> {
    let mut depth = 0usize;
    let mut quoted = None;
    let mut escaped = false;
    for (at, ch) in source.char_indices() {
        if let Some(quote) = quoted {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == quote {
                quoted = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quoted = Some(ch),
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            _ if (ch == delimiter || (delimiter == ',' && ch == '،')) && depth == 0 => {
                return Some((&source[..at], &source[at + ch.len_utf8()..]));
            }
            _ => {}
        }
    }
    None
}

pub(super) fn split_top_level(source: &str, delimiter: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut depth = 0usize;
    let mut quoted = None;
    let mut escaped = false;
    for (at, ch) in source.char_indices() {
        if let Some(quote) = quoted {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == quote {
                quoted = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quoted = Some(ch),
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            _ if (ch == delimiter || (delimiter == ',' && ch == '،')) && depth == 0 => {
                parts.push(&source[start..at]);
                start = at + ch.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(&source[start..]);
    parts
}

pub(super) fn split_word_top_level<'a>(source: &'a str, word: &str) -> Option<(&'a str, &'a str)> {
    let lower = source.to_lowercase();
    let needle = word.to_lowercase();
    let mut depth = 0usize;
    let mut quoted = None;
    let mut escaped = false;
    for (at, ch) in source.char_indices() {
        if let Some(quote) = quoted {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == quote {
                quoted = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quoted = Some(ch),
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            _ => {}
        }
        if depth == 0
            && lower
                .get(at..at + needle.len())
                .is_some_and(|part| part == needle)
        {
            let before = at == 0
                || source[..at]
                    .chars()
                    .next_back()
                    .is_some_and(char::is_whitespace);
            let end = at + needle.len();
            let after = end == source.len()
                || source[end..]
                    .chars()
                    .next()
                    .is_some_and(|character| character.is_whitespace() || character == ':');
            if before && after {
                return Some((&source[..at], &source[end..]));
            }
        }
    }
    None
}

pub(super) fn strip_ellipsis(source: &str) -> (&str, bool) {
    source
        .strip_suffix("...")
        .map(|text| (text.trim_end(), false))
        .unwrap_or((source, true))
}

pub(super) fn strip_branch_marker(source: &str) -> &str {
    let source = source.trim_end_matches(':').trim();
    if let Some((channel, marker)) = source.rsplit_once(':') {
        if marker.trim().parse::<usize>().is_ok() {
            return channel.trim_end();
        }
    }
    source
}

pub(super) fn starts_with_quote(source: &str) -> bool {
    source.starts_with('"') || source.starts_with('\'')
}

pub(super) fn parse_string_literal(
    line: &SourceLine,
    source: &str,
) -> Result<String, Vec<Diagnostic>> {
    let trimmed = source.trim();
    let mut chars = trimmed.chars();
    let quote = chars
        .next()
        .filter(|ch| *ch == '"' || *ch == '\'')
        .ok_or_else(|| vec![diagnostic_in(line, trimmed, "expected quoted string")])?;
    if !trimmed.ends_with(quote) || trimmed.len() < quote.len_utf8() * 2 {
        return Err(vec![diagnostic_in(line, trimmed, "unterminated string")]);
    }
    let inner = &trimmed[quote.len_utf8()..trimmed.len() - quote.len_utf8()];
    let mut result = String::new();
    let mut escaped = false;
    for ch in inner.chars() {
        if escaped {
            result.push(match ch {
                'n' => '\n',
                'r' => '\r',
                't' => '\t',
                other => other,
            });
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else {
            result.push(ch);
        }
    }
    if escaped {
        result.push('\\');
    }
    Ok(result)
}

pub(super) fn parse_expression_list(
    line: usize,
    source: &str,
) -> Result<Vec<Expr>, Vec<Diagnostic>> {
    if source.trim().is_empty() {
        return Ok(Vec::new());
    }
    split_top_level(source, ',')
        .into_iter()
        .map(|part| {
            let part = part.trim();
            let offset = source[..part.as_ptr() as usize - source.as_ptr() as usize]
                .chars()
                .count();
            shift_expression_result(parse_expression(line, part), offset)
        })
        .collect()
}

pub(super) fn parse_header_call(
    line: &SourceLine,
    fragment: &str,
) -> Result<(String, Vec<String>), Vec<Diagnostic>> {
    let source = fragment.trim().trim_end_matches(':').trim();
    let open = source
        .find('(')
        .ok_or_else(|| vec![diagnostic_in(line, source, "expected parameter list")])?;
    let close = matching_close(source, open)
        .ok_or_else(|| vec![diagnostic_in(line, &source[open..], "expected `)`")])?;
    let trailing = source[close + 1..].trim_start();
    if !trailing.is_empty() {
        return Err(vec![diagnostic_in(
            line,
            trailing,
            "unexpected text after parameter list",
        )]);
    }
    let name = source[..open].trim();
    if !is_identifier(name) {
        return Err(vec![diagnostic_in(line, name, "invalid name")]);
    }
    let mut parameters = Vec::new();
    let list = &source[open + 1..close];
    if list.trim().is_empty() {
        return Ok((name.to_owned(), parameters));
    }
    for part in split_top_level(list, ',') {
        let parameter = part.trim();
        if !is_identifier(parameter) {
            return Err(vec![diagnostic_in(
                line,
                parameter,
                "invalid or empty parameter",
            )]);
        }
        if parameters.iter().any(|existing| existing == parameter) {
            return Err(vec![diagnostic_in(line, parameter, "duplicate parameter")]);
        }
        parameters.push(parameter.to_owned());
    }
    Ok((name.to_owned(), parameters))
}

pub(super) fn parse_call_expression(
    line: &SourceLine,
    fragment: &str,
) -> Result<(String, Vec<Expr>), Vec<Diagnostic>> {
    let source = fragment.trim().trim_end_matches(':').trim();
    let open = source
        .find('(')
        .ok_or_else(|| vec![diagnostic_in(line, source, "expected call argument list")])?;
    let close = matching_close(source, open)
        .ok_or_else(|| vec![diagnostic_in(line, &source[open..], "expected `)`")])?;
    let trailing = source[close + 1..].trim_start();
    if !trailing.is_empty() {
        return Err(vec![diagnostic_in(
            line,
            trailing,
            "unexpected text after call",
        )]);
    }
    let name = source[..open].trim();
    if name.is_empty() {
        return Err(vec![diagnostic_in(line, name, "expected call name")]);
    }
    let args = parse_expression_list_in(line, &source[open + 1..close])?;
    Ok((name.to_owned(), args))
}

pub(super) fn parse_target_in(
    line: &SourceLine,
    fragment: &str,
) -> Result<Target, Vec<Diagnostic>> {
    let source = fragment.trim();
    let span = Span {
        line: line.number,
        column: source_offset(line, source) + 1,
    };
    if source.contains('[') {
        let expression = parse_expression_in(line, source)?;
        if let ExprKind::Index { object, indices } = expression.kind {
            return Ok(Target {
                span,
                kind: TargetKind::Index {
                    object: *object,
                    indices,
                },
            });
        }
        return Err(vec![diagnostic_in(
            line,
            source,
            "expected an indexed assignment target",
        )]);
    }
    if let Some((field, object)) = source.split_once(" $ ") {
        return Ok(Target {
            span,
            kind: TargetKind::Field {
                object: parse_expression_in(line, object.trim())?,
                name: field.trim().to_owned(),
            },
        });
    }
    let words: Vec<_> = source.split_whitespace().collect();
    if words.len() == 2 && words[0] != "$" {
        return Ok(Target {
            span,
            kind: TargetKind::Field {
                object: parse_expression_in(line, words[1])?,
                name: words[0].to_owned(),
            },
        });
    }
    if words.len() == 3 && words[1] == "$" {
        return Ok(Target {
            span,
            kind: TargetKind::Field {
                object: parse_expression_in(line, words[2])?,
                name: words[0].to_owned(),
            },
        });
    }
    if !is_identifier(source) {
        return Err(vec![diagnostic_in(
            line,
            source,
            "invalid assignment target",
        )]);
    }
    Ok(Target {
        span,
        kind: TargetKind::Variable(source.to_owned()),
    })
}

fn is_identifier(source: &str) -> bool {
    let mut characters = source.chars();
    characters
        .next()
        .is_some_and(|first| first.is_alphabetic() || first == '_')
        && characters
            .all(|character| character.is_alphanumeric() || character == '_' || character == '.')
}

pub(super) fn find_assignment(source: &str) -> Option<usize> {
    let mut depth = 0usize;
    let mut quote = None;
    let mut escaped = false;
    for (at, ch) in source.char_indices() {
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
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            '=' if depth == 0 => {
                let before = source[..at].chars().next_back();
                let after = source[at + 1..].chars().next();
                if !matches!(before, Some('<' | '>' | '='))
                    && after != Some('=')
                    && after != Some('>')
                {
                    return Some(at);
                }
            }
            _ => {}
        }
    }
    None
}

fn source_offset(source: &SourceLine, fragment: &str) -> usize {
    let start = source.text.as_ptr() as usize;
    let offset = (fragment.as_ptr() as usize)
        .checked_sub(start)
        .filter(|offset| *offset <= source.text.len() && source.text.is_char_boundary(*offset))
        .or_else(|| source.text.find(fragment))
        .unwrap_or(0);
    source.column - 1 + source.text[..offset].chars().count()
}

pub(super) fn diagnostic_in(
    line: &SourceLine,
    fragment: &str,
    message: impl Into<String>,
) -> Diagnostic {
    diagnostic(line.number, source_offset(line, fragment) + 1, message)
}

fn shift_expression(expression: &mut Expr, offset: usize) {
    expression.span.column += offset;
    match &mut expression.kind {
        ExprKind::Array(items)
        | ExprKind::Call {
            arguments: items, ..
        } => {
            for item in items {
                shift_expression(item, offset);
            }
        }
        ExprKind::Dictionary(entries) => {
            for (key, value) in entries {
                shift_expression(key, offset);
                shift_expression(value, offset);
            }
        }
        ExprKind::Unary { value, .. } | ExprKind::Field { object: value, .. } => {
            shift_expression(value, offset)
        }
        ExprKind::Binary { left, right, .. } => {
            shift_expression(left, offset);
            shift_expression(right, offset);
        }
        ExprKind::Index { object, indices } => {
            shift_expression(object, offset);
            for index in indices {
                shift_expression(index, offset);
            }
        }
        ExprKind::MethodCall {
            object, arguments, ..
        } => {
            shift_expression(object, offset);
            for argument in arguments {
                shift_expression(argument, offset);
            }
        }
        _ => {}
    }
}

fn shift_expression_result(
    mut result: Result<Expr, Vec<Diagnostic>>,
    offset: usize,
) -> Result<Expr, Vec<Diagnostic>> {
    match &mut result {
        Ok(expression) => shift_expression(expression, offset),
        Err(diagnostics) => {
            for diagnostic in diagnostics {
                diagnostic.span.column += offset;
            }
        }
    }
    result
}

pub(super) fn parse_expression_in(
    source: &SourceLine,
    fragment: &str,
) -> Result<Expr, Vec<Diagnostic>> {
    shift_expression_result(
        parse_expression(source.number, fragment),
        source_offset(source, fragment),
    )
}

pub(super) fn parse_expression_list_in(
    source: &SourceLine,
    fragment: &str,
) -> Result<Vec<Expr>, Vec<Diagnostic>> {
    let offset = source_offset(source, fragment);
    match parse_expression_list(source.number, fragment) {
        Ok(mut expressions) => {
            for expression in &mut expressions {
                shift_expression(expression, offset);
            }
            Ok(expressions)
        }
        Err(mut diagnostics) => {
            for diagnostic in &mut diagnostics {
                diagnostic.span.column += offset;
            }
            Err(diagnostics)
        }
    }
}
