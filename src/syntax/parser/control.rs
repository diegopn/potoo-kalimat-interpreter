use super::*;

impl Parser {
    pub(super) fn parse_if(&mut self) -> Result<Stmt, Vec<Diagnostic>> {
        let source = self.current().cloned().expect("if header exists");
        let mut branches = Vec::new();
        let mut otherwise = Vec::new();
        let condition = parse_expression(
            source.number,
            strip_keyword(&source.text, &["إذا", "if"])
                .trim()
                .trim_end_matches(':'),
        )?;
        self.at += 1;
        branches.push((condition, self.parse_if_arm()?));
        while let Some(line) = self.current() {
            let lower = line.text.to_lowercase();
            if starts_any(&lower, &["وإلا إذا ", "else if "]) {
                let line = line.clone();
                let condition = parse_expression(
                    line.number,
                    strip_keyword(&line.text, &["وإلا إذا", "else if"])
                        .trim()
                        .trim_end_matches(':'),
                )?;
                self.at += 1;
                branches.push((condition, self.parse_if_arm()?));
            } else if starts_any(&lower, &["وإلا", "else"]) {
                self.at += 1;
                otherwise = self.parse_if_arm()?;
                break;
            } else {
                break;
            }
        }
        self.consume_terminator(&["تم", "done"], source.number)?;
        Ok(Stmt {
            span: Self::line_span(source.number),
            kind: StmtKind::If {
                branches,
                otherwise,
            },
        })
    }

    pub(super) fn parse_if_arm(&mut self) -> Result<Vec<Stmt>, Vec<Diagnostic>> {
        let mut statements = Vec::new();
        while let Some(line) = self.current() {
            let lower = line.text.to_lowercase();
            if matches_word(&line.text, &["تم", "done"]) || starts_any(&lower, &["وإلا", "else"])
            {
                break;
            }
            statements.push(self.parse_statement()?);
        }
        Ok(statements)
    }

    pub(super) fn parse_for(&mut self) -> Result<Stmt, Vec<Diagnostic>> {
        let source = self.current().cloned().expect("for header exists");
        let header = strip_keyword(&source.text, &["لكل", "for"])
            .trim()
            .trim_end_matches(':')
            .trim();
        let (variable, tail) = split_first_word(header);
        if variable.is_empty() {
            return Err(vec![diagnostic(source.number, 1, "expected loop variable")]);
        }
        let lower = tail.to_lowercase();
        let descending = lower.contains("نزولا إلى") || lower.contains("down to");
        let (start_text, bounds_tail) = if descending {
            split_word_top_level(
                tail,
                if lower.contains("نزولا إلى") {
                    "نزولا إلى"
                } else {
                    "down to"
                },
            )
            .map(|pair| pair)
            .ok_or_else(|| {
                vec![diagnostic(
                    source.number,
                    1,
                    "expected descending loop bound",
                )]
            })?
        } else {
            let tail = strip_keyword(tail, &["من", "from"]);
            split_word_top_level(
                tail,
                if tail.contains("إلى") {
                    "إلى"
                } else {
                    "to"
                },
            )
            .ok_or_else(|| vec![diagnostic(source.number, 1, "expected loop range")])?
        };
        let start_text =
            if descending && starts_any(&start_text.trim().to_lowercase(), &["من ", "from "]) {
                strip_keyword(start_text.trim(), &["من", "from"])
            } else {
                start_text
            };
        let (end_text, step_text) = split_word_top_level(
            bounds_tail,
            if bounds_tail.contains("بخطوة") {
                "بخطوة"
            } else {
                "step"
            },
        )
        .map(|(end, step)| (end, Some(step)))
        .unwrap_or((bounds_tail, None));
        let start = parse_expression(source.number, start_text.trim())?;
        let end = parse_expression(source.number, end_text.trim())?;
        let step = step_text
            .map(|text| parse_expression(source.number, text.trim()))
            .transpose()?;
        self.at += 1;
        let body = self.parse_block(&["تابع", "loop"])?;
        self.consume_terminator(&["تابع", "loop"], source.number)?;
        Ok(Stmt {
            span: Self::line_span(source.number),
            kind: StmtKind::For {
                variable: variable.to_owned(),
                start,
                end,
                step,
                descending,
                body,
            },
        })
    }

    pub(super) fn parse_select(&mut self) -> Result<Stmt, Vec<Diagnostic>> {
        let source = self.current().cloned().expect("select header exists");
        self.at += 1;
        let mut branches = Vec::new();
        loop {
            let Some(header) = self.current().cloned() else {
                return Err(vec![diagnostic(
                    source.number,
                    1,
                    "missing `تم` for select",
                )]);
            };
            if matches_word(&header.text, &["تم", "done"]) {
                self.at += 1;
                break;
            }
            let operation_text = strip_keyword(&header.text, &["أو", "or"])
                .trim()
                .trim_end_matches(':')
                .trim();
            let lower = operation_text.to_lowercase();
            let operation = if starts_any(&lower, &["ارسل ", "send "]) {
                let tail = strip_keyword(operation_text, &["ارسل", "send"]);
                let (value, channel) = split_word_top_level(
                    tail,
                    if lower.starts_with("send ") {
                        "to"
                    } else {
                        "إلى"
                    },
                )
                .ok_or_else(|| {
                    vec![diagnostic(
                        header.number,
                        1,
                        "expected select send destination",
                    )]
                })?;
                let value = value.trim();
                let value = if starts_any(&value.to_lowercase(), &["إشارة", "signal"]) {
                    None
                } else {
                    Some(parse_expression(header.number, value)?)
                };
                SelectOperation::Send {
                    channel: parse_expression(header.number, strip_branch_marker(channel.trim()))?,
                    value,
                }
            } else if starts_any(&lower, &["تسلم ", "receive "]) {
                let tail = strip_keyword(operation_text, &["تسلم", "receive"]);
                let (destination, channel) = split_word_top_level(
                    tail,
                    if lower.starts_with("receive ") {
                        "from"
                    } else {
                        "من"
                    },
                )
                .ok_or_else(|| {
                    vec![diagnostic(
                        header.number,
                        1,
                        "expected select receive source",
                    )]
                })?;
                let destination = destination.trim();
                let target = if starts_any(&destination.to_lowercase(), &["إشارة", "signal"]) {
                    None
                } else {
                    Some(parse_target(header.number, destination)?)
                };
                SelectOperation::Receive {
                    channel: parse_expression(header.number, strip_branch_marker(channel.trim()))?,
                    target,
                }
            } else {
                return Err(vec![diagnostic(
                    header.number,
                    1,
                    "select branch must send or receive",
                )]);
            };
            self.at += 1;
            let mut body = Vec::new();
            while let Some(line) = self.current() {
                if matches_word(&line.text, &["تم", "done"])
                    || starts_any(&line.text.to_lowercase(), &["أو ", "or "])
                {
                    break;
                }
                body.push(self.parse_statement()?);
            }
            branches.push(SelectBranch {
                operation,
                body,
                span: Self::line_span(header.number),
            });
        }
        if branches.is_empty() {
            return Err(vec![diagnostic(
                source.number,
                1,
                "select requires at least one branch",
            )]);
        }
        Ok(Stmt {
            span: Self::line_span(source.number),
            kind: StmtKind::Select(branches),
        })
    }
}
