use super::*;

pub(super) fn insert_unique<T>(
    map: &mut HashMap<String, T>,
    name: String,
    value: T,
    line: usize,
) -> Result<(), Vec<Diagnostic>> {
    if map.insert(name.clone(), value).is_some() {
        Err(vec![diagnostic(
            line,
            1,
            format!("duplicate definition `{name}`"),
        )])
    } else {
        Ok(())
    }
}

pub(super) fn starts_any(source: &str, prefixes: &[&str]) -> bool {
    prefixes
        .iter()
        .any(|prefix| source.starts_with(&prefix.to_lowercase()))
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
            _ if ch == delimiter && depth == 0 => {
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
                    .is_some_and(char::is_whitespace);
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

pub(super) fn parse_string_literal(line: usize, source: &str) -> Result<String, Vec<Diagnostic>> {
    let trimmed = source.trim();
    let mut chars = trimmed.chars();
    let quote = chars
        .next()
        .filter(|ch| *ch == '"' || *ch == '\'')
        .ok_or_else(|| vec![diagnostic(line, 1, "expected quoted string")])?;
    if !trimmed.ends_with(quote) || trimmed.len() < quote.len_utf8() * 2 {
        return Err(vec![diagnostic(line, 1, "unterminated string")]);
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
        .map(|part| parse_expression(line, part.trim()))
        .collect()
}

pub(super) fn parse_header_call(
    line: usize,
    source: &str,
) -> Result<(String, Vec<String>), Vec<Diagnostic>> {
    let source = source.trim().trim_end_matches(':').trim();
    let open = source
        .find('(')
        .ok_or_else(|| vec![diagnostic(line, 1, "expected parameter list")])?;
    let close = matching_close(source, open)
        .ok_or_else(|| vec![diagnostic(line, open + 1, "expected `)`")])?;
    if !source[close + 1..].trim().is_empty() {
        return Err(vec![diagnostic(
            line,
            close + 2,
            "unexpected text after parameter list",
        )]);
    }
    let name = source[..open].trim().to_owned();
    if name.is_empty() {
        return Err(vec![diagnostic(line, 1, "expected name")]);
    }
    let mut parameters = Vec::new();
    for part in split_top_level(&source[open + 1..close], ',') {
        let parameter = part.trim();
        if parameter.is_empty() {
            continue;
        }
        if parameters.iter().any(|existing| existing == parameter) {
            return Err(vec![diagnostic(line, open + 2, "duplicate parameter")]);
        }
        parameters.push(parameter.to_owned());
    }
    Ok((name, parameters))
}

pub(super) fn parse_call_expression(
    line: usize,
    source: &str,
) -> Result<(String, Vec<Expr>), Vec<Diagnostic>> {
    let source = source.trim().trim_end_matches(':').trim();
    let open = source
        .find('(')
        .ok_or_else(|| vec![diagnostic(line, 1, "expected call argument list")])?;
    let close = matching_close(source, open)
        .ok_or_else(|| vec![diagnostic(line, open + 1, "expected `)`")])?;
    if !source[close + 1..].trim().is_empty() {
        return Err(vec![diagnostic(
            line,
            close + 2,
            "unexpected text after call",
        )]);
    }
    let name = source[..open].trim().to_owned();
    if name.is_empty() {
        return Err(vec![diagnostic(line, 1, "expected call name")]);
    }
    let args = parse_expression_list(line, &source[open + 1..close])?;
    Ok((name, args))
}

pub(super) fn parse_target(line: usize, source: &str) -> Result<Target, Vec<Diagnostic>> {
    let source = source.trim();
    let span = Span { line, column: 1 };
    if source.contains('[') {
        let expression = parse_expression(line, source)?;
        if let ExprKind::Index { object, indices } = expression.kind {
            return Ok(Target {
                span,
                kind: TargetKind::Index {
                    object: *object,
                    indices,
                },
            });
        }
        return Err(vec![diagnostic(
            line,
            1,
            "expected an indexed assignment target",
        )]);
    }
    if let Some((field, object)) = source.split_once(" $ ") {
        return Ok(Target {
            span,
            kind: TargetKind::Field {
                object: parse_expression(line, object.trim())?,
                name: field.trim().to_owned(),
            },
        });
    }
    let words: Vec<_> = source.split_whitespace().collect();
    if words.len() == 2 && words[0] != "$" {
        return Ok(Target {
            span,
            kind: TargetKind::Field {
                object: parse_expression(line, words[1])?,
                name: words[0].to_owned(),
            },
        });
    }
    if words.len() == 3 && words[1] == "$" {
        return Ok(Target {
            span,
            kind: TargetKind::Field {
                object: parse_expression(line, words[2])?,
                name: words[0].to_owned(),
            },
        });
    }
    if source.is_empty() || source.contains(char::is_whitespace) {
        return Err(vec![diagnostic(line, 1, "invalid assignment target")]);
    }
    Ok(Target {
        span,
        kind: TargetKind::Variable(source.to_owned()),
    })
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
