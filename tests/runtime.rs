use potoo_kalimat_interpreter::{Host, Interpreter, Value, parse};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

#[derive(Default)]
struct CaptureHost {
    output: Vec<String>,
    units: HashMap<String, String>,
    unit_loads: HashMap<String, usize>,
    host_calls: Vec<(String, Vec<String>)>,
}

impl Host for CaptureHost {
    fn write_output(&mut self, values: &[Value], newline: bool) -> Result<(), String> {
        let line = values
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(" ");
        self.output
            .push(if newline { format!("{line}\n") } else { line });
        Ok(())
    }

    fn load_unit(&mut self, file_name: &str) -> Result<Option<String>, String> {
        *self.unit_loads.entry(file_name.to_owned()).or_default() += 1;
        Ok(self.units.get(file_name).cloned())
    }

    fn register_event(&mut self, _event: &str, _procedure: &str) -> Result<(), String> {
        Ok(())
    }

    fn read_input(
        &mut self,
        _prompt: Option<&str>,
        numeric: &[bool],
    ) -> Result<Vec<Value>, String> {
        Ok(numeric
            .iter()
            .map(|_| Value::String("captured".to_owned()))
            .collect())
    }

    fn host_call(
        &mut self,
        _receiver: Option<Value>,
        name: &str,
        arguments: Vec<Value>,
    ) -> Result<Value, String> {
        self.host_calls.push((
            name.to_owned(),
            arguments.iter().map(ToString::to_string).collect(),
        ));
        Ok(Value::Uninitialized)
    }
}

#[test]
fn repeated_runs_preserve_function_and_goto_behavior() {
    let program = parse(
        "func increment(value)\nreturn value + 1\nend\nfor outer from 1 to 3\ninner = 0\nlabel again\ninner = increment(inner)\nif inner < 2\ngoto again\ndone\nloop\nprint inner\n",
    )
    .expect("program should parse");
    let mut interpreter = Interpreter::new(CaptureHost::default());

    interpreter.run(&program).expect("first run should succeed");
    interpreter
        .run(&program)
        .expect("second run should succeed");

    assert_eq!(interpreter.host().output, ["2\n", "2\n"]);
}

#[test]
fn methods_keep_field_access_behavior() {
    let program = parse(
        "class Counter\nhas value\nend\nreply Counter self to increment(amount)\nvalue $ self = value $ self + amount\nreturn value $ self\nend\ncounter = Counter new\nvalue $ counter = 1\nanswer = counter:increment(2)\nprint answer\n",
    )
    .expect("method program should parse");
    let mut interpreter = Interpreter::new(CaptureHost::default());

    interpreter
        .run(&program)
        .expect("method call should succeed");

    assert_eq!(interpreter.host().output, ["3\n"]);
}

#[test]
fn external_units_load_again_for_each_program_run() {
    let program = parse("using \"math.kalimat\"\nanswer = increment(2)\nprint answer\n")
        .expect("program should parse");
    let mut host = CaptureHost::default();
    host.units.insert(
        "math.kalimat".to_owned(),
        "func increment(value)\nreturn value + 1\nend\n".to_owned(),
    );
    let mut interpreter = Interpreter::new(host);

    interpreter
        .run(&program)
        .expect("first run should load the unit");
    interpreter
        .run(&program)
        .expect("second run should load the unit again");

    assert_eq!(interpreter.host().output, ["3\n", "3\n"]);
    assert_eq!(interpreter.host().unit_loads.get("math.kalimat"), Some(&2));
}

#[test]
fn event_dispatch_keeps_shared_definitions_available_after_run() {
    let program = parse("proc greet()\nprint \"hello\"\nend\non event click do greet\n")
        .expect("event program should parse");
    let mut interpreter = Interpreter::new(CaptureHost::default());

    interpreter.run(&program).expect("event should register");
    interpreter
        .dispatch_event("click", Vec::new())
        .expect("registered event should dispatch");

    assert_eq!(interpreter.host().output, ["hello\n"]);
}

#[test]
fn arrays_display_with_stable_nested_and_cyclic_text() {
    let values = Value::Array(Rc::new(RefCell::new(vec![
        Value::Number(1.0),
        Value::String("x".to_owned()),
        Value::Boolean(true),
    ])));
    assert_eq!(values.to_string(), "[1, x, صحيح]");

    let cycle = Rc::new(RefCell::new(Vec::new()));
    let value = Value::Array(Rc::clone(&cycle));
    cycle.borrow_mut().push(value.clone());
    assert_eq!(value.to_string(), "[[<cycle>]]");
}

