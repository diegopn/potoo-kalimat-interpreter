use super::*;

#[derive(Clone, Debug, PartialEq)]
pub(super) enum TokenKind {
    Number(f64),
    String(String),
    Identifier(String),
    Operator(String),
    LeftParen,
    RightParen,
    LeftBracket,
    RightBracket,
    LeftBrace,
    RightBrace,
    Comma,
    Colon,
}

#[derive(Clone, Debug)]
pub(super) struct Token {
    pub(super) kind: TokenKind,
    pub(super) column: usize,
}

fn decimal_digit(character: char) -> Option<char> {
    match character {
        '0'..='9' => Some(character),
        '٠'..='٩' => char::from_u32('0' as u32 + character as u32 - '٠' as u32),
        '۰'..='۹' => char::from_u32('0' as u32 + character as u32 - '۰' as u32),
        _ => None,
    }
}

pub(super) fn tokenize(line: usize, source: &str) -> Result<Vec<Token>, Vec<Diagnostic>> {
    let mut tokens = Vec::new();
    let mut at = 0;
    let mut column = 1;
    while at < source.len() {
        let ch = source[at..]
            .chars()
            .next()
            .expect("byte offset must point to a character boundary");
        let token_column = column;
        if ch.is_whitespace() {
            at += ch.len_utf8();
            column += 1;
            continue;
        }
        let kind = match ch {
            '(' => Some(TokenKind::LeftParen),
            ')' => Some(TokenKind::RightParen),
            '[' => Some(TokenKind::LeftBracket),
            ']' => Some(TokenKind::RightBracket),
            '{' => Some(TokenKind::LeftBrace),
            '}' => Some(TokenKind::RightBrace),
            ',' | '،' => Some(TokenKind::Comma),
            ':' => Some(TokenKind::Colon),
            '"' | '\'' => {
                let quote = ch;
                at += ch.len_utf8();
                column += 1;
                let content_start = at;
                let mut segment_start = at;
                let mut value: Option<String> = None;
                let mut closed = false;
                while at < source.len() {
                    let current = source[at..]
                        .chars()
                        .next()
                        .expect("byte offset must point to a character boundary");
                    if current == quote {
                        at += current.len_utf8();
                        column += 1;
                        closed = true;
                        break;
                    }
                    if current == '\\' {
                        value
                            .get_or_insert_with(String::new)
                            .push_str(&source[segment_start..at]);
                        at += current.len_utf8();
                        column += 1;
                        let Some(escaped) = source[at..].chars().next() else {
                            value
                                .as_mut()
                                .expect("escape initializes the string")
                                .push('\\');
                            segment_start = at;
                            break;
                        };
                        value.as_mut().expect("escape initializes the string").push(
                            match escaped {
                                'n' => '\n',
                                'r' => '\r',
                                't' => '\t',
                                other => other,
                            },
                        );
                        at += escaped.len_utf8();
                        column += 1;
                        segment_start = at;
                    } else {
                        at += current.len_utf8();
                        column += 1;
                    }
                }
                if !closed {
                    return Err(vec![diagnostic(line, token_column, "unterminated string")]);
                }
                let value = match value {
                    Some(mut value) => {
                        value.push_str(&source[segment_start..at - quote.len_utf8()]);
                        value
                    }
                    None => source[content_start..at - quote.len_utf8()].to_owned(),
                };
                Some(TokenKind::String(value))
            }
            '+' | '-' | '−' | '*' | '/' | '×' | '÷' | '=' | '<' | '>' | '!' => {
                let mut op = if ch == '−' {
                    "-".to_owned()
                } else {
                    ch.to_string()
                };
                at += ch.len_utf8();
                column += 1;
                let next = source[at..].chars().next();
                if next.is_some_and(|next| {
                    (ch == '<' && matches!(next, '>' | '='))
                        || (ch == '>' && next == '=')
                        || (ch == '!' && next == '=')
                        || (ch == '=' && next == '>')
                }) {
                    let next = next.expect("paired operator has a following character");
                    op.push(next);
                    at += next.len_utf8();
                    column += 1;
                }
                Some(TokenKind::Operator(op))
            }
            c if decimal_digit(c).is_some() => {
                let start = at;
                while let Some(next) = source[at..].chars().next() {
                    let is_decimal = matches!(next, '.' | '٫')
                        && source[at + next.len_utf8()..]
                            .chars()
                            .next()
                            .and_then(decimal_digit)
                            .is_some();
                    if decimal_digit(next).is_none() && !is_decimal {
                        break;
                    }
                    at += next.len_utf8();
                    column += 1;
                }
                let normalized: String = source[start..at]
                    .chars()
                    .map(|c| decimal_digit(c).unwrap_or(if c == '٫' { '.' } else { c }))
                    .collect();
                let value = normalized
                    .parse::<f64>()
                    .ok()
                    .filter(|value| value.is_finite())
                    .ok_or_else(|| {
                        vec![diagnostic(
                            line,
                            token_column,
                            "invalid or non-finite number",
                        )]
                    })?;
                Some(TokenKind::Number(value))
            }
            '$' => {
                at += ch.len_utf8();
                column += 1;
                Some(TokenKind::Identifier("$".to_owned()))
            }
            c if c.is_alphanumeric() || c == '_' => {
                let start = at;
                while at < source.len() {
                    let next = source[at..]
                        .chars()
                        .next()
                        .expect("byte offset must point to a character boundary");
                    if next.is_alphanumeric() || next == '_' || next == '.' {
                        at += next.len_utf8();
                        column += 1;
                    } else {
                        break;
                    }
                }
                Some(TokenKind::Identifier(source[start..at].to_owned()))
            }
            _ => {
                return Err(vec![diagnostic(
                    line,
                    token_column,
                    format!("unsupported character `{ch}`"),
                )]);
            }
        };
        if let Some(kind) = kind {
            if matches!(
                &kind,
                TokenKind::LeftParen
                    | TokenKind::RightParen
                    | TokenKind::LeftBracket
                    | TokenKind::RightBracket
                    | TokenKind::LeftBrace
                    | TokenKind::RightBrace
                    | TokenKind::Comma
                    | TokenKind::Colon
            ) {
                at += ch.len_utf8();
                column += 1;
            }
            tokens.push(Token {
                kind,
                column: token_column,
            });
        }
    }
    Ok(tokens)
}

#[cfg(test)]
mod tests {
    use super::{TokenKind, tokenize};

    #[test]
    fn token_columns_count_unicode_scalars_and_string_escapes_decode() {
        let tokens = tokenize(1, "\"أ🙂\\n\" + 1").expect("expression should tokenize");

        assert_eq!(tokens[0].column, 1);
        assert_eq!(tokens[0].kind, TokenKind::String("أ🙂\n".to_owned()));
        assert_eq!(tokens[1].column, 8);
        assert_eq!(tokens[1].kind, TokenKind::Operator("+".to_owned()));
        assert_eq!(tokens[2].column, 10);
        assert_eq!(tokens[2].kind, TokenKind::Number(1.0));
    }

    #[test]
    fn multiple_string_escapes_keep_the_segments_between_them() {
        let tokens = tokenize(1, "\"before\\nmid\\tend\"").expect("expression should tokenize");

        assert_eq!(
            tokens[0].kind,
            TokenKind::String("before\nmid\tend".to_owned())
        );
    }

    #[test]
    fn dollar_field_separator_is_consumed_as_a_token() {
        let tokens = tokenize(1, "value $ object").expect("field access should tokenize");

        assert_eq!(tokens.len(), 3);
        assert_eq!(tokens[1].kind, TokenKind::Identifier("$".to_owned()));
    }
}
