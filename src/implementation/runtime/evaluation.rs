use super::*;

impl<H: Host> Interpreter<H> {
    pub(super) fn evaluate(
        &mut self,
        expression: &syntax::Expr,
        frame: &mut Frame,
    ) -> Result<Value, RuntimeError> {
        use syntax::ExprKind as E;
        let span = expression.span;
        match &expression.kind {
            E::Number(number) => Ok(Value::Number(*number)),
            E::String(value) => Ok(Value::String(value.clone())),
            E::Boolean(value) => Ok(Value::Boolean(*value)),
            E::Variable(name) => self.lookup_variable(name, frame, span),
            E::Array(items) => Ok(Value::Array(Rc::new(RefCell::new(
                self.evaluate_all(items, frame)?,
            )))),
            E::Dictionary(entries) => {
                let mut values = Vec::with_capacity(entries.len());
                for (key_expression, value_expression) in entries {
                    let key = self.evaluate(key_expression, frame)?;
                    let key = copy_dictionary_key(&key)
                        .map_err(|error| runtime_error_at(&key_expression.span, error))?;
                    let value = self.evaluate(value_expression, frame)?;
                    values.push((key, value));
                }
                Ok(Value::Dictionary(Rc::new(RefCell::new(values))))
            }
            E::Unary { operator, value } => {
                let value = self.evaluate(value, frame)?;
                match operator {
                    syntax::UnaryOp::Negate => value
                        .number()
                        .map(|number| Value::Number(-number))
                        .ok_or_else(|| runtime_error_at(&span, "unary minus expects a number")),
                    syntax::UnaryOp::Not => {
                        Self::truthy(value, span).map(|truth| Value::Boolean(!truth))
                    }
                }
            }
            E::Binary {
                left,
                operator,
                right,
            } => {
                let left_value = self.evaluate(left, frame)?;
                match operator {
                    syntax::BinaryOp::And => {
                        if !Self::truthy(left_value, left.span)? {
                            return Ok(Value::Boolean(false));
                        }
                        return Self::truthy(self.evaluate(right, frame)?, right.span)
                            .map(Value::Boolean);
                    }
                    syntax::BinaryOp::Or => {
                        if Self::truthy(left_value, left.span)? {
                            return Ok(Value::Boolean(true));
                        }
                        return Self::truthy(self.evaluate(right, frame)?, right.span)
                            .map(Value::Boolean);
                    }
                    syntax::BinaryOp::Nor => {
                        if Self::truthy(left_value, left.span)? {
                            return Ok(Value::Boolean(false));
                        }
                        return Self::truthy(self.evaluate(right, frame)?, right.span)
                            .map(|right| Value::Boolean(!right));
                    }
                    _ => {}
                }
                let right_value = self.evaluate(right, frame)?;
                apply_binary(
                    left_value,
                    *operator,
                    right_value,
                    span,
                    &self.program().classes,
                )
            }
            E::Call { name, arguments } => {
                let values = self.evaluate_all(arguments, frame)?;
                self.call_expression(name, values, frame, span)
            }
            E::Index { object, indices } => {
                let object = self.evaluate(object, frame)?;
                let indices = self.evaluate_all(indices, frame)?;
                self.get_index(object, &indices, span)
            }
            E::Field { object, name } => {
                let object = self.evaluate(object, frame)?;
                match object {
                    Value::Object(object) => object
                        .borrow()
                        .fields
                        .get(name)
                        .cloned()
                        .filter(|value| !matches!(value, Value::Uninitialized))
                        .ok_or_else(|| {
                            runtime_error_at(&span, format!("undefined field `{name}`"))
                        }),
                    other => Err(runtime_error_at(
                        &span,
                        format!("cannot read field `{name}` from {}", other.kind_name()),
                    )),
                }
            }
            E::MethodCall {
                object,
                name,
                arguments,
            } => {
                let receiver = self.evaluate(object, frame)?;
                let arguments = self.evaluate_all(arguments, frame)?;
                self.call_method(receiver, name, arguments, frame, span)
            }
            E::NewObject(name) => self.new_object(name, span),
            E::NewWidget(name) => self
                .host
                .host_call(None, "new_widget", vec![Value::String(name.clone())])
                .map_err(|error| runtime_error_at(&span, error)),
        }
    }

