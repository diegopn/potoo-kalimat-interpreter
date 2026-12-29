use potoo_kalimat_interpreter::{Host, Interpreter, Value, parse};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

#[derive(Default)]
struct Events {
    handlers: HashMap<String, String>,
    output: Vec<String>,
}

struct EventHost(Rc<RefCell<Events>>);

impl Host for EventHost {
    fn register_event(&mut self, event: &str, procedure: &str) -> Result<(), String> {
        if event == "rejected" {
            return Err("registration rejected".to_owned());
        }
        self.0
            .borrow_mut()
            .handlers
            .insert(event.to_owned(), procedure.to_owned());
        Ok(())
    }

    fn unregister_event(&mut self, event: &str) {
        self.0.borrow_mut().handlers.remove(event);
    }

    fn write_output(&mut self, values: &[Value], _: bool) -> Result<(), String> {
        self.0
            .borrow_mut()
            .output
            .push(values.iter().map(ToString::to_string).collect());
        Ok(())
    }
}

#[test]
fn failed_execution_does_not_register_or_dispatch_and_a_new_run_works() {
    let events = Rc::new(RefCell::new(Events::default()));
    let mut interpreter = Interpreter::new(EventHost(Rc::clone(&events)));
    let failing = parse("proc p()\nprint 1\nend\non event click do p\nprint missing\n").unwrap();
    let successful = parse("proc q()\nprint 2\nend\non event click do q\n").unwrap();

    assert!(interpreter.run(&failing).is_err());
    assert!(events.borrow().handlers.is_empty());
    assert!(interpreter.dispatch_event("click", vec![]).is_err());
    interpreter.run(&successful).unwrap();
    interpreter.dispatch_event("click", vec![]).unwrap();
    assert_eq!(events.borrow().output, ["2"]);

    assert!(interpreter.run(&failing).is_err());
    assert!(events.borrow().handlers.is_empty());
    assert!(interpreter.dispatch_event("click", vec![]).is_err());
}

#[test]
fn failed_host_registration_removes_earlier_registrations() {
    let events = Rc::new(RefCell::new(Events::default()));
    let mut interpreter = Interpreter::new(EventHost(Rc::clone(&events)));
    let program =
        parse("proc p()\nprint 1\nend\non event click do p\non event rejected do p\n").unwrap();

    assert!(interpreter.run(&program).is_err());
    assert!(events.borrow().handlers.is_empty());
    assert!(interpreter.dispatch_event("click", vec![]).is_err());
    assert!(interpreter.dispatch_event("rejected", vec![]).is_err());
}

#[test]
fn replacement_and_drop_remove_active_registrations() {
    let events = Rc::new(RefCell::new(Events::default()));
    {
        let mut interpreter = Interpreter::new(EventHost(Rc::clone(&events)));
        let program = parse(
            "proc p()\nprint 1\nend\nproc q()\nprint 2\nend\non event click do p\non event click do q\n",
        )
        .unwrap();
        interpreter.run(&program).unwrap();
        assert_eq!(events.borrow().handlers.get("click").unwrap(), "q");
        interpreter.dispatch_event("click", vec![]).unwrap();
        assert_eq!(events.borrow().output, ["2"]);
        interpreter.run(&parse("print 3\n").unwrap()).unwrap();
        assert!(events.borrow().handlers.is_empty());
        assert!(interpreter.dispatch_event("click", vec![]).is_err());
        interpreter.run(&program).unwrap();
    }
    assert!(events.borrow().handlers.is_empty());
}

#[test]
fn events_declared_in_a_handler_are_committed_only_on_success() {
    let events = Rc::new(RefCell::new(Events::default()));
    let mut interpreter = Interpreter::new(EventHost(Rc::clone(&events)));
    let program = parse(
        "proc next()\nprint 2\nend\nproc setup()\non event next do next\nend\n\
         proc failing()\non event never do next\nprint missing\nend\n\
         on event setup do setup\non event failing do failing\n",
    )
    .unwrap();
    interpreter.run(&program).unwrap();
    assert!(interpreter.dispatch_event("failing", vec![]).is_err());
    assert!(!events.borrow().handlers.contains_key("never"));
    assert!(interpreter.dispatch_event("never", vec![]).is_err());
    interpreter.dispatch_event("setup", vec![]).unwrap();
    assert_eq!(events.borrow().handlers.get("next").unwrap(), "next");
    interpreter.dispatch_event("next", vec![]).unwrap();
    assert_eq!(events.borrow().output, ["2"]);
}

#[test]
fn failed_host_registration_in_a_handler_clears_all_events() {
    let events = Rc::new(RefCell::new(Events::default()));
    let mut interpreter = Interpreter::new(EventHost(Rc::clone(&events)));
    let program = parse(
        "proc p()\nend\nproc setup()\non event click do p\non event rejected do p\nend\non event setup do setup\n",
    )
    .unwrap();
    interpreter.run(&program).unwrap();
    assert!(interpreter.dispatch_event("setup", vec![]).is_err());
    assert!(events.borrow().handlers.is_empty());
    assert!(interpreter.dispatch_event("setup", vec![]).is_err());
}
