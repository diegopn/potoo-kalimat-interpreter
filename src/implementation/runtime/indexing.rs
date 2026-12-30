use super::*;

impl<H: Host> Interpreter<H> {
    pub(super) fn get_index(
        &self,
        object: Value,
        indices: &[Value],
        span: Span,
    ) -> Result<Value, RuntimeError> {
        if indices.is_empty() {
            return Err(runtime_error_at(&span, "index expects at least one value"));
        }
        let mut current = object;
        for index in indices {
            current = match current {
                Value::Array(values) => {
                    let index = require_integer(index.clone(), span)?;
                    if index < 1 {
                        return Err(runtime_error_at(&span, "array indices start at one"));
                    }
                    values
                        .borrow()
                        .get((index - 1) as usize)
                        .cloned()
                        .ok_or_else(|| runtime_error_at(&span, "array index is out of range"))?
                }
                Value::Dictionary(values) => {
                    validate_dictionary_key(index)
                        .map_err(|error| runtime_error_at(&span, error))?;
                    let value = values
                        .borrow()
                        .iter()
                        .find(|(key, _)| dictionary_key_equal(key, index))
                        .map(|(_, value)| value.clone());
                    value.ok_or_else(|| runtime_error_at(&span, "dictionary key does not exist"))?
                }
                other => {
                    return Err(runtime_error_at(
                        &span,
                        format!("cannot index {}", other.kind_name()),
                    ));
                }
            };
        }
        if matches!(current, Value::Uninitialized) {
            return Err(runtime_error_at(&span, "array element has no value"));
        }
        Ok(current)
    }

    pub(super) fn set_index(
        &mut self,
        object: Value,
        indices: &[Value],
        value: Value,
        span: Span,
    ) -> Result<(), RuntimeError> {
        if indices.is_empty() {
            return Err(runtime_error_at(&span, "index expects at least one value"));
        }
        let mut current = object;
        for index in &indices[..indices.len() - 1] {
            current = match current {
                Value::Array(values) => {
                    let index = require_integer(index.clone(), span)?;
                    if index < 1 {
                        return Err(runtime_error_at(&span, "array indices start at one"));
                    }
                    values
                        .borrow()
                        .get((index - 1) as usize)
                        .cloned()
                        .ok_or_else(|| runtime_error_at(&span, "array index is out of range"))?
                }
                Value::Dictionary(values) => values
                    .borrow()
                    .iter()
                    .find(|(key, _)| dictionary_key_equal(key, index))
                    .map(|(_, value)| value.clone())
                    .ok_or_else(|| runtime_error_at(&span, "dictionary key does not exist"))?,
                other => {
                    return Err(runtime_error_at(
                        &span,
                        format!("cannot index {}", other.kind_name()),
                    ));
                }
            };
        }
        let last = indices.last().expect("nonempty indices");
        if would_create_cycle(&value, &current).map_err(|error| runtime_error_at(&span, error))? {
            return Err(runtime_error_at(&span, "cyclic values are not supported"));
        }
        match current {
            Value::Array(values) => {
                let index = require_integer(last.clone(), span)?;
                if index < 1 {
                    return Err(runtime_error_at(&span, "array indices start at one"));
                }
                let mut values = values.borrow_mut();
                let slot = values
                    .get_mut((index - 1) as usize)
                    .ok_or_else(|| runtime_error_at(&span, "array index is out of range"))?;
                *slot = value;
                Ok(())
            }
            Value::Dictionary(values) => {
                validate_dictionary_key(last).map_err(|error| runtime_error_at(&span, error))?;
                let mut values = values.borrow_mut();
                if let Some((_, stored)) = values
                    .iter_mut()
                    .find(|(key, _)| dictionary_key_equal(key, last))
                {
                    *stored = value;
                } else {
                    let key = copy_dictionary_key(last)
                        .map_err(|error| runtime_error_at(&span, error))?;
                    values.push((key, value));
                }
                Ok(())
            }
            other => Err(runtime_error_at(
                &span,
                format!("cannot assign index on {}", other.kind_name()),
            )),
        }
    }
}
