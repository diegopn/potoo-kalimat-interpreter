use super::*;

struct BuiltinCall<'a> {
    name: &'a str,
    arguments: &'a [Value],
    span: Span,
}

impl BuiltinCall<'_> {
    fn argument(&self, index: usize) -> Result<&Value, RuntimeError> {
        self.arguments.get(index).ok_or_else(|| {
            runtime_error_at(
                &self.span,
                format!("`{}` is missing argument {}", self.name, index + 1),
            )
        })
    }

    fn arity(&self, minimum: usize, maximum: usize) -> Result<(), RuntimeError> {
        if self.arguments.len() < minimum || self.arguments.len() > maximum {
            let expected = if minimum == maximum {
                minimum.to_string()
            } else {
                format!("{minimum}..={maximum}")
            };
            Err(runtime_error_at(
                &self.span,
                format!(
                    "`{}` expects {expected} argument(s), got {}",
                    self.name,
                    self.arguments.len()
                ),
            ))
        } else {
            Ok(())
        }
    }

    fn number(&self, index: usize) -> Result<f64, RuntimeError> {
        self.argument(index)?.number().ok_or_else(|| {
            runtime_error_at(
                &self.span,
                format!("argument {} to `{}` must be a number", index + 1, self.name),
            )
        })
    }

    fn text(&self, index: usize) -> Result<&str, RuntimeError> {
        match self.argument(index)? {
            Value::String(value) => Ok(value),
            other => Err(runtime_error_at(
                &self.span,
                format!(
                    "argument {} to `{}` must be a string, got {}",
                    index + 1,
                    self.name,
                    other.kind_name()
                ),
            )),
        }
    }
}

impl<H: Host> Interpreter<H> {
    pub(super) fn call_builtin(
        &mut self,
        name: &str,
        arguments: &[Value],
        _frame: &mut Frame,
        span: Span,
    ) -> Result<Option<Value>, RuntimeError> {
        let canonical = canonical_builtin(name);
        let call = BuiltinCall {
            name,
            arguments,
            span,
        };

        match canonical.as_str() {
            "sin" | "cos" | "tan" | "asin" | "acos" | "atan" | "sqrt" | "log10" | "ln"
            | "round" | "remainder" => Self::call_numeric_builtin(&call, &canonical),
            "length" | "first" | "last" | "mid" | "starts_with" | "ends_with" | "contains"
            | "split" | "trim" | "replace" | "to_number" | "number" | "to_string" | "type"
            | "constant" => Self::call_text_builtin(&call, &canonical),
            "array" | "multi_array" => self.call_array_builtin(&call, &canonical),
            "random" | "wait" | "channel" | "draw_line" | "file_create" | "file_open"
            | "file_append" | "file_close" | "file_eof" | "clear_screen" | "clear_text"
            | "set_cursor" | "draw_point" | "draw_rectangle" | "draw_circle" | "load_sprite"
            | "draw_sprite" | "hide_sprite" | "show_sprite" | "sprite_left" | "sprite_right"
            | "sprite_top" | "sprite_bottom" | "sprite_width" | "sprite_height" => {
                self.call_host_builtin(&call, &canonical)
            }
            _ => Ok(None),
        }
    }

    fn call_numeric_builtin(
        call: &BuiltinCall<'_>,
        canonical: &str,
    ) -> Result<Option<Value>, RuntimeError> {
        let result = match canonical {
            "sin" | "cos" | "tan" | "asin" | "acos" | "atan" | "sqrt" | "log10" | "ln"
            | "round" => {
                call.arity(1, 1)?;
                let input = call.number(0)?;
                let output = match canonical {
                    "sin" => input.sin(),
                    "cos" => input.cos(),
                    "tan" => input.tan(),
                    "asin" => input.asin(),
                    "acos" => input.acos(),
                    "atan" => input.atan(),
                    "sqrt" => input.sqrt(),
                    "log10" => input.log10(),
                    "ln" => input.ln(),
                    _ => input.round(),
                };
                Some(Value::Number(output))
            }
            "remainder" => {
                call.arity(2, 2)?;
                Some(Value::Number(call.number(0)? % call.number(1)?))
            }
            _ => None,
        };
        if matches!(result, Some(Value::Number(number)) if !number.is_finite()) {
            return Err(runtime_error_at(
                &call.span,
                format!("`{canonical}` is outside its finite domain"),
            ));
        }
        Ok(result)
    }

