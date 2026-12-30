use super::*;

impl Parser {
    pub(super) fn parse_if(&mut self) -> Result<Stmt, Vec<Diagnostic>> {
        let source = self.current().cloned().expect("if header exists");
        if let Some((header, body)) = inline_if_parts(strip_keyword(&source.text, &["إذا", "if"]))
            && !body.trim().is_empty()
        {
            let condition = parse_expression_in(&source, header.trim())?;
            let (yes, no) = split_word_top_level(body.trim(), "وإلا")
                .or_else(|| split_word_top_level(body.trim(), "else"))
                .map_or((body.trim(), None), |(yes, no)| {
                    (yes.trim(), Some(no.trim().trim_start_matches(':').trim()))
                });
            self.at += 1;
            let mut parse_inline = |text: &str| {
                self.lines.insert(
                    self.at,
                    SourceLine {
                        number: source.number,
                        column: source.column
                            + source.text[..text.as_ptr() as usize - source.text.as_ptr() as usize]
                                .chars()
                                .count(),
                        text: text.to_owned(),
                    },
                );
                self.parse_statement().map(|statement| vec![statement])
            };
            let yes = parse_inline(yes)?;
            let no = no.map(&mut parse_inline).transpose()?.unwrap_or_default();
            return Ok(Stmt {
                span: Self::line_span(&source),
                kind: StmtKind::If {
                    branches: vec![(condition, yes)],
                    otherwise: no,
                },
            });
        }
        let mut branches = Vec::new();
        let mut otherwise = Vec::new();
        let condition = parse_expression_in(
            &source,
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
                let condition = parse_expression_in(
                    &line,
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
            span: Self::line_span(&source),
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
        let tail = tail
            .trim_start()
            .strip_prefix('=')
            .unwrap_or(tail)
            .trim_start();
        if variable.is_empty() {
            return Err(vec![diagnostic(
                source.number,
                source.column,
                "expected loop variable",
            )]);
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
                    source.column,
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
            .ok_or_else(|| {
                vec![diagnostic(
                    source.number,
                    source.column,
                    "expected loop range",
                )]
            })?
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
        let start = parse_expression_in(&source, start_text.trim())?;
        let end = parse_expression_in(&source, end_text.trim())?;
        let step = step_text
            .map(|text| parse_expression_in(&source, text.trim()))
            .transpose()?;
        self.at += 1;
        let body = self.parse_block(&["تابع", "loop"])?;
        self.consume_terminator(&["تابع", "loop"], source.number)?;
        Ok(Stmt {
            span: Self::line_span(&source),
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
                    source.column,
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
                        header.column,
                        "expected select send destination",
                    )]
                })?;
                let value = value.trim();
                let value = if starts_any(&value.to_lowercase(), &["إشارة", "signal"]) {
                    None
                } else {
                    Some(parse_expression_in(&header, value)?)
                };
                SelectOperation::Send {
                    channel: parse_expression_in(&header, strip_branch_marker(channel.trim()))?,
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
                        header.column,
                        "expected select receive source",
                    )]
                })?;
                let destination = destination.trim();
                let target = if starts_any(&destination.to_lowercase(), &["إشارة", "signal"]) {
                    None
                } else {
                    Some(parse_target_in(&header, destination)?)
                };
                SelectOperation::Receive {
                    channel: parse_expression_in(&header, strip_branch_marker(channel.trim()))?,
                    target,
                }
            } else {
                return Err(vec![diagnostic(
                    header.number,
                    header.column,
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
                span: Self::line_span(&header),
            });
        }
        if branches.is_empty() {
            return Err(vec![diagnostic(
                source.number,
                source.column,
                "select requires at least one branch",
            )]);
        }
        Ok(Stmt {
            span: Self::line_span(&source),
            kind: StmtKind::Select(branches),
        })
    }
}

// A method receiver also uses a colon, immediately followed by its method name.
fn inline_if_parts(source: &str) -> Option<(&str, &str)> {
    let mut remaining = source;
    while let Some((_, tail)) = split_once_top_level(remaining, ':') {
        if tail.chars().next().is_some_and(char::is_whitespace) {
            let colon = tail.as_ptr() as usize - source.as_ptr() as usize - 1;
            return Some((&source[..colon], tail));
        }
        remaining = tail;
    }
    None
}
