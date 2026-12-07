use super::*;

pub(super) fn canonical_builtin(name: &str) -> String {
    let lower = name.to_lowercase();
    match lower.as_str() {
        "جا" => "sin",
        "جتا" => "cos",
        "ظا" => "tan",
        "معكوس.جا" => "asin",
        "معكوس.جتا" => "acos",
        "معكوس.ظا" => "atan",
        "جذر" => "sqrt",
        "لو" => "log10",
        "لو.ه" => "ln",
        "تقريب" => "round",
        "باقي.قسمة" => "remainder",
        "عشوائي" => "random",
        "طول" | "عدد" => "length",
        "أول" => "first",
        "آخر" => "last",
        "وسط" => "mid",
        "يبدأ" => "starts_with",
        "ينتهي" => "ends_with",
        "يحتوي" => "contains",
        "تفصيص" => "split",
        "تقليم" => "trim",
        "تبديل" => "replace",
        "رقم" | "كعدد" => "to_number",
        "حرف" => "character",
        "كنص" => "to_string",
        "نوع" => "type",
        "الثابت" => "constant",
        "مصفوفة" => "array",
        "مصفوفة.متعددة" => "multi_array",
        "انتظر" => "wait",
        "قناة" => "channel",
        "انشيء.ملف" => "file_create",
        "افتح.ملف" => "file_open",
        "الحق.بملف" => "file_append",
        "اغلق.ملف" => "file_close",
        "نهاية.الملف" => "file_eof",
        "امسح.الشاشة" => "clear_screen",
        "امسح.الكتابة" => "clear_text",
        "حدد.مكان.المؤشر" => "set_cursor",
        "ارسم.نقطة" => "draw_point",
        "ارسم.خط" => "draw_line",
        "ارسم.مستطيل" => "draw_rectangle",
        "ارسم.دائرة" => "draw_circle",
        "حمل.طيف" => "load_sprite",
        "ارسم.طيف" => "draw_sprite",
        "اخف.طيف" => "hide_sprite",
        "اظهر.طيف" => "show_sprite",
        "يمين.الطيف" => "sprite_right",
        "يسار.الطيف" => "sprite_left",
        "قمة.الطيف" => "sprite_top",
        "قاع.الطيف" => "sprite_bottom",
        "عرض.الطيف" => "sprite_width",
        "ارتفاع.الطيف" => "sprite_height",
        "sqrt" | "sin" | "cos" | "tan" | "asin" | "acos" | "atan" | "log10" | "ln" | "round"
        | "remainder" | "random" | "length" | "first" | "last" | "mid" | "starts_with"
        | "ends_with" | "contains" | "split" | "trim" | "replace" | "to_number" | "number"
        | "to_string" | "character" | "type" | "constant" | "array" | "multi_array" | "wait"
        | "channel" | "file_create" | "file_open" | "file_append" | "file_close" | "file_eof"
        | "clear_screen" | "clear_text" | "set_cursor" | "draw_point" | "draw_line"
        | "draw_rectangle" | "draw_circle" | "load_sprite" | "draw_sprite" | "hide_sprite"
        | "show_sprite" | "sprite_left" | "sprite_right" | "sprite_top" | "sprite_bottom"
        | "sprite_width" | "sprite_height" => lower.as_str(),
        _ => return name.to_owned(),
    }
    .to_owned()
}

pub(super) fn require_integer(value: Value, span: Span) -> Result<i64, RuntimeError> {
    match value {
        Value::Number(number)
            if number.is_finite()
                && number.fract() == 0.0
                && number >= i64::MIN as f64
                && number <= i64::MAX as f64 =>
        {
            Ok(number as i64)
        }
        other => Err(runtime_error_at(
            &span,
            format!("expected an integer, got {}", other.kind_name()),
        )),
    }
}

pub(super) fn coerce_number(value: Value) -> Result<Value, String> {
    match value {
        Value::Number(_) => Ok(value),
        Value::String(text) => text
            .trim()
            .parse::<f64>()
            .map(Value::Number)
            .map_err(|error| format!("input is not numeric: {error}")),
        other => Err(format!("cannot convert {} to a number", other.kind_name())),
    }
}

pub(super) fn make_multidimensional_array(dimensions: &[usize]) -> Value {
    let length = dimensions.first().copied().unwrap_or(0);
    let items = (0..length)
        .map(|_| {
            if dimensions.len() <= 1 {
                Value::Uninitialized
            } else {
                make_multidimensional_array(&dimensions[1..])
            }
        })
        .collect();
    Value::Array(Rc::new(RefCell::new(items)))
}

