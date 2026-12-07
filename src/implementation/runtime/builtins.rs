use super::*;

impl<H: Host> Interpreter<H> {
    pub(super) fn call_builtin(
        &mut self,
        name: &str,
        arguments: &[Value],
        _frame: &mut Frame,
        span: Span,
    ) -> Result<Option<Value>, RuntimeError> {
        let canonical = canonical_builtin(name);
        let argument = |index: usize| {
            arguments.get(index).ok_or_else(|| {
                runtime_error_at(&span, format!("`{name}` is missing argument {}", index + 1))
            })
        };
        let arity = |minimum: usize, maximum: usize| -> Result<(), RuntimeError> {
            if arguments.len() < minimum || arguments.len() > maximum {
                let expected = if minimum == maximum {
                    minimum.to_string()
                } else {
                    format!("{minimum}..={maximum}")
                };
                Err(runtime_error_at(
                    &span,
                    format!(
                        "`{name}` expects {expected} argument(s), got {}",
                        arguments.len()
                    ),
                ))
            } else {
                Ok(())
            }
        };
        let number = |index: usize| -> Result<f64, RuntimeError> {
            argument(index)?.number().ok_or_else(|| {
                runtime_error_at(
                    &span,
                    format!("argument {} to `{name}` must be a number", index + 1),
                )
            })
        };
        let text = |index: usize| -> Result<&str, RuntimeError> {
            match argument(index)? {
                Value::String(value) => Ok(value),
                other => Err(runtime_error_at(
                    &span,
                    format!(
                        "argument {} to `{name}` must be a string, got {}",
                        index + 1,
                        other.kind_name()
                    ),
                )),
            }
        };
        let result = match canonical.as_str() {
            "sin" | "cos" | "tan" | "asin" | "acos" | "atan" | "sqrt" | "log10" | "ln"
            | "round" => {
                arity(1, 1)?;
                let input = number(0)?;
                let output = match canonical.as_str() {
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
                arity(2, 2)?;
                Some(Value::Number(number(0)? % number(1)?))
            }
            "random" => {
                arity(1, 1)?;
                let bound = require_integer(argument(0)?.clone(), span)?;
                if bound <= 0 {
                    return Err(runtime_error_at(&span, "random bound must be positive"));
                }
                let value = self
                    .host
                    .random(bound)
                    .map_err(|error| runtime_error_at(&span, error))?;
                if value < 0 || value >= bound {
                    return Err(runtime_error_at(
                        &span,
                        "host random value is outside the documented range [0, bound)",
                    ));
                }
                Some(Value::Number(value as f64))
            }
            "length" => {
                arity(1, 1)?;
                let length = match argument(0)? {
                    Value::String(value) => value.chars().count(),
                    Value::Array(values) => values.borrow().len(),
                    other => {
                        return Err(runtime_error_at(
                            &span,
                            format!("length is not defined for {}", other.kind_name()),
                        ));
                    }
                };
                Some(Value::Number(length as f64))
            }
            "first" | "last" => {
                arity(2, 2)?;
                let source = text(0)?;
                let count = usize::try_from(require_integer(argument(1)?.clone(), span)?)
                    .map_err(|_| runtime_error_at(&span, "string length cannot be negative"))?;
                let value = if canonical == "first" {
                    take_first_characters(source, count)
                } else {
                    take_last_characters(source, count)
                };
                Some(Value::String(value))
            }
            "mid" => {
                arity(3, 3)?;
                let source = text(0)?;
                let start = usize::try_from(require_integer(argument(1)?.clone(), span)?).map_err(
                    |_| runtime_error_at(&span, "middle-string start cannot be negative"),
                )?;
                let count = usize::try_from(require_integer(argument(2)?.clone(), span)?).map_err(
                    |_| runtime_error_at(&span, "middle-string length cannot be negative"),
                )?;
                Some(Value::String(
                    source.chars().skip(start).take(count).collect(),
                ))
            }
            "starts_with" | "ends_with" | "contains" => {
                arity(2, 2)?;
                let source = text(0)?;
                let needle = text(1)?;
                let value = match canonical.as_str() {
                    "starts_with" => source.starts_with(needle),
                    "ends_with" => source.ends_with(needle),
                    _ => source.contains(needle),
                };
                Some(Value::Boolean(value))
            }
            "split" => {
                arity(1, 2)?;
                let source = text(0)?;
                let parts: Vec<String> = if arguments.len() == 1 {
                    source.split_whitespace().map(str::to_owned).collect()
                } else {
                    source.split(text(1)?).map(str::to_owned).collect()
                };
                Some(Value::Array(Rc::new(RefCell::new(
                    parts.into_iter().map(Value::String).collect(),
                ))))
            }
            "trim" => {
                arity(1, 1)?;
                Some(Value::String(text(0)?.trim().to_owned()))
            }
            "replace" => {
                arity(3, 3)?;
                Some(Value::String(text(0)?.replace(text(1)?, text(2)?)))
            }
            "to_number" | "number" => {
                arity(1, 1)?;
                Some(Value::Number(text(0)?.trim().parse::<f64>().map_err(
                    |error| {
                        runtime_error_at(&span, format!("cannot convert text to number: {error}"))
                    },
                )?))
            }
            "to_string" => {
                arity(1, 1)?;
                Some(Value::String(argument(0)?.display_text()))
            }
            "type" => {
                arity(1, 1)?;
                Some(Value::String(argument(0)?.kind_name().to_owned()))
            }
            "constant" => {
                arity(1, 1)?;
                let constant = text(0)?;
                match constant {
                    "سطر.جديد" | "newline" => Some(Value::String("\n".to_owned())),
                    _ => None,
                }
            }
            "array" => {
                arity(1, 1)?;
                let length = usize::try_from(require_integer(argument(0)?.clone(), span)?)
                    .map_err(|_| runtime_error_at(&span, "array length cannot be negative"))?;
                Some(Value::Array(Rc::new(RefCell::new(
                    vec![Value::Uninitialized; length],
                ))))
            }
            "multi_array" => {
                arity(1, 1)?;
                let dimensions = match argument(0)? {
                    Value::Array(values) => values
                        .borrow()
                        .iter()
                        .map(|value| {
                            require_integer(value.clone(), span).and_then(|dimension| {
                                usize::try_from(dimension).map_err(|_| {
                                    runtime_error_at(&span, "array dimension cannot be negative")
                                })
                            })
                        })
                        .collect::<Result<Vec<_>, _>>()?,
                    _ => {
                        return Err(runtime_error_at(
                            &span,
                            "multidimensional array expects an array of dimensions",
                        ));
                    }
                };
                Some(make_multidimensional_array(&dimensions))
            }
            "wait" => {
                arity(1, 1)?;
                let duration = require_integer(argument(0)?.clone(), span)?;
                if duration < 0 {
                    return Err(runtime_error_at(&span, "wait duration cannot be negative"));
                }
                self.host
                    .wait(duration)
                    .map_err(|error| runtime_error_at(&span, error))?;
                Some(Value::Uninitialized)
            }
            "channel" => {
                arity(0, 0)?;
                let id = self
                    .host
                    .create_channel()
                    .map_err(|error| runtime_error_at(&span, error))?;
                Some(Value::Channel(id))
            }
            "draw_line" if arguments.len() == 5 => {
                let coords = arguments[..4]
                    .iter()
                    .cloned()
                    .map(|value| require_integer(value, span))
                    .collect::<Result<Vec<_>, _>>();
                let color = require_integer(arguments[4].clone(), span);
                if let (Ok(coords), Ok(color)) = (coords, color) {
                    self.host
                        .draw_line((coords[0], coords[1]), (coords[2], coords[3]), color)
                        .map_err(|error| runtime_error_at(&span, error))?;
                    Some(Value::Uninitialized)
                } else {
                    Some(
                        self.host
                            .host_call(None, &canonical, arguments.to_vec())
                            .map_err(|error| runtime_error_at(&span, error))?,
                    )
                }
            }
            "file_create" | "file_open" | "file_append" | "file_close" | "file_eof"
            | "clear_screen" | "clear_text" | "set_cursor" | "draw_point" | "draw_line"
            | "draw_rectangle" | "draw_circle" | "load_sprite" | "draw_sprite" | "hide_sprite"
            | "show_sprite" | "sprite_left" | "sprite_right" | "sprite_top" | "sprite_bottom"
            | "sprite_width" | "sprite_height" => Some(
                self.host
                    .host_call(None, &canonical, arguments.to_vec())
                    .map_err(|error| runtime_error_at(&span, error))?,
            ),
            _ => None,
        };
        Ok(result)
    }
}
