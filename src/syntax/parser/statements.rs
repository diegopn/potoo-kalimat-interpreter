use super::*;

impl Parser {
    pub(super) fn parse_statement(&mut self) -> Result<Stmt, Vec<Diagnostic>> {
        if self.statement_depth >= 16 {
            let (line, column) = self
                .current()
                .map_or((1, 1), |line| (line.number, line.column));
            return Err(vec![diagnostic(
                line,
                column,
                "statement nesting exceeds 16 levels",
            )]);
        }
        self.statement_depth += 1;
        let result = self.parse_statement_inner();
        self.statement_depth -= 1;
        result
    }

    fn parse_statement_inner(&mut self) -> Result<Stmt, Vec<Diagnostic>> {
        let source = self.current().cloned().expect("statement exists");
        let lower = source.text.to_lowercase();
        let span = Self::line_span(&source);

        if let Some(statement) = self.parse_control_statement(&source, &lower)? {
            return Ok(statement);
        }
        if starts_any(&lower, &["ارسم.", "draw."]) {
            return self.parse_graphics();
        }
        if let Some(statement) = self.parse_routine_statement(&source, &lower)? {
            return Ok(statement);
        }
        if let Some(statement) = self.parse_io_statement(&source, &lower)? {
            return Ok(statement);
        }

        self.parse_assignment_or_expression(&source, span)
    }

    fn parse_control_statement(
        &mut self,
        source: &SourceLine,
        lower: &str,
    ) -> Result<Option<Stmt>, Vec<Diagnostic>> {
        if starts_any(lower, &["إذا ", "if "]) {
            return Ok(Some(self.parse_if()?));
        }
        if starts_any(lower, &["كرر مادام ", "while "]) {
            let condition_source = strip_keyword(&source.text, &["كرر مادام", "while"]);
            let condition =
                parse_expression_in(source, condition_source.trim().trim_end_matches(':'))?;
            self.at += 1;
            let body = self.parse_block(&["تابع", "loop"])?;
            self.consume_terminator(&["تابع", "loop"], source.number)?;
            return Ok(Some(Stmt {
                span: Self::line_span(source),
                kind: StmtKind::While { condition, body },
            }));
        }
        if starts_any(lower, &["كرر:", "loop:"]) {
            self.at += 1;
            let body = self.parse_block(&["تابع", "loop"])?;
            self.consume_terminator(&["تابع", "loop"], source.number)?;
            return Ok(Some(Stmt {
                span: Self::line_span(source),
                kind: StmtKind::Loop { body },
            }));
        }
        if starts_any(lower, &["لكل ", "for "]) {
            return Ok(Some(self.parse_for()?));
        }
        if starts_any(lower, &["تخير:", "select:"]) {
            return Ok(Some(self.parse_select()?));
        }
        if starts_any(lower, &["اذهب إلى ", "goto "]) {
            let name = strip_keyword(&source.text, &["اذهب إلى", "goto"])
                .trim()
                .to_owned();
            self.at += 1;
            return Ok(Some(Stmt {
                span: Self::line_span(source),
                kind: StmtKind::Goto(name),
            }));
        }
        if starts_any(lower, &["علامة ", "label "]) {
            let name = strip_keyword(&source.text, &["علامة", "label"])
                .trim()
                .trim_end_matches(':')
                .to_owned();
            self.at += 1;
            return Ok(Some(Stmt {
                span: Self::line_span(source),
                kind: StmtKind::Label(name),
            }));
        }
        if starts_any(lower, &["ارجع ب", "return "]) {
            let tail = strip_keyword(&source.text, &["ارجع ب", "return"])
                .trim_start_matches(':')
                .trim();
            let value = if tail.is_empty() {
                None
            } else {
                Some(parse_expression_in(source, tail)?)
            };
            self.at += 1;
            return Ok(Some(Stmt {
                span: Self::line_span(source),
                kind: StmtKind::Return(value),
            }));
        }
        Ok(None)
    }

