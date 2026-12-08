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
    steps: u64,
    depth: usize,
    globals: HashMap<String, Value>,
    shared_names: HashSet<String>,
    active_program: Option<Arc<syntax::ParsedProgram>>,
    label_cache: HashMap<usize, HashMap<String, usize>>,
    event_handlers: HashMap<String, String>,
}

impl<H: Host> Interpreter<H> {
    pub fn new(host: H) -> Self {
        Self {
            host,
            steps: 0,
            depth: 0,
            globals: HashMap::new(),
            shared_names: HashSet::new(),
            active_program: None,
            label_cache: HashMap::new(),
            event_handlers: HashMap::new(),
        }
    }

    pub fn run(&mut self, program: &Program) -> Result<Execution, RuntimeError> {
        self.steps = 0;
        self.depth = 0;
        self.globals.clear();
        self.shared_names.clear();
        self.event_handlers.clear();
        self.active_program = None;
        self.label_cache.clear();
        let parsed = if program.parsed.units.is_empty() {
            Arc::clone(&program.parsed)
        } else {
            let mut parsed = (*program.parsed).clone();
            self.load_units(&mut parsed, &mut HashSet::new())?;
            Arc::new(parsed)
        };
        self.active_program = Some(Arc::clone(&parsed));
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
        if self.event_handlers.is_empty() {
            self.active_program = None;
            self.label_cache.clear();
        }
        result
    }

    pub fn dispatch_event(
        &mut self,
        event: &str,
        arguments: Vec<Value>,
    ) -> Result<Option<Value>, RuntimeError> {
        self.steps = 0;
        self.depth = 0;
        let procedure = self.event_handlers.get(event).cloned().ok_or_else(|| {
            runtime_error(format!("no handler is registered for event `{event}`"))
        })?;
        self.invoke(&procedure, arguments, Span::default(), false)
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

mod assignment;
mod builtins;
mod evaluation;
mod execution;
mod indexing;
mod loading;
mod objects;
