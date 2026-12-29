use super::*;

impl<H: Host> Interpreter<H> {
    pub(super) fn evaluate_all(
        &mut self,
        expressions: &[syntax::Expr],
        frame: &mut Frame,
    ) -> Result<Vec<Value>, RuntimeError> {
        expressions
            .iter()
            .map(|expression| self.evaluate(expression, frame))
            .collect()
    }

    pub(super) fn channel_id(value: Value, span: Span) -> Result<u64, RuntimeError> {
        match value {
            Value::Channel(id) => Ok(id),
            _ => Err(runtime_error_at(&span, "expected a channel value")),
        }
    }

    pub(super) fn assign_target(
        &mut self,
        target: &syntax::Target,
        value: Value,
        frame: &mut Frame,
    ) -> Result<(), RuntimeError> {
        use syntax::TargetKind as T;
        match &target.kind {
            T::Variable(name) => self.assign_variable(name, value, frame),
            T::Index { object, indices } => {
                let object = self.evaluate(object, frame)?;
                let index_values = self.evaluate_all(indices, frame)?;
                self.set_index(object, &index_values, value, target.span)
            }
            T::Field { object, name } => {
                let object = self.evaluate(object, frame)?;
                match object {
                    Value::Object(object) => {
                        if !object.borrow().fields.contains_key(name) {
                            return Err(runtime_error_at(
                                &target.span,
                                format!("undefined field `{name}`"),
                            ));
                        }
                        if would_create_cycle(&value, &Value::Object(Rc::clone(&object)))
                            .map_err(|error| runtime_error_at(&target.span, error))?
                        {
                            return Err(runtime_error_at(
                                &target.span,
                                "cyclic values are not supported",
                            ));
                        }
                        object.borrow_mut().fields.insert(name.clone(), value);
                        Ok(())
                    }
                    other => Err(runtime_error_at(
                        &target.span,
                        format!("cannot assign field `{name}` on {}", other.kind_name()),
                    )),
                }
            }
        }
    }

    pub(super) fn assign_variable(
        &mut self,
        name: &str,
        value: Value,
        frame: &mut Frame,
    ) -> Result<(), RuntimeError> {
        if frame.locals.contains_key(name) || !self.shared_names.contains(name) {
            frame.locals.insert(name.to_owned(), value);
        } else {
            self.globals.insert(name.to_owned(), value);
        }
        Ok(())
    }
}
