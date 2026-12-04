#[derive(Clone, Debug, PartialEq)]
enum TokenKind {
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
struct Token {
    kind: TokenKind,
    column: usize,
}

fn parse_expression(line: usize, source: &str) -> Result<Expr, Vec<Diagnostic>> {
    let tokens = tokenize(line, source)?;
    let mut parser = ExprParser {
        tokens,
        at: 0,
        line,
    };
    let expression = parser.parse_or()?;
    if let Some(token) = parser.peek() {
        return Err(vec![diagnostic(
            line,
            token.column,
            "unexpected token after expression",
        )]);
    }
    Ok(expression)
}

fn tokenize(line: usize, source: &str) -> Result<Vec<Token>, Vec<Diagnostic>> {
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
                        value
                            .as_mut()
                            .expect("escape initializes the string")
                            .push(match escaped {
                            'n' => '\n',
                            'r' => '\r',
                            't' => '\t',
                            other => other,
                        });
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
                })
                {
                    let next = next.expect("paired operator has a following character");
                    op.push(next);
                    at += next.len_utf8();
                    column += 1;
                }
                Some(TokenKind::Operator(op))
            }
            c if c.is_ascii_digit() => {
                let start = at;
                while at < source.len() {
                    let byte = source.as_bytes()[at];
                    if byte.is_ascii_digit()
                        || (byte == b'.'
                            && source
                                .as_bytes()
                                .get(at + 1)
                                .is_some_and(u8::is_ascii_digit))
                    {
                        at += 1;
                        column += 1;
                    } else {
                        break;
                    }
                }
                let value = source[start..at]
                    .parse::<f64>()
                    .map_err(|_| vec![diagnostic(line, token_column, "invalid number")])?;
                Some(TokenKind::Number(value))
            }
            c if c.is_alphanumeric() || c == '_' || c == '$' => {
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
        let tokens = tokenize(1, "\"before\\nmid\\tend\"")
            .expect("expression should tokenize");

        assert_eq!(
            tokens[0].kind,
            TokenKind::String("before\nmid\tend".to_owned())
        );
    }
}

struct ExprParser {
    tokens: Vec<Token>,
    at: usize,
    line: usize,
}

