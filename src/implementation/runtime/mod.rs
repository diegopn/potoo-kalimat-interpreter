use super::*;

#[derive(Default)]
struct Frame {
    locals: HashMap<String, Value>,
}

#[derive(Clone, Debug)]
enum Flow {
    Continue,
    Return(Option<Value>, Span),
    TailCall(String, Vec<Value>, Span),
    Goto(String, Span),
}

pub struct Interpreter<H: Host> {
    host: H,
    array_memory: ArrayMemory,
    steps: u64,
    depth: usize,
    globals: HashMap<String, Value>,
    shared_names: HashSet<String>,
    active_program: Option<Arc<syntax::ParsedProgram>>,
    active_run: Option<Rc<()>>,
    turn_valid: Rc<Cell<bool>>,
    label_cache: HashMap<usize, HashMap<String, usize>>,
    event_handlers: HashMap<String, String>,
    pending_events: Vec<(String, String, Span)>,
}

impl<H: Host> Interpreter<H> {
    pub fn new(host: H) -> Self {
        Self {
            host,
            array_memory: ArrayMemory::default(),
            steps: 0,
            depth: 0,
            globals: HashMap::new(),
            shared_names: HashSet::new(),
            active_program: None,
            active_run: None,
            turn_valid: Rc::new(Cell::new(true)),
            label_cache: HashMap::new(),
            event_handlers: HashMap::new(),
            pending_events: Vec::new(),
        }
    }

    pub fn run(&mut self, program: &Program) -> Result<Execution, RuntimeError> {
        self.steps = 0;
        self.depth = 0;
        self.globals.clear();
        self.shared_names.clear();
        self.clear_events();
        self.active_program = None;
        self.active_run = None;
        self.turn_valid = Rc::new(Cell::new(true));
        self.label_cache.clear();
        let parsed = if program.parsed.units.is_empty() {
            Arc::clone(&program.parsed)
        } else {
            let mut parsed = (*program.parsed).clone();
            self.load_units(&mut parsed, &mut HashSet::new())?;
            Arc::new(parsed)
        };
        self.active_program = Some(Arc::clone(&parsed));
        self.active_run = Some(Rc::new(()));
        let result = (|| {
            let mut frame = Frame::default();
            for statement in parsed.unit_globals.iter() {
                match &statement.kind {
                    syntax::StmtKind::Assign {
                        target:
                            syntax::Target {
                                kind: syntax::TargetKind::Variable(name),
                                ..
                            },
                        value,
                    } => {
                        let value = self.evaluate(value, &mut frame)?;
                        if self.globals.contains_key(name) {
                            return Err(runtime_error_at(
                                &statement.span,
                                format!("duplicate unit global `{name}`"),
                            ));
                        }
                        self.globals.insert(name.clone(), value);
                        self.shared_names.insert(name.clone());
                    }
                    _ => {
                        return Err(runtime_error_at(
                            &statement.span,
                            "units may only initialize global variables",
                        ));
                    }
                }
            }
            match self.execute_block(&parsed.main, &mut frame, true)? {
                Flow::Continue => Ok(Execution { steps: self.steps }),
                Flow::Return(_, span) => Err(runtime_error_at(
                    &span,
                    "return used outside a procedure or function",
                )),
                Flow::TailCall(_, _, span) => Err(runtime_error_at(
                    &span,
                    "tail call used outside a procedure or function",
                )),
                Flow::Goto(name, span) => {
                    Err(runtime_error_at(&span, format!("undefined label `{name}`")))
                }
            }
        })();
        let result = result.and_then(|execution| {
            self.commit_events()?;
            Ok(execution)
        });
        if result.is_err() {
            self.turn_valid.set(false);
            self.clear_events();
            self.globals.clear();
            self.shared_names.clear();
            self.active_program = None;
            self.active_run = None;
            self.label_cache.clear();
        }
        self.release_if_idle();
        result
    }

    fn release_if_idle(&mut self) {
        // Each queued request retains one reference to its run.
        if self.event_handlers.is_empty()
            && self
                .active_run
                .as_ref()
                .is_some_and(|run| Rc::strong_count(run) == 1)
        {
            self.active_program = None;
            self.active_run = None;
            self.label_cache.clear();
        }
    }

    fn commit_events(&mut self) -> Result<(), RuntimeError> {
        for (event, procedure, span) in std::mem::take(&mut self.pending_events) {
            if let Err(error) = self.host.register_event(&event, &procedure) {
                self.clear_events();
                return Err(runtime_error_at(&span, error));
            }
            self.event_handlers.insert(event, procedure);
        }
        Ok(())
    }

    fn clear_events(&mut self) {
        self.pending_events.clear();
        for (event, _) in self.event_handlers.drain() {
            self.host.unregister_event(&event);
        }
    }

    pub fn dispatch_event(
        &mut self,
        event: &str,
        arguments: Vec<Value>,
    ) -> Result<Option<Value>, RuntimeError> {
        let procedure = self.event_handlers.get(event).cloned().ok_or_else(|| {
            runtime_error(format!("no handler is registered for event `{event}`"))
        })?;
        self.steps = 0;
        self.depth = 0;
        self.turn_valid = Rc::new(Cell::new(true));
        let result = self.invoke(&procedure, arguments, Span::default(), false);
        self.finish_dispatch(result)
    }

    /// Run one queued procedure in this interpreter's current shared state.
    /// A request is consumed even when dispatch fails. New runs and failed turns invalidate it.
    pub fn dispatch_launch(&mut self, request: LaunchRequest) -> Result<(), RuntimeError> {
        if !request.turn.get()
            || !self
                .active_run
                .as_ref()
                .is_some_and(|run| Rc::ptr_eq(run, &request.run))
        {
            return Err(runtime_error_at(
                &request.span,
                "launch request is no longer active",
            ));
        }
        self.steps = 0;
        self.depth = 0;
        self.turn_valid = Rc::new(Cell::new(true));
        drop(request.run);
        let result = self.invoke(&request.procedure, request.arguments, request.span, false);
        let result = self.finish_dispatch(result).map(|_| ());
        self.release_if_idle();
        result
    }

    fn finish_dispatch(
        &mut self,
        result: Result<Option<Value>, RuntimeError>,
    ) -> Result<Option<Value>, RuntimeError> {
        if result.is_err() {
            self.turn_valid.set(false);
            self.pending_events.clear();
        } else if let Err(error) = self.commit_events() {
            self.turn_valid.set(false);
            self.active_program = None;
            self.active_run = None;
            self.label_cache.clear();
            self.globals.clear();
            self.shared_names.clear();
            return Err(error);
        }
        result
    }

    pub fn host(&self) -> &H {
        &self.host
    }
    pub fn host_mut(&mut self) -> &mut H {
        &mut self.host
    }

    pub(super) fn program(&self) -> &syntax::ParsedProgram {
        self.active_program
            .as_deref()
            .expect("an active program is required during execution")
    }
}

impl<H: Host> Drop for Interpreter<H> {
    fn drop(&mut self) {
        self.clear_events();
    }
}

mod assignment;
mod builtins;
mod evaluation;
mod execution;
mod indexing;
mod loading;
mod objects;