    pub(super) fn lookup_variable(
        &self,
        name: &str,
        frame: &Frame,
        span: Span,
    ) -> Result<Value, RuntimeError> {
        if let Some(value) = frame.locals.get(name) {
            return if matches!(value, Value::Uninitialized) {
                Err(runtime_error_at(
                    &span,
                    format!("variable `{name}` has no value"),
                ))
            } else {
                Ok(value.clone())
            };
        }
        if let Some(value) = self.globals.get(name) {
            return if matches!(value, Value::Uninitialized) {
                Err(runtime_error_at(
                    &span,
                    format!("shared variable `{name}` has no value"),
                ))
            } else {
                Ok(value.clone())
            };
        }
        if self.program().classes.contains_key(name) {
            return Ok(Value::Class(name.to_owned()));
        }
        if is_type_name(name) {
            return Ok(Value::TypeName(name.to_owned()));
        }
        Err(runtime_error_at(
            &span,
            format!("undefined variable `{name}`"),
        ))
    }

    pub(super) fn truthy(value: Value, span: Span) -> Result<bool, RuntimeError> {
        match value {
            Value::Boolean(value) => Ok(value),
            other => Err(runtime_error_at(
                &span,
                format!("condition must be boolean, got {}", other.kind_name()),
            )),
        }
    }

    pub(super) fn call_expression(
        &mut self,
        name: &str,
        arguments: Vec<Value>,
        frame: &mut Frame,
        span: Span,
    ) -> Result<Value, RuntimeError> {
        if self.program().functions.contains_key(name) {
            return self
                .invoke(name, arguments, span, true)
                .map(|value| value.unwrap_or(Value::Uninitialized));
        }
        if self.program().procedures.contains_key(name) {
            return self
                .invoke(name, arguments, span, false)
                .map(|value| value.unwrap_or(Value::Uninitialized));
        }
        if let Some(value) = self.call_builtin(name, &arguments, frame, span)? {
            return Ok(value);
        }
        self.host
            .host_call(None, name, arguments)
            .map_err(|error| runtime_error_at(&span, error))
    }

    pub(super) fn call_method(
        &mut self,
        receiver: Value,
        name: &str,
        arguments: Vec<Value>,
        frame: &mut Frame,
        span: Span,
    ) -> Result<Value, RuntimeError> {
        if let Value::Object(object) = &receiver {
            let class_name = object.borrow().class_name.clone();
            if let Some(method) = self.find_method(&class_name, name) {
                if let Some(signature) = self.find_method_signature(&class_name, name)
                    && (signature.parameters.len() != method.parameters.len()
                        || signature.returns_value != method.returns_value)
                {
                    return Err(runtime_error_at(
                        &method.span,
                        format!("method {name} does not match its declared signature"),
                    ));
                }
                if method.parameters.len() != arguments.len() {
                    return Err(runtime_error_at(
                        &span,
                        format!(
                            "method `{name}` expects {} argument(s), got {}",
                            method.parameters.len(),
                            arguments.len()
                        ),
                    ));
                }
                let receiver_name = method.receiver.clone();
                let parameters = Arc::clone(&method.parameters);
                let body = Arc::clone(&method.body);
                let returns_value = method.returns_value;
                let method_span = method.span;
                self.depth += 1;
                if self.depth > MAX_CALL_DEPTH {
                    self.depth -= 1;
                    return Err(runtime_error_at(&span, "maximum call depth exceeded"));
                }
                let result = (|| {
                    let mut method_frame = Frame::default();
                    method_frame.locals.insert(receiver_name, receiver.clone());
                    for (parameter, value) in parameters.iter().zip(arguments) {
                        method_frame.locals.insert(parameter.clone(), value);
                    }
                    match self.execute_block(&body, &mut method_frame, false)? {
                        Flow::Return(value, return_span) => {
                            if returns_value {
                                value.ok_or_else(|| {
                                    runtime_error_at(&return_span, "method returned no value")
                                })
                            } else {
                                Ok(Value::Uninitialized)
                            }
                        }
                        Flow::Continue if returns_value => Err(runtime_error_at(
                            &method_span,
                            format!("method `{name}` did not return a value"),
                        )),
                        Flow::Continue => Ok(Value::Uninitialized),
                        Flow::TailCall(tail, values, tail_span) => self
                            .invoke(&tail, values, tail_span, returns_value)
                            .map(|value| value.unwrap_or(Value::Uninitialized)),
                        Flow::Goto(label, goto_span) => Err(runtime_error_at(
                            &goto_span,
                            format!("undefined label `{label}`"),
                        )),
                    }
                })();
                self.depth = self.depth.saturating_sub(1);
                return result;
            }
            if self.program().classes.contains_key(&class_name) {
                if let Some(signature) = self.find_method_signature(&class_name, name) {
                    if signature.parameters.len() != arguments.len() {
                        return Err(runtime_error_at(
                            &self.program().classes[&class_name].span,
                            format!(
                                "method `{name}` expects {} argument(s), got {}",
                                signature.parameters.len(),
                                arguments.len()
                            ),
                        ));
                    }
                    let _returns_value = signature.returns_value;
                    return Err(runtime_error_at(
                        &self.program().classes[&class_name].span,
                        format!("declared method `{}` has no implementation", signature.name),
                    ));
                }
                return Err(runtime_error_at(
                    &span,
                    format!("class `{class_name}` has no method `{name}`"),
                ));
            }
        }
        if let Some(value) = self.call_builtin(name, &arguments, frame, span)? {
            return Ok(value);
        }
        self.host
            .host_call(Some(receiver), name, arguments)
            .map_err(|error| runtime_error_at(&span, error))
    }

