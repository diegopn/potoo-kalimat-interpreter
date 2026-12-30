use super::*;

impl<H: Host> Interpreter<H> {
    pub(super) fn tick(&mut self, span: Span) -> Result<(), RuntimeError> {
        self.steps = self
            .steps
            .checked_add(1)
            .filter(|steps| *steps <= MAX_STEPS)
            .ok_or_else(|| runtime_error_at(&span, "execution step limit exceeded"))?;
        Ok(())
    }

    pub(super) fn execute_block(
        &mut self,
        statements: &[syntax::Stmt],
        frame: &mut Frame,
        main: bool,
    ) -> Result<Flow, RuntimeError> {
        let mut at = 0usize;
        while at < statements.len() {
            let statement = &statements[at];
            self.tick(statement.span)?;
            let flow = self.execute_statement(statement, frame, main)?;
            match flow {
                Flow::Continue => at += 1,
                Flow::Goto(name, span) => {
                    let block_id = statements.as_ptr() as usize;
                    let labels = self.label_cache.entry(block_id).or_insert_with(|| {
                        statements
                            .iter()
                            .enumerate()
                            .filter_map(|(index, statement)| match &statement.kind {
                                syntax::StmtKind::Label(name) => Some((name.clone(), index)),
                                _ => None,
                            })
                            .collect()
                    });
                    if let Some(target) = labels.get(&name) {
                        at = *target;
                    } else {
                        return Ok(Flow::Goto(name, span));
                    }
                }
                other => return Ok(other),
            }
        }
        Ok(Flow::Continue)
    }