    fn call_text_builtin(
        call: &BuiltinCall<'_>,
        canonical: &str,
    ) -> Result<Option<Value>, RuntimeError> {
        let result = match canonical {
            "length" => {
                call.arity(1, 1)?;
                let length = match call.argument(0)? {
                    Value::String(value) => value.chars().count(),
                    Value::Array(values) => values.borrow().len(),
                    other => {
                        return Err(runtime_error_at(
                            &call.span,
                            format!("length is not defined for {}", other.kind_name()),
                        ));
                    }
                };
                Some(Value::Number(length as f64))
            }
            "first" | "last" => {
                call.arity(2, 2)?;
                let source = call.text(0)?;
                let count = usize::try_from(require_integer(call.argument(1)?.clone(), call.span)?)
                    .map_err(|_| {
                        runtime_error_at(&call.span, "string length cannot be negative")
                    })?;
                let value = if canonical == "first" {
                    take_first_characters(source, count)
                } else {
                    take_last_characters(source, count)
                };
                Some(Value::String(value))
            }
            "mid" => {
                call.arity(3, 3)?;
                let source = call.text(0)?;
                let start = usize::try_from(require_integer(call.argument(1)?.clone(), call.span)?)
                    .map_err(|_| {
                        runtime_error_at(&call.span, "middle-string start cannot be negative")
                    })?;
                let count = usize::try_from(require_integer(call.argument(2)?.clone(), call.span)?)
                    .map_err(|_| {
                        runtime_error_at(&call.span, "middle-string length cannot be negative")
                    })?;
                Some(Value::String(
                    source.chars().skip(start).take(count).collect(),
                ))
            }
            "starts_with" | "ends_with" | "contains" => {
                call.arity(2, 2)?;
                let source = call.text(0)?;
                let needle = call.text(1)?;
                let value = match canonical {
                    "starts_with" => source.starts_with(needle),
                    "ends_with" => source.ends_with(needle),
                    _ => source.contains(needle),
                };
                Some(Value::Boolean(value))
            }
            "split" => {
                call.arity(1, 2)?;
                let source = call.text(0)?;
                let parts: Vec<String> = if call.arguments.len() == 1 {
                    source.split_whitespace().map(str::to_owned).collect()
                } else {
                    source.split(call.text(1)?).map(str::to_owned).collect()
                };
                Some(Value::Array(Rc::new(RefCell::new(
                    parts.into_iter().map(Value::String).collect(),
                ))))
            }
            "trim" => {
                call.arity(1, 1)?;
                Some(Value::String(call.text(0)?.trim().to_owned()))
            }
            "replace" => {
                call.arity(3, 3)?;
                Some(Value::String(
                    call.text(0)?.replace(call.text(1)?, call.text(2)?),
                ))
            }
            "to_number" | "number" => {
                call.arity(1, 1)?;
                let number = call.text(0)?.trim().parse::<f64>().map_err(|error| {
                    runtime_error_at(
                        &call.span,
                        format!("cannot convert text to number: {error}"),
                    )
                })?;
                if !number.is_finite() {
                    return Err(runtime_error_at(&call.span, "number is not finite"));
                }
                Some(Value::Number(number))
            }
            "to_string" => {
                call.arity(1, 1)?;
                Some(Value::String(call.argument(0)?.display_text()))
            }
            "type" => {
                call.arity(1, 1)?;
                Some(Value::String(call.argument(0)?.kind_name().to_owned()))
            }
            "constant" => {
                call.arity(1, 1)?;
                match call.text(0)? {
                    "سطر.جديد" | "newline" => Some(Value::String("\n".to_owned())),
                    _ => None,
                }
            }
            _ => None,
        };
        Ok(result)
    }