pub(super) fn is_type_name(name: &str) -> bool {
    matches!(
        name.to_lowercase().as_str(),
        "integer"
            | "number"
            | "real"
            | "string"
            | "text"
            | "boolean"
            | "bool"
            | "array"
            | "dictionary"
            | "object"
            | "عدد"
            | "نص"
            | "منطقي"
            | "مصفوفة"
            | "قاموس"
            | "كائن"
    )
}

pub(super) fn apply_binary(
    left: Value,
    operator: syntax::BinaryOp,
    right: Value,
    span: Span,
    classes: &HashMap<String, syntax::ClassDef>,
) -> Result<Value, RuntimeError> {
    use syntax::BinaryOp as B;
    let number_pair = || match (&left, &right) {
        (Value::Number(a), Value::Number(b)) => Ok((*a, *b)),
        _ => Err(runtime_error_at(
            &span,
            "arithmetic operator expects numbers",
        )),
    };
    let result = match operator {
        B::Add => match (&left, &right) {
            (Value::Number(a), Value::Number(b)) => Value::Number(a + b),
            (Value::String(a), Value::String(b)) => Value::String(format!("{a}{b}")),
            _ => {
                return Err(runtime_error_at(
                    &span,
                    "addition expects two numbers or two strings",
                ));
            }
        },
        B::Subtract => {
            let (a, b) = number_pair()?;
            Value::Number(a - b)
        }
        B::Multiply => {
            let (a, b) = number_pair()?;
            Value::Number(a * b)
        }
        B::Divide => {
            let (a, b) = number_pair()?;
            if b == 0.0 {
                return Err(runtime_error_at(&span, "division by zero"));
            }
            Value::Number(a / b)
        }
        B::Equal => Value::Boolean(left == right),
        B::NotEqual => Value::Boolean(left != right),
        B::Less | B::LessEqual | B::Greater | B::GreaterEqual => {
            let ordering = match (&left, &right) {
                (Value::Number(a), Value::Number(b)) => a.partial_cmp(b),
                (Value::String(a), Value::String(b)) => Some(a.cmp(b)),
                _ => {
                    return Err(runtime_error_at(
                        &span,
                        "comparison expects two numbers or two strings",
                    ));
                }
            }
            .ok_or_else(|| runtime_error_at(&span, "values cannot be ordered"))?;
            Value::Boolean(match operator {
                B::Less => ordering.is_lt(),
                B::LessEqual => !ordering.is_gt(),
                B::Greater => ordering.is_gt(),
                B::GreaterEqual => !ordering.is_lt(),
                _ => unreachable!(),
            })
        }
        B::IsA => Value::Boolean(value_is_a(&left, &right, classes)),
        B::And | B::Or | B::Nor => {
            return Err(runtime_error_at(
                &span,
                "logical operators require boolean evaluation",
            ));
        }
    };
    Ok(result)
}

pub(super) fn value_is_a(
    value: &Value,
    type_value: &Value,
    classes: &HashMap<String, syntax::ClassDef>,
) -> bool {
    let type_name = match type_value {
        Value::TypeName(name) | Value::Class(name) | Value::String(name) => name.to_lowercase(),
        _ => return false,
    };
    let actual = match value {
        Value::Number(number) if number.fract() == 0.0 => "integer",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Boolean(_) => "boolean",
        Value::Array(_) => "array",
        Value::Dictionary(_) => "dictionary",
        Value::Object(object) => {
            return class_is_a(
                &object.borrow().class_name,
                &type_name,
                classes,
                &mut HashSet::new(),
            );
        }
        Value::Channel(_) => "channel",
        Value::File(_) => "file",
        Value::Class(_) => "class",
        Value::TypeName(_) => "type",
        Value::Uninitialized => "uninitialized",
    };
    actual == type_name
        || (actual == "integer" && type_name == "number")
        || (actual == "string" && type_name == "text")
        || (actual == "boolean" && type_name == "bool")
}

pub(super) fn class_is_a(
    class_name: &str,
    target: &str,
    classes: &HashMap<String, syntax::ClassDef>,
    seen: &mut HashSet<String>,
) -> bool {
    if class_name.to_lowercase() == target {
        return true;
    }
    if !seen.insert(class_name.to_owned()) {
        return false;
    }
    classes.get(class_name).is_some_and(|class| {
        class
            .bases
            .iter()
            .any(|base| class_is_a(base, target, classes, seen))
    })
}

