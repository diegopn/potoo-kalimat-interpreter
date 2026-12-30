use super::*;

pub(super) fn parse_expression(line: usize, source: &str) -> Result<Expr, Vec<Diagnostic>> {
    let tokens = tokenize(line, source)?;
    // Bound both recursive parsing and the depth of the resulting expression tree.
    if tokens.len() > 256 {
        return Err(vec![diagnostic(
            line,
            1,
            "expression exceeds the 256-token limit",
        )]);
    }
    let mut nesting = 0usize;
    let mut unary = 0usize;
    for token in &tokens {
        match &token.kind {
            TokenKind::LeftParen | TokenKind::LeftBracket | TokenKind::LeftBrace => {
                nesting += 1;
                if nesting > 16 {
                    return Err(vec![diagnostic(
                        line,
                        token.column,
                        "expression nesting exceeds 16 levels",
                    )]);
                }
            }
            TokenKind::RightParen | TokenKind::RightBracket | TokenKind::RightBrace => {
                nesting = nesting.saturating_sub(1)
            }
            _ => {}
        }
        if matches!(&token.kind, TokenKind::Operator(op) if op == "-")
            || matches!(&token.kind, TokenKind::Identifier(word) if word.eq_ignore_ascii_case("not") || word == "ليس")
        {
            unary += 1;
            if unary > 16 {
                return Err(vec![diagnostic(
                    line,
                    token.column,
                    "unary nesting exceeds 16 levels",
                )]);
            }
        } else {
            unary = 0;
        }
    }
    let mut parser = ExprParser {
        tokens,
        at: 0,
        line,
        end_column: source.chars().count() + 1,
        stop_at_arrow: false,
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

struct ExprParser {
    tokens: Vec<Token>,
    at: usize,
    line: usize,
    end_column: usize,
    stop_at_arrow: bool,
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
            if matches!(self.peek().map(|token| &token.kind), Some(TokenKind::Operator(op)) if op == "+" || op == "-")
            {
                return Err(vec![diagnostic(
                    self.line,
                    self.current_column(),
                    "parenthesize a signed operand after a binary operator, for example 3 + (-2)",
                )]);
            }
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
            if matches!(self.peek().map(|token| &token.kind), Some(TokenKind::Operator(op)) if op == "+" || op == "-")
            {
                return Err(vec![diagnostic(
                    self.line,
                    self.current_column(),
                    "parenthesize a signed operand after a binary operator, for example 3 + (-2)",
                )]);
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
            if matches!(self.peek().map(|token| &token.kind), Some(TokenKind::Operator(op)) if op == "+" || op == "-")
            {
                return Err(vec![diagnostic(
                    self.line,
                    self.current_column(),
                    "parenthesize a signed operand after a binary operator, for example 3 + (-2)",
                )]);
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
            } else if self.consume_one_of(&[">="])
                || (!self.stop_at_arrow && self.consume_one_of(&["=>"]))
            {
                Some(BinaryOp::GreaterEqual)
            } else {
                None
            };
            let Some(op) = op else { break };
            if matches!(self.peek().map(|token| &token.kind), Some(TokenKind::Operator(op)) if op == "+" || op == "-")
            {
                return Err(vec![diagnostic(
                    self.line,
                    self.current_column(),
                    "parenthesize a signed operand after a binary operator, for example 3 + (-2)",
                )]);
            }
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
            if matches!(self.peek().map(|token| &token.kind), Some(TokenKind::Operator(op)) if op == "+" || op == "-")
            {
                return Err(vec![diagnostic(
                    self.line,
                    self.current_column(),
                    "parenthesize a signed operand after a binary operator, for example 3 + (-2)",
                )]);
            }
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
            if matches!(self.peek().map(|token| &token.kind), Some(TokenKind::Operator(op)) if op == "+" || op == "-")
            {
                return Err(vec![diagnostic(
                    self.line,
                    self.current_column(),
                    "parenthesize a signed operand after a binary operator, for example 3 + (-2)",
                )]);
            }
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
        let token = self.take().ok_or_else(|| {
            vec![diagnostic(
                self.line,
                self.current_column(),
                "expected expression",
            )]
        })?;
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
                        let previous = self.stop_at_arrow;
                        self.stop_at_arrow = true;
                        let key = self.parse_or()?;
                        self.stop_at_arrow = previous;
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
                    return self.parse_postfix(Expr {
                        span,
                        kind: ExprKind::Call {
                            name,
                            arguments: args,
                        },
                    });
                }
                if self.consume_kind(&TokenKind::Colon) {
                    let method = self.take_method_name()?;
                    self.expect(TokenKind::LeftParen, "expected `(` after method name")?;
                    let args = self.parse_arguments_after_open()?;
                    return self.parse_postfix(Expr {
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
    fn take_method_name(&mut self) -> Result<String, Vec<Diagnostic>> {
        match self.peek() {
            Some(Token {
                kind: TokenKind::Identifier(name),
                ..
            }) => {
                let name = name.clone();
                self.at += 1;
                Ok(name)
            }
            _ => Err(vec![diagnostic(
                self.line,
                self.current_column(),
                "expected method name",
            )]),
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
                let method = self.take_method_name()?;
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
        self.peek().map_or(self.end_column, |token| token.column)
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

pub(super) fn matching_close(source: &str, open: usize) -> Option<usize> {
    matching_delimiter(source, open, '(', ')')
}

pub(super) fn diagnostic(line: usize, column: usize, message: impl Into<String>) -> Diagnostic {
    Diagnostic {
        span: Span { line, column },
        message: message.into(),
    }
}