    fn call_array_builtin(
        &mut self,
        call: &BuiltinCall<'_>,
        canonical: &str,
    ) -> Result<Option<Value>, RuntimeError> {
        let result = match canonical {
            "array" => {
                call.arity(1, 1)?;
                let length =
                    usize::try_from(require_integer(call.argument(0)?.clone(), call.span)?)
                        .map_err(|_| {
                            runtime_error_at(&call.span, "array length cannot be negative")
                        })?;
                Some(self.array_memory.allocate(&[length], call.span)?)
            }
            "multi_array" => {
                call.arity(1, 1)?;
                let dimensions = match call.argument(0)? {
                    Value::Array(values) => {
                        let values = values.borrow();
                        if values.len() > 16 {
                            return Err(runtime_error_at(
                                &call.span,
                                "array dimensions exceed 16 levels",
                            ));
                        }
                        values
                            .iter()
                            .map(|value| {
                                require_integer(value.clone(), call.span).and_then(|dimension| {
                                    usize::try_from(dimension).map_err(|_| {
                                        runtime_error_at(
                                            &call.span,
                                            "array dimension cannot be negative",
                                        )
                                    })
                                })
                            })
                            .collect::<Result<Vec<_>, _>>()?
                    }
                    _ => {
                        return Err(runtime_error_at(
                            &call.span,
                            "multidimensional array expects an array of dimensions",
                        ));
                    }
                };
                Some(self.array_memory.allocate(&dimensions, call.span)?)
            }
            _ => None,
        };
        Ok(result)
    }

    fn call_host_builtin(
        &mut self,
        call: &BuiltinCall<'_>,
        canonical: &str,
    ) -> Result<Option<Value>, RuntimeError> {
        validate_graphics_arguments(canonical, call.arguments, call.span)?;
        let result = match canonical {
            "random" => {
                call.arity(1, 1)?;
                let bound = require_integer(call.argument(0)?.clone(), call.span)?;
                if bound <= 0 {
                    return Err(runtime_error_at(
                        &call.span,
                        "random bound must be positive",
                    ));
                }
                let value = self
                    .host
                    .random(bound)
                    .map_err(|error| runtime_error_at(&call.span, error))?;
                if value < 0 || value >= bound {
                    return Err(runtime_error_at(
                        &call.span,
                        "host random value is outside the documented range [0, bound)",
                    ));
                }
                Some(Value::Number(value as f64))
            }
            "wait" => {
                call.arity(1, 1)?;
                let duration = require_integer(call.argument(0)?.clone(), call.span)?;
                if duration < 0 {
                    return Err(runtime_error_at(
                        &call.span,
                        "wait duration cannot be negative",
                    ));
                }
                self.host
                    .wait(duration)
                    .map_err(|error| runtime_error_at(&call.span, error))?;
                Some(Value::Uninitialized)
            }
            "channel" => {
                call.arity(0, 0)?;
                let id = self
                    .host
                    .create_channel()
                    .map_err(|error| runtime_error_at(&call.span, error))?;
                Some(Value::Channel(id))
            }
            "draw_line" if call.arguments.len() == 5 => {
                let coords = call.arguments[..4]
                    .iter()
                    .cloned()
                    .map(|value| require_integer(value, call.span))
                    .collect::<Result<Vec<_>, _>>();
                let color = require_integer(call.arguments[4].clone(), call.span);
                if let (Ok(coords), Ok(color)) = (coords, color) {
                    self.host
                        .draw_line((coords[0], coords[1]), (coords[2], coords[3]), color)
                        .map_err(|error| runtime_error_at(&call.span, error))?;
                    Some(Value::Uninitialized)
                } else {
                    Some(
                        self.host
                            .host_call(None, canonical, call.arguments.to_vec())
                            .map_err(|error| runtime_error_at(&call.span, error))?,
                    )
                }
            }
            "file_create" | "file_open" | "file_append" | "file_close" | "file_eof"
            | "clear_screen" | "clear_text" | "set_cursor" | "draw_point" | "draw_line"
            | "draw_rectangle" | "draw_circle" | "load_sprite" | "draw_sprite" | "hide_sprite"
            | "show_sprite" | "sprite_left" | "sprite_right" | "sprite_top" | "sprite_bottom"
            | "sprite_width" | "sprite_height" => Some(
                self.host
                    .host_call(None, canonical, call.arguments.to_vec())
                    .map_err(|error| runtime_error_at(&call.span, error))?,
            ),
            _ => None,
        };
        Ok(result)
    }
}
