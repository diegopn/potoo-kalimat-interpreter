use potoo_kalimat_interpreter::{
    ChannelOperation, Host, Interpreter, SelectedOperation, Value, parse,
};

#[derive(Debug, Default)]
struct Capture {
    output: Vec<String>,
    effects: usize,
    registrations: usize,
}

impl Host for Capture {
    fn write_output(&mut self, values: &[Value], _: bool) -> Result<(), String> {
        self.output
            .push(values.iter().map(ToString::to_string).collect());
        Ok(())
    }

    fn register_event(&mut self, _: &str, _: &str) -> Result<(), String> {
        self.registrations += 1;
        Ok(())
    }

    fn host_call(&mut self, _: Option<Value>, _: &str, _: Vec<Value>) -> Result<Value, String> {
        self.effects += 1;
        Ok(Value::Uninitialized)
    }

    fn select(&mut self, _: &[ChannelOperation]) -> Result<SelectedOperation, String> {
        self.effects += 1;
        Ok(SelectedOperation {
            index: 0,
            received: None,
        })
    }
}

fn execute(source: &str) -> Result<Capture, String> {
    let program = parse(source).map_err(|diagnostics| format!("{diagnostics:?}"))?;
    let mut interpreter = Interpreter::new(Capture::default());
    interpreter
        .run(&program)
        .map_err(|error| error.to_string())?;
    Ok(std::mem::take(interpreter.host_mut()))
}

#[test]
fn inline_conditions_dictionary_literals_and_type_aliases() {
    let host = execute(
        "إذا صحيح: اطبع \"a: b\" وإلا: اطبع \"no\"\n\
         إذا خطأ: اطبع \"bad\" وإلا: اطبع \"yes\"\n\
         d = {1 => 2, \"key\" => [3, 4]}\n\
         print d[1], d[\"key\"][2], 1 is عدد, \"x\" is نص, true is منطقي, [] is مصفوفة\n",
    )
    .unwrap();
    assert_eq!(host.output, ["a: b", "yes", "24صحيحصحيحصحيحصحيح"]);
}

#[test]
fn function_results_can_be_indexed_and_shared_loop_counters_are_updated() {
    let host = execute(
        "func values()\nreturn [7, 8]\nend\n\
         i shared\ni = 10\nproc show()\nprint i\nend\n\
         for i = 1 to 3\nshow()\nloop\nprint values()[2]\n",
    )
    .unwrap();
    assert_eq!(host.output, ["1", "2", "3", "8"]);
}

#[test]
fn dictionary_keys_are_copied_and_cycles_are_rejected() {
    let host = execute("k = [[1]]\nd = {k => 9}\nk[1][1] = 2\nprint d[[[1]]]\n").unwrap();
    assert_eq!(host.output, ["9"]);
    let error = execute("a = array(1)\na[1] = a\n").unwrap_err();
    assert!(error.contains("cyclic"));
    let error = execute("a = array(1)\nd = {}\na[1] = a\nd[a] = 3\n").unwrap_err();
    assert!(error.contains("cyclic"));
}

#[test]
fn array_sizes_and_invalid_targets_are_rejected() {
    for source in [
        "a = array(5000000)",
        "a = multi_array([1000, 1000, 2])",
        "a = multi_array([1000000, 2])",
        "123 = 4",
        "func f(,x,)\nreturn x\nend",
    ] {
        assert!(execute(source).is_err(), "{source}");
    }
}

#[test]
fn method_signatures_and_host_calls_are_checked_before_effects() {
    assert!(execute(
        "class A\nreplies to f(x)\nend\nreply A self to f(x, y)\nreturn x+y\nend\na = A new\nprint a:f(1, 2)\n"
    ).unwrap_err().contains("signature"));
    let mut interpreter = Interpreter::new(Capture::default());
    for source in [
        "draw_line()",
        "select:\nor receive x from 5:\nprint x\ndone",
        "select:\nor send 1 to 5:\nprint 1\ndone",
    ] {
        let program = parse(source).unwrap();
        assert!(interpreter.run(&program).is_err());
        assert_eq!(interpreter.host().effects, 0);
    }
}