impl ExprParser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.at)
    }
    fn take(&mut self) -> Option<Token> {
        let token = self.tokens.get(self.at).cloned();
        self.at += usize::from(token.is_some());
        token
    }
    fn operator(&self) -> Option<String> {
        match &self.peek()?.kind {
            TokenKind::Operator(op) => Some(op.to_lowercase()),
            TokenKind::Identifier(word) => Some(word.to_lowercase()),
            _ => None,
        }
    }
    fn consume_one_of(&mut self, accepted: &[&str]) -> bool {
        if self
            .operator()
            .is_some_and(|op| accepted.contains(&op.as_str()))
        {
            self.at += 1;
            true
        } else {
            false
        }
    }
    fn parse_or(&mut self) -> Result<Expr, Vec<Diagnostic>> {
        let mut left = self.parse_and()?;
        while self.consume_one_of(&["or", "أو", "ولا"]) {
            let op = match self.tokens[self.at - 1].kind {
                TokenKind::Identifier(ref word) if word == "ولا" => BinaryOp::Nor,
                _ => BinaryOp::Or,
            };
            let right = self.parse_and()?;
            left = binary(left, op, right);
        }
        Ok(left)
    }
    fn parse_and(&mut self) -> Result<Expr, Vec<Diagnostic>> {
        let mut left = self.parse_equality()?;
        while self.consume_one_of(&["and", "و", "وأيضا", "وأيضاً", "also"]) {
            if matches!(self.peek().map(|token| &token.kind), Some(TokenKind::Identifier(word)) if matches!(word.to_lowercase().as_str(), "also" | "أيضا" | "أيضاً"))
            {
                self.at += 1;
            }
            let right = self.parse_equality()?;
            left = binary(left, BinaryOp::And, right);
        }
        Ok(left)
    }
    fn parse_equality(&mut self) -> Result<Expr, Vec<Diagnostic>> {
        let mut left = self.parse_comparison()?;
        loop {
            let op = if self.consume_one_of(&["=", "=="]) {
                Some(BinaryOp::Equal)
            } else if self.consume_one_of(&["<>", "!="]) {
                Some(BinaryOp::NotEqual)
            } else if self.consume_one_of(&["is", "هو"]) {
                Some(BinaryOp::IsA)
            } else {
                None
            };
            let Some(op) = op else { break };
            if op == BinaryOp::IsA
                && matches!(self.peek().map(|token| &token.kind), Some(TokenKind::Identifier(word)) if matches!(word.to_lowercase().as_str(), "a" | "نوع"))
            {
                self.at += 1;
            }
            let right = self.parse_comparison()?;
            left = binary(left, op, right);
        }
        Ok(left)
    }
    fn parse_comparison(&mut self) -> Result<Expr, Vec<Diagnostic>> {
        let mut left = self.parse_additive()?;
        loop {
            let op = if self.consume_one_of(&["<"]) {
                Some(BinaryOp::Less)
            } else if self.consume_one_of(&["<=", "=<"]) {
                Some(BinaryOp::LessEqual)
            } else if self.consume_one_of(&[">"]) {
                Some(BinaryOp::Greater)
            } else if self.consume_one_of(&[">=", "=>"]) {
                Some(BinaryOp::GreaterEqual)
            } else {
                None
            };
            let Some(op) = op else { break };
            let right = self.parse_additive()?;
            left = binary(left, op, right);
        }
        Ok(left)
    }
    fn parse_additive(&mut self) -> Result<Expr, Vec<Diagnostic>> {
        let mut left = self.parse_multiplicative()?;
        loop {
            let op = if self.consume_one_of(&["+"]) {
                Some(BinaryOp::Add)
            } else if self.consume_one_of(&["-"]) {
                Some(BinaryOp::Subtract)
            } else {
                None
            };
            let Some(op) = op else { break };
            let right = self.parse_multiplicative()?;
            left = binary(left, op, right);
        }
        Ok(left)
    }
    fn parse_multiplicative(&mut self) -> Result<Expr, Vec<Diagnostic>> {
        let mut left = self.parse_unary()?;
        loop {
            let op = if self.consume_one_of(&["*", "×"]) {
                Some(BinaryOp::Multiply)
            } else if self.consume_one_of(&["/", "÷"]) {
                Some(BinaryOp::Divide)
            } else {
                None
            };
            let Some(op) = op else { break };
            let right = self.parse_unary()?;
            left = binary(left, op, right);
        }
        Ok(left)
    }
    fn parse_unary(&mut self) -> Result<Expr, Vec<Diagnostic>> {
        if self.consume_one_of(&["not", "ليس"]) {
            let value = self.parse_unary()?;
            return Ok(Expr {
                span: value.span,
                kind: ExprKind::Unary {
                    operator: UnaryOp::Not,
                    value: Box::new(value),
                },
            });
        }
        if self.consume_one_of(&["-"]) {
            let value = self.parse_unary()?;
            return Ok(Expr {
                span: value.span,
                kind: ExprKind::Unary {
                    operator: UnaryOp::Negate,
                    value: Box::new(value),
                },
            });
        }
        self.parse_primary()
    }
    fn parse_primary(&mut self) -> Result<Expr, Vec<Diagnostic>> {
        let token = self
            .take()
            .ok_or_else(|| vec![diagnostic(self.line, 1, "expected expression")])?;
        let span = Span {
            line: self.line,
            column: token.column,
        };
        match token.kind {
            TokenKind::Number(number) => Ok(Expr {
                span,
                kind: ExprKind::Number(number),
            }),
            TokenKind::String(value) => Ok(Expr {
                span,
                kind: ExprKind::String(value),
            }),
            TokenKind::LeftParen => {
                let expr = self.parse_or()?;
                self.expect(TokenKind::RightParen, "expected `)`")?;
                self.parse_postfix(expr)
            }
            TokenKind::LeftBracket => {
                let mut items = Vec::new();
                if !self.next_is(&TokenKind::RightBracket) {
                    loop {
                        items.push(self.parse_or()?);
                        if !self.consume_kind(&TokenKind::Comma) {
                            break;
                        }
                    }
                }
                self.expect(TokenKind::RightBracket, "expected `]`")?;
                self.parse_postfix(Expr {
                    span,
                    kind: ExprKind::Array(items),
                })
            }
            TokenKind::LeftBrace => {
                let mut entries = Vec::new();
                if !self.next_is(&TokenKind::RightBrace) {
                    loop {
                        let key = self.parse_or()?;
                        self.expect_operator(
                            "=>",
                            "expected `=>` between dictionary key and value",
                        )?;
                        let value = self.parse_or()?;
                        entries.push((key, value));
                        if !self.consume_kind(&TokenKind::Comma) {
                            break;
                        }
                    }
                }
                self.expect(TokenKind::RightBrace, "expected `}`")?;
                self.parse_postfix(Expr {
                    span,
                    kind: ExprKind::Dictionary(entries),
                })
            }
            TokenKind::Identifier(name) => {
                let lower = name.to_lowercase();
                if lower == "true" || lower == "صحيح" {
                    return Ok(Expr {
                        span,
                        kind: ExprKind::Boolean(true),
                    });
                }
                if lower == "false" || lower == "خطأ" {
                    return Ok(Expr {
                        span,
                        kind: ExprKind::Boolean(false),
                    });
                }
                if self.consume_kind(&TokenKind::LeftParen) {
                    let args = self.parse_arguments_after_open()?;
                    return Ok(Expr {
                        span,
                        kind: ExprKind::Call {
                            name,
                            arguments: args,
                        },
                    });
                }
                if self.consume_kind(&TokenKind::Colon) {
                    let method = match self.take() {
                        Some(Token {
                            kind: TokenKind::Identifier(name),
                            ..
                        }) => name,
                        _ => {
                            return Err(vec![diagnostic(
                                self.line,
                                self.current_column(),
                                "expected method name",
                            )]);
                        }
                    };
                    self.expect(TokenKind::LeftParen, "expected `(` after method name")?;
                    let args = self.parse_arguments_after_open()?;
                    return Ok(Expr {
                        span,
                        kind: ExprKind::MethodCall {
                            object: Box::new(Expr {
                                span,
                                kind: ExprKind::Variable(name),
                            }),
                            name: method,
                            arguments: args,
                        },
                    });
                }
                if let Some((consumed, extra_words)) = self.new_constructor_words() {
                    self.at += consumed;
                    let type_name = if extra_words.is_empty() {
                        name
                    } else {
                        format!("{name} {extra_words}")
                    };
                    let normalized = type_name.to_lowercase();
                    let is_widget = [
                        "button",
                        "زر",
                        "window",
                        "نافذة",
                        "box",
                        "صندوق",
                        "text box",
                        "text line",
                        "line edit",
                        "label",
                        "ملصق",
                        "list box",
                        "combo box",
                        "check box",
                        "option group",
                        "group",
                        "مجموعة",
                        "اختيار",
                    ]
                    .iter()
                    .any(|word| normalized.contains(word));
                    return Ok(Expr {
                        span,
                        kind: if is_widget {
                            ExprKind::NewWidget(type_name)
                        } else {
                            ExprKind::NewObject(type_name)
                        },
                    });
                }
                if matches!(self.tokens.get(self.at).map(|token| &token.kind), Some(TokenKind::Identifier(word)) if word == "$")
                {
                    self.at += 1;
                    let object = if self.next_is(&TokenKind::LeftParen) {
                        self.at += 1;
                        let object = self.parse_or()?;
                        self.expect(TokenKind::RightParen, "expected `)` after field receiver")?;
                        object
                    } else {
                        self.parse_primary()?
                    };
                    return Ok(Expr {
                        span,
                        kind: ExprKind::Field {
                            object: Box::new(object),
                            name,
                        },
                    });
                }
                if let Some(Token {
                    kind: TokenKind::Identifier(object_name),
                    ..
                }) = self.tokens.get(self.at)
                {
                    let lower_object = object_name.to_lowercase();
                    if !matches!(
                        lower_object.as_str(),
                        "and"
                            | "or"
                            | "also"
                            | "is"
                            | "new"
                            | "جديد"
                            | "و"
                            | "أو"
                            | "وأيضا"
                            | "وأيضاً"
                    ) {
                        let object_name = object_name.clone();
                        self.at += 1;
                        return Ok(Expr {
                            span,
                            kind: ExprKind::Field {
                                object: Box::new(Expr {
                                    span,
                                    kind: ExprKind::Variable(object_name),
                                }),
                                name,
                            },
                        });
                    }
                }
                self.parse_postfix(Expr {
                    span,
                    kind: ExprKind::Variable(name),
                })
            }
            _ => Err(vec![diagnostic(self.line, token.column, "expected value")]),
        }
    }
    fn parse_arguments_after_open(&mut self) -> Result<Vec<Expr>, Vec<Diagnostic>> {
        let mut args = Vec::new();
        if !self.next_is(&TokenKind::RightParen) {
            loop {
                args.push(self.parse_or()?);
                if !self.consume_kind(&TokenKind::Comma) {
                    break;
                }
            }
        }
        self.expect(TokenKind::RightParen, "expected `)`")?;
        Ok(args)
    }
    fn parse_postfix(&mut self, mut expression: Expr) -> Result<Expr, Vec<Diagnostic>> {
        loop {
            if self.consume_kind(&TokenKind::LeftBracket) {
                let indices = self.parse_expression_items(TokenKind::RightBracket)?;
                expression = Expr {
                    span: expression.span,
                    kind: ExprKind::Index {
                        object: Box::new(expression),
                        indices,
                    },
                };
            } else if self.consume_kind(&TokenKind::Colon) {
                let method = match self.take() {
                    Some(Token {
                        kind: TokenKind::Identifier(name),
                        ..
                    }) => name,
                    _ => {
                        return Err(vec![diagnostic(
                            self.line,
                            self.current_column(),
                            "expected method name",
                        )]);
                    }
                };
                self.expect(TokenKind::LeftParen, "expected `(` after method name")?;
                let arguments = self.parse_arguments_after_open()?;
                expression = Expr {
                    span: expression.span,
                    kind: ExprKind::MethodCall {
                        object: Box::new(expression),
                        name: method,
                        arguments,
                    },
                };
            } else {
                break;
            }
        }
        Ok(expression)
    }
    fn parse_expression_items(
        &mut self,
        terminator: TokenKind,
    ) -> Result<Vec<Expr>, Vec<Diagnostic>> {
        let mut items = Vec::new();
        if !self.next_is(&terminator) {
            loop {
                items.push(self.parse_or()?);
                if !self.consume_kind(&TokenKind::Comma) {
                    break;
                }
            }
        }
        self.expect(terminator, "expected closing delimiter")?;
        if items.is_empty() {
            return Err(vec![diagnostic(
                self.line,
                self.current_column(),
                "index expects at least one value",
            )]);
        }
        Ok(items)
    }
    fn new_constructor_words(&self) -> Option<(usize, String)> {
        let mut extra_words = Vec::new();
        let mut at = self.at;
        while let Some(Token {
            kind: TokenKind::Identifier(word),
            ..
        }) = self.tokens.get(at)
        {
            if word.eq_ignore_ascii_case("new") || word == "جديد" {
                return Some((at + 1 - self.at, extra_words.join(" ")));
            }
            if matches!(
                word.to_lowercase().as_str(),
                "and" | "or" | "also" | "is" | "و" | "أو" | "وأيضا" | "وأيضاً"
            ) {
                return None;
            }
            extra_words.push(word.clone());
            at += 1;
        }
        None
    }
    fn next_is(&self, kind: &TokenKind) -> bool {
        self.tokens.get(self.at).is_some_and(|token| {
            std::mem::discriminant(&token.kind) == std::mem::discriminant(kind)
        })
    }
    fn consume_kind(&mut self, kind: &TokenKind) -> bool {
        if self.next_is(kind) {
            self.at += 1;
            true
        } else {
            false
        }
    }
    fn expect(&mut self, kind: TokenKind, message: &str) -> Result<(), Vec<Diagnostic>> {
        if self.consume_kind(&kind) {
            Ok(())
        } else {
            Err(vec![diagnostic(self.line, self.current_column(), message)])
        }
    }
    fn expect_operator(&mut self, op: &str, message: &str) -> Result<(), Vec<Diagnostic>> {
        if self.consume_one_of(&[op]) {
            Ok(())
        } else {
            Err(vec![diagnostic(self.line, self.current_column(), message)])
        }
    }
    fn current_column(&self) -> usize {
        self.peek().map_or_else(
            || self.tokens.last().map_or(1, |token| token.column + 1),
            |token| token.column,
        )
    }
}

fn binary(left: Expr, operator: BinaryOp, right: Expr) -> Expr {
    let span = left.span;
    Expr {
        span,
        kind: ExprKind::Binary {
            left: Box::new(left),
            operator,
            right: Box::new(right),
        },
    }
}

fn matching_close(source: &str, open: usize) -> Option<usize> {
    matching_delimiter(source, open, '(', ')')
}

fn diagnostic(line: usize, column: usize, message: impl Into<String>) -> Diagnostic {
    Diagnostic {
        span: Span { line, column },
        message: message.into(),
    }
}