pub(super) fn validate_dictionary_key(value: &Value) -> Result<(), String> {
    validate_dictionary_key_inner(value, &mut HashSet::new())
}

pub(super) fn validate_dictionary_key_inner(
    value: &Value,
    seen_arrays: &mut HashSet<usize>,
) -> Result<(), String> {
    match value {
        Value::Number(number) if number.is_finite() && number.fract() == 0.0 => Ok(()),
        Value::String(_) => Ok(()),
        Value::Number(_) => Err("dictionary numeric keys must be integers".to_owned()),
        Value::Array(values) => {
            let identity = Rc::as_ptr(values) as usize;
            if !seen_arrays.insert(identity) {
                return Ok(());
            }
            for element in values.borrow().iter() {
                validate_dictionary_key_inner(element, seen_arrays)?;
            }
            seen_arrays.remove(&identity);
            Ok(())
        }
        other => Err(format!(
            "{} values are not supported as dictionary keys",
            other.kind_name()
        )),
    }
}

pub(super) fn validate_graphics_arguments(
    command: &str,
    arguments: &[Value],
    span: Span,
) -> Result<(), RuntimeError> {
    let (color_index, fill_index) = match command {
        "draw_point" => (Some(2), None),
        "draw_line" => (Some(4), None),
        "draw_rectangle" => (Some(4), Some(5)),
        "draw_circle" => (Some(3), Some(4)),
        _ => return Ok(()),
    };
    if let Some(index) = color_index {
        if let Some(value) = arguments
            .get(index)
            .filter(|value| !matches!(value, Value::Uninitialized))
        {
            let color = require_integer(value.clone(), span)?;
            if !(0..=15).contains(&color) {
                return Err(runtime_error_at(
                    &span,
                    "graphics color must be between 0 and 15",
                ));
            }
        }
    }
    if let Some(index) = fill_index {
        if let Some(value) = arguments
            .get(index)
            .filter(|value| !matches!(value, Value::Uninitialized))
        {
            if !matches!(value, Value::Boolean(_)) {
                return Err(runtime_error_at(
                    &span,
                    "graphics fill option must be boolean",
                ));
            }
        }
    }
    Ok(())
}

pub(super) fn dictionary_key_equal(left: &Value, right: &Value) -> bool {
    key_equal_inner(left, right, &mut HashSet::new())
}

pub(super) fn key_equal_inner(
    left: &Value,
    right: &Value,
    seen: &mut HashSet<(usize, usize)>,
) -> bool {
    match (left, right) {
        (Value::Number(a), Value::Number(b)) => a == b,
        (Value::String(a), Value::String(b)) => a == b,
        (Value::Array(a), Value::Array(b)) => {
            let pair = (Rc::as_ptr(a) as usize, Rc::as_ptr(b) as usize);
            if Rc::ptr_eq(a, b) || !seen.insert(pair) {
                return true;
            }
            let a_values = a.borrow();
            let b_values = b.borrow();
            a_values.len() == b_values.len()
                && a_values
                    .iter()
                    .zip(b_values.iter())
                    .all(|(a, b)| key_equal_inner(a, b, seen))
        }
        _ => false,
    }
}

pub(super) fn runtime_error(message: impl Into<String>) -> RuntimeError {
    RuntimeError {
        message: message.into(),
    }
}
pub(super) fn runtime_error_at(span: &Span, message: impl Into<String>) -> RuntimeError {
    runtime_error(format!("{}:{}: {}", span.line, span.column, message.into()))
}

pub(super) fn take_first_characters(source: &str, count: usize) -> String {
    source.chars().take(count).collect()
}

pub(super) fn take_last_characters(source: &str, count: usize) -> String {
    let start = source
        .char_indices()
        .rev()
        .take(count)
        .last()
        .map(|(index, _)| index)
        .unwrap_or(source.len());
    source[start..].to_owned()
}

#[cfg(test)]
mod memory_tests {
    use super::{take_first_characters, take_last_characters};

    #[test]
    fn first_and_last_preserve_unicode_character_counts_and_limits() {
        let text = "açã🙂";

        assert_eq!(take_first_characters(text, 2), "aç");
        assert_eq!(take_first_characters(text, 0), "");
        assert_eq!(take_first_characters(text, 10), text);
        assert_eq!(take_last_characters(text, 2), "ã🙂");
        assert_eq!(take_last_characters(text, 0), "");
        assert_eq!(take_last_characters(text, 10), text);
    }
}