    pub(super) fn execute_statement(
        &mut self,
        statement: &syntax::Stmt,
        frame: &mut Frame,
        main: bool,
    ) -> Result<Flow, RuntimeError> {
        use syntax::StmtKind as S;
        let span = statement.span;
        match &statement.kind {
            S::Assign { .. } => return self.execute_assignment_statement(statement, frame),
            S::Read { prompt, targets } => {
                let prompt = prompt
                    .as_ref()
                    .map(|expr| self.evaluate(expr, frame).map(|value| value.display_text()))
                    .transpose()?;
                let flags: Vec<_> = targets.iter().map(|(_, numeric)| *numeric).collect();
                let values = self
                    .host
                    .read_input(prompt.as_deref(), &flags)
                    .map_err(|error| runtime_error_at(&span, error))?;
                if values.len() != targets.len() {
                    return Err(runtime_error_at(
                        &span,
                        "host returned the wrong number of input values",
                    ));
                }
                for ((target, numeric), value) in targets.iter().zip(values) {
                    let value = if *numeric {
                        coerce_number(value).map_err(|error| runtime_error_at(&span, error))?
                    } else {
                        value
                    };
                    self.assign_target(target, value, frame)?;
                }
            }
            S::ReadFile { file, targets } => {
                let file = self.evaluate(file, frame)?;
                let values = self
                    .host
                    .read_file(file, targets.len())
                    .map_err(|error| runtime_error_at(&span, error))?;
                if values.len() != targets.len() {
                    return Err(runtime_error_at(
                        &span,
                        "host returned the wrong number of file values",
                    ));
                }
                for (target, value) in targets.iter().zip(values) {
                    self.assign_target(target, value, frame)?;
                }
            }
            S::Print { values, newline } => {
                let values = self.evaluate_all(values, frame)?;
                self.host
                    .write_output(&values, *newline)
                    .map_err(|error| runtime_error_at(&span, error))?;
            }
            S::PrintFile {
                file,
                values,
                newline,
            } => {
                let file = self.evaluate(file, frame)?;
                let values = self.evaluate_all(values, frame)?;
                self.host
                    .write_file(file, &values, *newline)
                    .map_err(|error| runtime_error_at(&span, error))?;
            }
            S::Graphics { command, arguments } => {
                let values = arguments
                    .iter()
                    .map(|argument| {
                        argument
                            .as_ref()
                            .map(|expression| self.evaluate(expression, frame))
                            .transpose()
                            .map(|value| value.unwrap_or(Value::Uninitialized))
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                let canonical = canonical_builtin(command);
                validate_graphics_arguments(&canonical, &values, span)?;
                if self.call_builtin(command, &values, frame, span)?.is_none() {
                    self.host
                        .host_call(None, &canonical, values)
                        .map_err(|error| runtime_error_at(&span, error))?;
                }
            }
            S::If { .. }
            | S::While { .. }
            | S::Loop { .. }
            | S::For { .. }
            | S::Label(_)
            | S::Goto(_)
            | S::Return(_) => return self.execute_control_statement(statement, frame, main),
            S::Expression(expression) => {
                let _ = self.evaluate(expression, frame)?;
            }
            S::TailCall { .. } | S::Launch { .. } => {
                return self.execute_call_statement(statement, frame);
            }
            S::Send { channel, value } => {
                let channel = Self::channel_id(self.evaluate(channel, frame)?, span)?;
                let value = value
                    .as_ref()
                    .map(|expr| self.evaluate(expr, frame))
                    .transpose()?;
                self.host
                    .send(channel, value)
                    .map_err(|error| runtime_error_at(&span, error))?;
            }
            S::Receive { channel, target } => {
                let channel = Self::channel_id(self.evaluate(channel, frame)?, span)?;
                let value = self
                    .host
                    .receive(channel)
                    .map_err(|error| runtime_error_at(&span, error))?;
                if let Some(target) = target {
                    self.assign_target(target, value.unwrap_or(Value::Uninitialized), frame)?;
                }
            }
            S::Select(branches) => {
                let mut operations = Vec::new();
                for branch in branches {
                    operations.push(match &branch.operation {
                        syntax::SelectOperation::Send { channel, value } => {
                            let channel = self.evaluate(channel, frame)?;
                            let channel = Value::Channel(Self::channel_id(channel, span)?);
                            ChannelOperation::Send {
                                channel,
                                value: value
                                    .as_ref()
                                    .map(|expr| self.evaluate(expr, frame))
                                    .transpose()?,
                            }
                        }
                        syntax::SelectOperation::Receive { channel, .. } => {
                            let channel = self.evaluate(channel, frame)?;
                            ChannelOperation::Receive {
                                channel: Value::Channel(Self::channel_id(channel, span)?),
                            }
                        }
                    });
                }
                let selected = self
                    .host
                    .select(&operations)
                    .map_err(|error| runtime_error_at(&span, error))?;
                let branch = branches.get(selected.index).ok_or_else(|| {
                    runtime_error_at(&span, "host selected an invalid channel operation")
                })?;
                self.tick(branch.span)?;
                if let syntax::SelectOperation::Receive {
                    target: Some(target),
                    ..
                } = &branch.operation
                {
                    self.assign_target(
                        target,
                        selected.received.unwrap_or(Value::Uninitialized),
                        frame,
                    )?;
                }
                return self.execute_block(&branch.body, frame, main);
            }
            S::RegisterEvent { event, procedure } => {
                if !self.program().procedures.contains_key(procedure) {
                    return Err(runtime_error_at(
                        &span,
                        format!("undefined event procedure `{procedure}`"),
                    ));
                }
                if let Some((_, handler, handler_span)) = self
                    .pending_events
                    .iter_mut()
                    .find(|(name, _, _)| name == event)
                {
                    *handler = procedure.clone();
                    *handler_span = span;
                } else {
                    self.pending_events
                        .push((event.clone(), procedure.clone(), span));
                }
            }
            S::Shared(name) => {
                if !main {
                    return Err(runtime_error_at(
                        &span,
                        "shared declarations are only supported in the main program",
                    ));
                }
                if let Some(value) = frame.locals.remove(name) {
                    self.globals.insert(name.clone(), value);
                } else {
                    self.globals
                        .entry(name.clone())
                        .or_insert(Value::Uninitialized);
                }
                self.shared_names.insert(name.clone());
            }
            S::UseUnit(_) => {}
        }
        Ok(Flow::Continue)
    }
    fn execute_assignment_statement(
        &mut self,
        statement: &syntax::Stmt,
        frame: &mut Frame,
    ) -> Result<Flow, RuntimeError> {
        use syntax::StmtKind as S;
        match &statement.kind {
            S::Assign { target, value } => {
                let value = self.evaluate(value, frame)?;
                self.assign_target(target, value, frame)?;
            }
            _ => unreachable!("statement dispatched to the wrong execution handler"),
        }
        Ok(Flow::Continue)
    }

    fn execute_control_statement(
        &mut self,
        statement: &syntax::Stmt,
        frame: &mut Frame,
        main: bool,
    ) -> Result<Flow, RuntimeError> {
        use syntax::StmtKind as S;
        let span = statement.span;
        match &statement.kind {
            S::If {
                branches,
                otherwise,
            } => {
                for (condition, body) in branches {
                    if Self::truthy(self.evaluate(condition, frame)?, condition.span)? {
                        return self.execute_block(body, frame, main);
                    }
                }
                return self.execute_block(otherwise, frame, main);
            }
            S::While { condition, body } => {
                while Self::truthy(self.evaluate(condition, frame)?, condition.span)? {
                    self.tick(span)?;
                    match self.execute_block(body, frame, main)? {
                        Flow::Continue => {}
                        flow => return Ok(flow),
                    }
                }
            }
            S::Loop { body } => loop {
                self.tick(span)?;
                match self.execute_block(body, frame, main)? {
                    Flow::Continue => {}
                    flow => return Ok(flow),
                }
            },
            S::For {
                variable,
                start,
                end,
                step,
                descending,
                body,
            } => {
                let first = require_integer(self.evaluate(start, frame)?, start.span)?;
                let last = require_integer(self.evaluate(end, frame)?, end.span)?;
                let stride = if let Some(step) = step {
                    require_integer(self.evaluate(step, frame)?, step.span)?
                } else if *descending {
                    -1
                } else {
                    1
                };
                if stride == 0 || (*descending && stride > 0) || (!*descending && stride < 0) {
                    return Err(runtime_error_at(
                        &span,
                        "counted-loop step must be nonzero and match its direction",
                    ));
                }
                let mut value = first;
                while if *descending {
                    value >= last
                } else {
                    value <= last
                } {
                    self.assign_variable(variable, Value::Number(value as f64), frame)?;
                    self.tick(span)?;
                    match self.execute_block(body, frame, main)? {
                        Flow::Continue => {}
                        flow => return Ok(flow),
                    }
                    if value == last {
                        break;
                    }
                    let Some(next) = value.checked_add(stride) else {
                        break;
                    };
                    value = next;
                }
            }
            S::Label(_) => {}
            S::Goto(name) => return Ok(Flow::Goto(name.clone(), span)),
            S::Return(value) => {
                return Ok(Flow::Return(
                    value
                        .as_ref()
                        .map(|expr| self.evaluate(expr, frame))
                        .transpose()?,
                    span,
                ));
            }
            _ => unreachable!("statement dispatched to the wrong execution handler"),
        }
        Ok(Flow::Continue)
    }

    fn execute_call_statement(
        &mut self,
        statement: &syntax::Stmt,
        frame: &mut Frame,
    ) -> Result<Flow, RuntimeError> {
        use syntax::StmtKind as S;
        let span = statement.span;
        match &statement.kind {
            S::TailCall { name, arguments } => {
                return Ok(Flow::TailCall(
                    name.clone(),
                    self.evaluate_all(arguments, frame)?,
                    span,
                ));
            }
            S::Launch { name, arguments } => {
                let values = self.evaluate_all(arguments, frame)?;
                let parameter_count = self
                    .program()
                    .procedures
                    .get(name)
                    .map(|procedure| procedure.parameters.len())
                    .ok_or_else(|| {
                        runtime_error_at(&span, format!("undefined launch procedure `{name}`"))
                    })?;
                if parameter_count != values.len() {
                    return Err(runtime_error_at(
                        &span,
                        format!(
                            "launch of `{name}` expects {} argument(s), got {}",
                            parameter_count,
                            values.len()
                        ),
                    ));
                }
                let request = LaunchRequest {
                    procedure: name.clone(),
                    arguments: values,
                    span,
                    run: Rc::clone(self.active_run.as_ref().expect("an active run is required")),
                    turn: Rc::clone(&self.turn_valid),
                };
                self.host
                    .schedule_launch(request)
                    .map_err(|error| runtime_error_at(&span, error))?;
            }
            _ => unreachable!("statement dispatched to the wrong execution handler"),
        }
        Ok(Flow::Continue)
    }
}