#[test]
fn built_in_families_and_graphics_preserve_host_behavior() {
    let program = parse(
        "print sqrt(9), first(\"Kalimat\", 3)\nitems = array(2)\nprint length(items)\nارسم.خط(1, 2) - (3, 4), 7\nارسم.طيف \"bird.png\" في (10, 20)\n",
    )
    .expect("built-in and graphics program should parse");
    let mut interpreter = Interpreter::new(CaptureHost::default());

    interpreter
        .run(&program)
        .expect("built-ins and graphics commands should execute");

    assert_eq!(interpreter.host().output, ["3 Kal\n", "2\n"]);
    assert_eq!(
        interpreter.host().host_calls,
        [
            (
                "draw_line".to_owned(),
                ["1", "2", "3", "4", "7"].map(str::to_owned).to_vec(),
            ),
            (
                "draw_sprite".to_owned(),
                ["bird.png", "10", "20"].map(str::to_owned).to_vec(),
            ),
        ]
    );
}

#[test]
fn shared_suffix_declaration_keeps_statement_precedence() {
    let program = parse("value shared\nvalue = 4\nread shared\nprint value\nprint shared\n")
        .expect("shared declaration and I/O program should parse");
    let mut interpreter = Interpreter::new(CaptureHost::default());

    interpreter
        .run(&program)
        .expect("shared declaration and I/O commands should execute");

    assert_eq!(interpreter.host().output, ["4\n", "captured\n"]);

    let wait_diagnostic = parse("wait( shared")
        .expect_err("an incomplete wait call should keep its parse diagnostic");
    assert_eq!(wait_diagnostic[0].to_string(), "1:13: expected `)`");
}

#[test]
fn arabic_commas_and_comments_are_accepted_outside_strings() {
    let program = parse("-- تعليق\nاطبع \"a،b\"، 5+5 -- نهاية").unwrap();
    let mut interpreter = Interpreter::new(CaptureHost::default());
    interpreter.run(&program).unwrap();
    assert_eq!(interpreter.host().output, ["a،b 10\n"]);
}

#[test]
fn method_lookup_preserves_class_identity_and_inheritance() {
    let program = parse(
        "class A\nreplies to f(x)\nend\n\
         class B\nbuilt on A\nend\n\
         class C\nreplies to f(x)\nend\n\
         reply A self to f(x)\nreturn x + 1\nend\n\
         reply C self to f(x)\nreturn x + 2\nend\n\
         b = B new\nc = C new\nprint b:f(3)\nprint c:f(3)\n",
    )
    .unwrap();
    let mut interpreter = Interpreter::new(CaptureHost::default());
    interpreter.run(&program).unwrap();
    assert_eq!(interpreter.host().output, ["4\n", "5\n"]);
}

#[test]
fn imported_methods_are_indexed_and_duplicates_are_rejected() {
    let program = parse("using \"classes.kalimat\"\na = A new\nprint a:f(3)\n").unwrap();
    let mut host = CaptureHost::default();
    host.units.insert(
        "classes.kalimat".into(),
        "class A\nreplies to f(x)\nend\nreply A self to f(x)\nreturn x + 2\nend\n".into(),
    );
    let mut interpreter = Interpreter::new(host);
    interpreter.run(&program).unwrap();
    assert_eq!(interpreter.host().output, ["5\n"]);

    let duplicate = parse(
        "using \"methods.kalimat\"\nclass A\nreplies to f(x)\nend\nreply A self to f(x)\nreturn x\nend\n",
    )
    .unwrap();
    interpreter.host_mut().units.insert(
        "methods.kalimat".into(),
        "reply A self to f(x)\nreturn x + 1\nend\n".into(),
    );
    let error = interpreter.run(&duplicate).unwrap_err().to_string();
    assert!(error.contains("duplicate method `A:f`"), "{error}");
}

#[test]
fn large_method_tables_preserve_inherited_lookup_and_import_checks() {
    use std::fmt::Write as _;

    let mut source = String::from("using \"duplicate.kalimat\"\nclass A\n");
    for index in 0..40 {
        writeln!(source, "replies to f{index}(x)").unwrap();
    }
    source.push_str("end\nclass B\nbuilt on A\nend\n");
    for index in 0..40 {
        writeln!(
            source,
            "reply A self to f{index}(x)\nreturn x + {index}\nend"
        )
        .unwrap();
    }
    source.push_str("b = B new\nprint b:f39(2)\n");
    let program = parse(&source).unwrap();
    let mut host = CaptureHost::default();
    host.units.insert("duplicate.kalimat".into(), String::new());
    let mut interpreter = Interpreter::new(host);
    interpreter.run(&program).unwrap();
    assert_eq!(interpreter.host().output, ["41\n"]);

    interpreter.host_mut().units.insert(
        "duplicate.kalimat".into(),
        "reply A self to f39(x)\nreturn x\nend\n".into(),
    );
    let error = interpreter.run(&program).unwrap_err().to_string();
    assert!(error.contains("duplicate method `A:f39`"), "{error}");
}