    fn parse_routine_statement(
        &mut self,
        source: &SourceLine,
        lower: &str,
    ) -> Result<Option<Stmt>, Vec<Diagnostic>> {
        if starts_any(lower, &["شغل ", "launch "]) {
            let call_text = strip_keyword(&source.text, &["شغل", "launch"]);
            let (name, arguments) = parse_call_expression(source, call_text.trim())?;
            self.at += 1;
            return Ok(Some(Stmt {
                span: Self::line_span(source),
                kind: StmtKind::Launch { name, arguments },
            }));
        }
        if starts_any(lower, &["ارسل ", "send "]) {
            let tail = strip_keyword(&source.text, &["ارسل", "send"]);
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
                    source.number,
                    source.column,
                    "expected channel destination",
                )]
            })?;
            let value = value.trim();
            let value = if starts_any(&value.to_lowercase(), &["إشارة", "signal"]) {
                None
            } else {
                Some(parse_expression_in(source, value)?)
            };
            let channel = parse_expression_in(source, channel.trim().trim_end_matches(':'))?;
            self.at += 1;
            return Ok(Some(Stmt {
                span: Self::line_span(source),
                kind: StmtKind::Send { channel, value },
            }));
        }
        if starts_any(lower, &["تسلم ", "receive "]) {
            let tail = strip_keyword(&source.text, &["تسلم", "receive"]);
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
                    source.number,
                    source.column,
                    "expected channel source",
                )]
            })?;
            let destination = destination.trim();
            let target = if starts_any(&destination.to_lowercase(), &["إشارة", "signal"]) {
                None
            } else {
                Some(parse_target_in(source, destination)?)
            };
            let channel = parse_expression_in(source, channel.trim().trim_end_matches(':'))?;
            self.at += 1;
            return Ok(Some(Stmt {
                span: Self::line_span(source),
                kind: StmtKind::Receive { channel, target },
            }));
        }
        if starts_any(lower, &["عند حادثة ", "on event "]) {
            let tail = strip_keyword(&source.text, &["عند حادثة", "on event"]);
            let (event, procedure) = split_word_top_level(
                tail,
                if lower.starts_with("on event ") {
                    "do"
                } else {
                    "نفذ"
                },
            )
            .ok_or_else(|| {
                vec![diagnostic(
                    source.number,
                    source.column,
                    "expected event handler procedure",
                )]
            })?;
            self.at += 1;
            return Ok(Some(Stmt {
                span: Self::line_span(source),
                kind: StmtKind::RegisterEvent {
                    event: event.trim().to_owned(),
                    procedure: procedure.trim().to_owned(),
                },
            }));
        }
        if starts_any(lower, &["وكل إلى ", "delegate to "]) {
            let call_text = strip_keyword(&source.text, &["وكل إلى", "delegate to"]);
            let (name, arguments) = parse_call_expression(source, call_text.trim())?;
            self.at += 1;
            return Ok(Some(Stmt {
                span: Self::line_span(source),
                kind: StmtKind::TailCall { name, arguments },
            }));
        }
        if starts_any(lower, &["مشترك ", "shared "]) {
            let name = strip_keyword(&source.text, &["مشترك", "shared"])
                .trim()
                .to_owned();
            self.at += 1;
            return Ok(Some(Stmt {
                span: Self::line_span(source),
                kind: StmtKind::Shared(name),
            }));
        }
        if starts_any(lower, &["باستخدام ", "using "]) {
            let tail = strip_keyword(&source.text, &["باستخدام", "using"]).trim();
            let name = if starts_with_quote(tail) {
                parse_string_literal(source, tail)?
            } else {
                tail.to_owned()
            };
            self.at += 1;
            return Ok(Some(Stmt {
                span: Self::line_span(source),
                kind: StmtKind::UseUnit(name),
            }));
        }
        Ok(None)
    }

    fn parse_io_statement(
        &mut self,
        source: &SourceLine,
        lower: &str,
    ) -> Result<Option<Stmt>, Vec<Diagnostic>> {
        if starts_any(lower, &["اطبع في ", "print in "]) {
            let tail = strip_keyword(&source.text, &["اطبع في", "print in"]);
            let (file, values) = split_once_top_level(tail, ':').ok_or_else(|| {
                vec![diagnostic(
                    source.number,
                    source.column,
                    "expected `:` after file",
                )]
            })?;
            let file = parse_expression_in(source, file.trim())?;
            let (values, newline) = strip_ellipsis(values.trim());
            let values = parse_expression_list_in(source, values)?;
            self.at += 1;
            return Ok(Some(Stmt {
                span: Self::line_span(source),
                kind: StmtKind::PrintFile {
                    file,
                    values,
                    newline,
                },
            }));
        }
        if starts_any(lower, &["اطبع ", "print "]) || lower == "اطبع" || lower == "print" {
            let tail = strip_keyword(&source.text, &["اطبع", "print"]);
            let (tail, newline) = strip_ellipsis(tail.trim());
            let values = parse_expression_list_in(source, tail)?;
            self.at += 1;
            return Ok(Some(Stmt {
                span: Self::line_span(source),
                kind: StmtKind::Print { values, newline },
            }));
        }
        if starts_any(lower, &["اقرأ من ", "read from "]) {
            let tail = strip_keyword(&source.text, &["اقرأ من", "read from"]);
            let (file, destinations) = split_once_top_level(tail, ':').ok_or_else(|| {
                vec![diagnostic(
                    source.number,
                    source.column,
                    "expected `:` after file",
                )]
            })?;
            let file = parse_expression_in(source, file.trim())?;
            let targets = split_top_level(destinations, ',')
                .into_iter()
                .map(|item| parse_target_in(source, item.trim()))
                .collect::<Result<Vec<_>, _>>()?;
            self.at += 1;
            return Ok(Some(Stmt {
                span: Self::line_span(source),
                kind: StmtKind::ReadFile { file, targets },
            }));
        }
        if starts_any(lower, &["اقرأ ", "read "]) || lower == "اقرأ" || lower == "read" {
            let tail = strip_keyword(&source.text, &["اقرأ", "read"]);
            let parts = split_top_level(tail.trim(), ',');
            let mut prompt = None;
            let mut targets = Vec::new();
            let mut index = 0;
            if let Some(first) = parts.first().filter(|part| starts_with_quote(part.trim())) {
                prompt = Some(parse_expression_in(source, first.trim())?);
                index = 1;
            }
            for destination in &parts[index..] {
                let destination = destination.trim();
                let numeric = destination.starts_with('#');
                targets.push((
                    parse_target_in(source, destination.trim_start_matches('#').trim())?,
                    numeric,
                ));
            }
            if targets.is_empty() {
                return Err(vec![diagnostic(
                    source.number,
                    source.column,
                    "read expects at least one destination",
                )]);
            }
            self.at += 1;
            return Ok(Some(Stmt {
                span: Self::line_span(source),
                kind: StmtKind::Read { prompt, targets },
            }));
        }
        if starts_any(lower, &["انتظر(", "wait("]) {
            let expression = parse_expression_in(source, &source.text)?;
            self.at += 1;
            return Ok(Some(Stmt {
                span: Self::line_span(source),
                kind: StmtKind::Expression(expression),
            }));
        }
        Ok(None)
    }

    fn parse_assignment_or_expression(
        &mut self,
        source: &SourceLine,
        span: Span,
    ) -> Result<Stmt, Vec<Diagnostic>> {
        let words: Vec<_> = source.text.split_whitespace().collect();
        if words.len() == 2
            && matches!(
                words[1].to_lowercase().as_str(),
                "مشترك" | "مشتركة" | "shared"
            )
        {
            self.at += 1;
            return Ok(Stmt {
                span,
                kind: StmtKind::Shared(words[0].to_owned()),
            });
        }
        if let Some(equals) = find_assignment(source.text.as_str()) {
            let target = parse_target_in(source, source.text[..equals].trim())?;
            let value = parse_expression_in(source, source.text[equals + 1..].trim())?;
            self.at += 1;
            return Ok(Stmt {
                span,
                kind: StmtKind::Assign { target, value },
            });
        }
        let expression = parse_expression_in(source, &source.text)?;
        self.at += 1;
        Ok(Stmt {
            span,
            kind: StmtKind::Expression(expression),
        })
    }

    pub(super) fn parse_graphics(&mut self) -> Result<Stmt, Vec<Diagnostic>> {
        let source = self.current().cloned().expect("graphics statement exists");
        let lower = source.text.to_lowercase();
        if starts_any(&lower, &["ارسم.طيف ", "draw.sprite "]) {
            let tail = strip_keyword(&source.text, &["ارسم.طيف", "draw.sprite"]);
            let (sprite, location) = split_word_top_level(
                tail,
                if lower.starts_with("draw.sprite ") {
                    "at"
                } else {
                    "في"
                },
            )
            .ok_or_else(|| {
                vec![diagnostic(
                    source.number,
                    source.column,
                    "expected sprite location",
                )]
            })?;
            let location = location.trim();
            let open = location.find('(').ok_or_else(|| {
                vec![diagnostic(
                    source.number,
                    source.column,
                    "expected sprite coordinates",
                )]
            })?;
            let close = matching_close(location, open).ok_or_else(|| {
                vec![diagnostic_in(
                    &source,
                    &location[open..],
                    "expected `)` after sprite coordinates",
                )]
            })?;
            if !location[..open].trim().is_empty() || !location[close + 1..].trim().is_empty() {
                return Err(vec![diagnostic(
                    source.number,
                    source.column,
                    "unexpected text in sprite placement",
                )]);
            }
            let mut arguments = vec![Some(parse_expression_in(&source, sprite.trim())?)];
            let coordinates = parse_expression_list_in(&source, &location[open + 1..close])?;
            if coordinates.len() != 2 {
                return Err(vec![diagnostic_in(
                    &source,
                    &location[open..],
                    "sprite location expects two coordinates",
                )]);
            }
            arguments.extend(coordinates.into_iter().map(Some));
            self.at += 1;
            return Ok(Stmt {
                span: Self::line_span(&source),
                kind: StmtKind::Graphics {
                    command: "draw_sprite".to_owned(),
                    arguments,
                },
            });
        }
        let open = source.text.find('(').ok_or_else(|| {
            vec![diagnostic(
                source.number,
                source.column,
                "expected `(` in graphics command",
            )]
        })?;
        let command = source.text[..open].trim().to_owned();
        let close = matching_close(&source.text, open).ok_or_else(|| {
            vec![diagnostic_in(
                &source,
                &source.text[open..],
                "expected `)` in graphics command",
            )]
        })?;
        let mut arguments = parse_expression_list_in(&source, &source.text[open + 1..close])?
            .into_iter()
            .map(Some)
            .collect::<Vec<_>>();
        let mut tail = source.text[close + 1..].trim();
        let lower_command = command.to_lowercase();
        if lower_command.contains("خط")
            || lower_command.contains("line")
            || lower_command.contains("مستطيل")
            || lower_command.contains("rectangle")
        {
            tail = tail
                .strip_prefix('-')
                .ok_or_else(|| {
                    vec![diagnostic_in(
                        &source,
                        tail,
                        "expected second point after `-`",
                    )]
                })?
                .trim();
            let second_open = tail
                .find('(')
                .ok_or_else(|| vec![diagnostic_in(&source, tail, "expected second point")])?;
            if !tail[..second_open].trim().is_empty() {
                return Err(vec![diagnostic_in(
                    &source,
                    tail,
                    "unexpected text before second point",
                )]);
            }
            let second_close = matching_close(tail, second_open).ok_or_else(|| {
                vec![diagnostic_in(
                    &source,
                    &tail[second_open..],
                    "expected `)` after second point",
                )]
            })?;
            arguments.extend(
                parse_expression_list_in(&source, &tail[second_open + 1..second_close])?
                    .into_iter()
                    .map(Some),
            );
            tail = tail[second_close + 1..].trim();
        }
        if !tail.is_empty() {
            let tail = tail.strip_prefix(',').ok_or_else(|| {
                vec![diagnostic_in(
                    &source,
                    tail,
                    "expected comma before graphics options",
                )]
            })?;
            for option in split_top_level(tail, ',') {
                let option = option.trim();
                arguments.push(if option.is_empty() {
                    None
                } else {
                    Some(parse_expression_in(&source, option)?)
                });
            }
        }
        self.at += 1;
        Ok(Stmt {
            span: Self::line_span(&source),
            kind: StmtKind::Graphics { command, arguments },
        })
    }
}