#[test]
fn a_failed_run_does_not_leave_dispatchable_events() {
    let program =
        parse("proc greet()\nprint \"hello\"\nend\non event click do greet\nprint missing\n")
            .unwrap();
    let mut interpreter = Interpreter::new(Capture::default());
    assert!(interpreter.run(&program).is_err());
    assert_eq!(interpreter.host().registrations, 0);
    assert!(interpreter.dispatch_event("click", vec![]).is_err());
}

#[test]
fn expression_diagnostics_use_original_unicode_columns() {
    let source = "    اطبع 1 + @";
    let diagnostic = parse(source).unwrap_err().remove(0);
    assert_eq!(
        diagnostic.span.column,
        source.chars().position(|c| c == '@').unwrap() + 1
    );
    let source = "  print 1, \"عربي\", @";
    let diagnostic = parse(source).unwrap_err().remove(0);
    assert_eq!(
        diagnostic.span.column,
        source.chars().position(|c| c == '@').unwrap() + 1
    );
}

#[test]
fn inline_conditions_can_call_methods() {
    let host = execute(
        "class A\nreplies to ok()\nend\nreply A self to ok()\nreturn true\nend\na = A new\nif a:ok(): print \"yes\"\n",
    ).unwrap();
    assert_eq!(host.output, ["yes"]);
}

#[test]
fn arabic_and_persian_numerals_are_numbers_but_digits_in_names_remain_names() {
    let host = execute(
        "x١ = ١٢ + ۳.۵
print x١, ٢٫٥, 10",
    )
    .unwrap();
    assert_eq!(host.output, ["15.52.510"]);
}

#[test]
fn non_finite_math_and_number_conversions_are_rejected() {
    for source in [
        "print sqrt(-1)",
        "print ln(0)",
        "print remainder(1, 0)",
        "print to_number(\"NaN\")",
    ] {
        assert!(execute(source).is_err(), "{source}");
    }
}

#[test]
fn field_assignment_requires_a_declared_or_inherited_field() {
    let host = execute(
        "class A
has x
end
class B
built on A
has y
end
a = B new
x $ a = 1
y $ a = 2
print x $ a, y $ a",
    )
    .unwrap();
    assert_eq!(host.output, ["12"]);
    let error = execute(
        "class A
has x
end
a = A new
y $ a = 7",
    )
    .unwrap_err();
    assert!(error.contains("undefined field"));
}

#[test]
fn duplicate_labels_are_rejected_only_within_the_same_block() {
    assert!(
        execute(
            "label x
print 1
label x
print 2"
        )
        .is_err()
    );
    assert!(
        execute(
            "proc a()
label x
end
proc b()
label x
end"
        )
        .is_ok()
    );
}

#[test]
fn arrays_retained_by_the_host_count_across_runs() {
    #[derive(Default)]
    struct Keeper(Vec<Value>);

    impl Host for Keeper {
        fn write_output(&mut self, values: &[Value], _: bool) -> Result<(), String> {
            self.0.extend_from_slice(values);
            Ok(())
        }
    }

    let program = parse("print array(1000000)").unwrap();
    let mut interpreter = Interpreter::new(Keeper::default());
    interpreter.run(&program).unwrap();
    let error = (0..10)
        .find_map(|_| interpreter.run(&program).err())
        .expect("retained arrays must reach the memory limit");
    assert!(error.to_string().contains("memory limit"));
    interpreter.host_mut().0.clear();
    interpreter.run(&program).unwrap();
}

#[test]
fn temporary_receiver_remains_alive_until_the_method_returns() {
    let error = execute(
        "class Vessel\nhas value\nend\nreply Vessel self to f()\nself = 0\nx = array(1000000)\ny = array(1000000)\nreturn 7\nend\nfunc make()\nv = Vessel new\nvalue $ v = array(1000000)\nreturn v\nend\nprint (make()):f()",
    )
    .unwrap_err();
    assert!(
        error.contains("7:5: array exceeds the memory limit"),
        "{error}"
    );
}
