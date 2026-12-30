use potoo_kalimat_interpreter::{Host, Interpreter, LaunchRequest, Value, parse};
use std::collections::VecDeque;

#[derive(Default)]
struct LaunchHost {
    launches: VecDeque<LaunchRequest>,
    output: Vec<String>,
}

impl Host for LaunchHost {
    fn schedule_launch(&mut self, request: LaunchRequest) -> Result<(), String> {
        self.launches.push_back(request);
        Ok(())
    }

    fn write_output(&mut self, values: &[Value], _: bool) -> Result<(), String> {
        self.output
            .push(values.iter().map(ToString::to_string).collect());
        Ok(())
    }

    fn register_event(&mut self, _: &str, _: &str) -> Result<(), String> {
        Ok(())
    }
}

fn next_launch(interpreter: &mut Interpreter<LaunchHost>) -> LaunchRequest {
    interpreter.host_mut().launches.pop_front().unwrap()
}

#[test]
fn host_dispatches_in_order_against_shared_state() {
    let program = parse(
        "count shared\ncount = 0\nproc add(n)\ncount = count + n\nprint count\nend\n\
         launch add(2)\nlaunch add(5)\ncount = 10\n",
    )
    .unwrap();
    let mut interpreter = Interpreter::new(LaunchHost::default());
    interpreter.run(&program).unwrap();
    assert!(interpreter.host().output.is_empty());
    let first = next_launch(&mut interpreter);
    assert_eq!(first.procedure(), "add");
    assert_eq!(first.arguments(), [Value::Number(2.0)]);
    interpreter.dispatch_launch(first).unwrap();
    let second = next_launch(&mut interpreter);
    interpreter.dispatch_launch(second).unwrap();
    assert_eq!(interpreter.host().output, ["12", "17"]);
}

#[test]
fn failed_dispatch_invalidates_only_requests_from_that_turn() {
    let program = parse(
        "count shared\ncount = 0\nproc add(n)\ncount = count + n\nprint count\nend\n\
         proc fail()\nlaunch add(9)\nprint missing\nend\nlaunch fail()\nlaunch add(3)\n",
    )
    .unwrap();
    let mut interpreter = Interpreter::new(LaunchHost::default());
    interpreter.run(&program).unwrap();
    let failing = next_launch(&mut interpreter);
    assert!(interpreter.dispatch_launch(failing).is_err());
    let previous = next_launch(&mut interpreter);
    interpreter.dispatch_launch(previous).unwrap();
    let invalid = next_launch(&mut interpreter);
    assert!(interpreter.dispatch_launch(invalid).is_err());
    assert_eq!(interpreter.host().output, ["3"]);
}

#[test]
fn failed_or_replaced_runs_cannot_dispatch_old_requests() {
    let program = parse("proc p()\nprint 1\nend\nlaunch p()\n").unwrap();
    let failing = parse("proc p()\nprint 1\nend\nlaunch p()\nprint missing\n").unwrap();
    let mut interpreter = Interpreter::new(LaunchHost::default());
    interpreter.run(&program).unwrap();
    let old = next_launch(&mut interpreter);
    interpreter.run(&program).unwrap();
    assert!(interpreter.dispatch_launch(old).is_err());
    let replaced = next_launch(&mut interpreter);
    assert!(interpreter.run(&failing).is_err());
    assert!(interpreter.dispatch_launch(replaced).is_err());
    let failed = next_launch(&mut interpreter);
    assert!(interpreter.dispatch_launch(failed).is_err());
    assert!(interpreter.host().output.is_empty());
}

#[test]
fn event_handlers_can_schedule_launches_on_the_same_run() {
    let program = parse(
        "n shared\nn = 1\nproc add()\nn = n + 1\nprint n\nend\n\
         proc on_click()\nlaunch add()\nend\non event click do on_click\n",
    )
    .unwrap();
    let mut interpreter = Interpreter::new(LaunchHost::default());
    interpreter.run(&program).unwrap();
    interpreter.dispatch_event("click", vec![]).unwrap();
    let request = next_launch(&mut interpreter);
    interpreter.dispatch_launch(request).unwrap();
    assert_eq!(interpreter.host().output, ["2"]);
}

#[test]
fn launch_checks_the_procedure_and_arity_before_calling_the_host() {
    let mut interpreter = Interpreter::new(LaunchHost::default());
    for source in [
        "launch missing()\n",
        "proc p(x)\nend\nlaunch p()\n",
        "func f()\nreturn 1\nend\nlaunch f()\n",
    ] {
        assert!(interpreter.run(&parse(source).unwrap()).is_err());
        assert!(interpreter.host().launches.is_empty());
    }
}

#[test]
fn another_interpreter_cannot_dispatch_a_request() {
    let program = parse("proc p()\nprint 1\nend\nlaunch p()\n").unwrap();
    let mut first = Interpreter::new(LaunchHost::default());
    let mut second = Interpreter::new(LaunchHost::default());
    first.run(&program).unwrap();
    second.run(&program).unwrap();
    let request = next_launch(&mut first);
    assert!(second.dispatch_launch(request).is_err());
    assert!(second.host().output.is_empty());
}

#[test]
fn legacy_launch_callback_still_receives_the_arguments() {
    #[derive(Default)]
    struct LegacyHost(Vec<(String, Vec<Value>)>);

    impl Host for LegacyHost {
        fn launch(&mut self, procedure: &str, arguments: Vec<Value>) -> Result<(), String> {
            self.0.push((procedure.to_owned(), arguments));
            Ok(())
        }
    }

    let mut interpreter = Interpreter::new(LegacyHost::default());
    interpreter
        .run(&parse("proc p(x)\nend\nlaunch p(4)\n").unwrap())
        .unwrap();
    assert_eq!(
        interpreter.host().0,
        [("p".to_owned(), vec![Value::Number(4.0)])]
    );
}