    pub(super) fn invoke(
        &mut self,
        initial_name: &str,
        initial_arguments: Vec<Value>,
        span: Span,
        must_return: bool,
    ) -> Result<Option<Value>, RuntimeError> {
        let mut name = initial_name.to_owned();
        let mut arguments = initial_arguments;
        let mut call_span = span;
        loop {
            let (procedure, returns_value) =
                if let Some(function) = self.program().functions.get(&name) {
                    (function.clone(), true)
                } else if let Some(procedure) = self.program().procedures.get(&name) {
                    (procedure.clone(), false)
                } else {
                    return Err(runtime_error_at(
                        &call_span,
                        format!("undefined procedure or function `{name}`"),
                    ));
                };
            if procedure.parameters.len() != arguments.len() {
                return Err(runtime_error_at(
                    &call_span,
                    format!(
                        "`{name}` expects {} argument(s), got {}",
                        procedure.parameters.len(),
                        arguments.len()
                    ),
                ));
            }
            self.depth += 1;
            if self.depth > MAX_CALL_DEPTH {
                self.depth -= 1;
                return Err(runtime_error_at(&call_span, "maximum call depth exceeded"));
            }
            let mut frame = Frame::default();
            for (parameter, value) in procedure.parameters.iter().zip(arguments.drain(..)) {
                frame.locals.insert(parameter.clone(), value);
            }
            let flow = self.execute_block(&procedure.body, &mut frame, false);
            self.depth = self.depth.saturating_sub(1);
            match flow? {
                Flow::Continue if returns_value || must_return => {
                    return Err(runtime_error_at(
                        &procedure.span,
                        format!("function `{name}` did not return a value"),
                    ));
                }
                Flow::Continue => return Ok(None),
                Flow::Return(value, return_span) => {
                    if returns_value || must_return {
                        return value.map(Some).ok_or_else(|| {
                            runtime_error_at(
                                &return_span,
                                format!("function `{name}` returned no value"),
                            )
                        });
                    }
                    return Ok(None);
                }
                Flow::TailCall(next, values, tail_span) => {
                    name = next;
                    arguments = values;
                    call_span = tail_span;
                }
                Flow::Goto(label, goto_span) => {
                    return Err(runtime_error_at(
                        &goto_span,
                        format!("undefined label `{label}`"),
                    ));
                }
            }
        }
    }
}
