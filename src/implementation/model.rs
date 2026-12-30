use super::*;

pub(super) const MAX_STEPS: u64 = 1_000_000;
pub(super) const MAX_CALL_DEPTH: usize = 128;

pub type ArrayValue = Rc<RefCell<Vec<Value>>>;
pub type DictionaryValue = Rc<RefCell<Vec<(Value, Value)>>>;
pub type ObjectReference = Rc<RefCell<ObjectValue>>;

#[derive(Clone, Debug)]
pub struct ObjectValue {
    pub class_name: String,
    pub fields: HashMap<String, Value>,
}

/// Dynamically typed values used by the documented runtime.
#[derive(Clone, Debug)]
pub enum Value {
    Number(f64),
    String(String),
    Boolean(bool),
    Array(ArrayValue),
    Dictionary(DictionaryValue),
    Object(ObjectReference),
    Class(String),
    TypeName(String),
    Channel(u64),
    File(u64),
    /// Internal sentinel for declared but not yet assigned values.
    Uninitialized,
}

impl Value {
    pub fn kind_name(&self) -> &'static str {
        match self {
            Self::Number(_) => "number",
            Self::String(_) => "string",
            Self::Boolean(_) => "boolean",
            Self::Array(_) => "array",
            Self::Dictionary(_) => "dictionary",
            Self::Object(_) => "object",
            Self::Class(_) => "class",
            Self::TypeName(_) => "type",
            Self::Channel(_) => "channel",
            Self::File(_) => "file",
            Self::Uninitialized => "uninitialized",
        }
    }

    pub(super) fn number(&self) -> Option<f64> {
        match self {
            Self::Number(number) => Some(*number),
            _ => None,
        }
    }

    pub(super) fn display_text(&self) -> String {
        let mut output = String::new();
        self.write_display(&mut output, &mut HashSet::new())
            .expect("writing formatted values to a string cannot fail");
        output
    }

    fn write_display(
        &self,
        output: &mut impl fmt::Write,
        seen_arrays: &mut HashSet<usize>,
    ) -> fmt::Result {
        match self {
            Self::Number(number) if number.fract() == 0.0 => write!(output, "{number:.0}"),
            Self::Number(number) => write!(output, "{number}"),
            Self::String(value) => output.write_str(value),
            Self::Boolean(true) => output.write_str("صحيح"),
            Self::Boolean(false) => output.write_str("خطأ"),
            Self::Array(values) => {
                let identity = Rc::as_ptr(values) as usize;
                if !seen_arrays.insert(identity) {
                    return output.write_str("[<cycle>]");
                }
                output.write_char('[')?;
                for (index, value) in values.borrow().iter().enumerate() {
                    if index > 0 {
                        output.write_str(", ")?;
                    }
                    value.write_display(output, seen_arrays)?;
                }
                seen_arrays.remove(&identity);
                output.write_char(']')
            }
            Self::Dictionary(_) => output.write_str("{...}"),
            Self::Object(object) => write!(output, "<{} object>", object.borrow().class_name),
            Self::Class(name) | Self::TypeName(name) => output.write_str(name),
            Self::Channel(id) => write!(output, "<channel {id}>"),
            Self::File(id) => write!(output, "<file {id}>"),
            Self::Uninitialized => output.write_str("<uninitialized>"),
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.write_display(f, &mut HashSet::new())
    }
}

impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Number(a), Self::Number(b)) => a == b,
            (Self::String(a), Self::String(b)) => a == b,
            (Self::Boolean(a), Self::Boolean(b)) => a == b,
            (Self::Array(a), Self::Array(b)) => Rc::ptr_eq(a, b),
            (Self::Dictionary(a), Self::Dictionary(b)) => Rc::ptr_eq(a, b),
            (Self::Object(a), Self::Object(b)) => Rc::ptr_eq(a, b),
            (Self::Class(a), Self::Class(b)) | (Self::TypeName(a), Self::TypeName(b)) => a == b,
            (Self::Channel(a), Self::Channel(b)) | (Self::File(a), Self::File(b)) => a == b,
            (Self::Uninitialized, Self::Uninitialized) => true,
            _ => false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct RuntimeError {
    pub message: String,
}

impl fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for RuntimeError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Execution {
    pub steps: u64,
}

/// A request that the host may dispatch on the originating interpreter after the current call succeeds.
#[derive(Debug)]
pub struct LaunchRequest {
    pub(super) procedure: String,
    pub(super) arguments: Vec<Value>,
    pub(super) span: Span,
    pub(super) run: Rc<()>,
    pub(super) turn: Rc<Cell<bool>>,
}

impl LaunchRequest {
    pub fn procedure(&self) -> &str {
        &self.procedure
    }

    pub fn arguments(&self) -> &[Value] {
        &self.arguments
    }
}

#[derive(Clone, Debug)]
pub enum ChannelOperation {
    Send {
        channel: Value,
        value: Option<Value>,
    },
    Receive {
        channel: Value,
    },
}

#[derive(Clone, Debug)]
pub struct SelectedOperation {
    pub index: usize,
    pub received: Option<Value>,
}

/// Boundary for input/output and effects owned by a graphical or concurrent host.
/// `host_call` also receives documented operations whose detailed behavior is
/// not specified by the bundled reference, such as `حرف`.
///
/// The old numeric callbacks remain available for simple hosts. Methods added
/// for the documented Arabic runtime have conservative defaults that report
/// an unsupported host operation.
pub trait Host {
    fn random(&mut self, bound: i64) -> Result<i64, String> {
        let _ = bound;
        Err("random source is not provided by the host".to_owned())
    }
    fn draw_line(&mut self, from: (i64, i64), to: (i64, i64), color: i64) -> Result<(), String> {
        self.host_call(
            None,
            "draw_line",
            vec![
                Value::Number(from.0 as f64),
                Value::Number(from.1 as f64),
                Value::Number(to.0 as f64),
                Value::Number(to.1 as f64),
                Value::Number(color as f64),
            ],
        )
        .map(|_| ())
    }
    fn wait(&mut self, milliseconds: i64) -> Result<(), String> {
        let _ = milliseconds;
        Err("wait is not provided by the host".to_owned())
    }
    fn write_output(&mut self, values: &[Value], newline: bool) -> Result<(), String> {
        let mut output = io::stdout().lock();
        for value in values {
            write!(output, "{value}").map_err(|error| error.to_string())?;
        }
        if newline {
            writeln!(output).map_err(|error| error.to_string())?;
        } else {
            output.flush().map_err(|error| error.to_string())?;
        }
        Ok(())
    }
    fn read_input(&mut self, prompt: Option<&str>, numeric: &[bool]) -> Result<Vec<Value>, String> {
        if let Some(prompt) = prompt {
            print!("{prompt}");
            io::stdout().flush().map_err(|error| error.to_string())?;
        }
        let mut line = String::new();
        let count = io::stdin()
            .read_line(&mut line)
            .map_err(|error| error.to_string())?;
        if count == 0 {
            return Err("standard input is closed".to_owned());
        }
        let line = line.trim_end_matches(['\n', '\r']);
        if numeric.len() == 1 {
            if numeric[0] {
                return line
                    .trim()
                    .parse::<f64>()
                    .map(Value::Number)
                    .map(|value| vec![value])
                    .map_err(|error| error.to_string());
            }
            return Ok(vec![Value::String(line.to_owned())]);
        }
        let pieces: Vec<_> = line
            .trim_end_matches(['\n', '\r'])
            .split_whitespace()
            .collect();
        if pieces.len() < numeric.len() {
            return Err("input did not provide a value for every destination".to_owned());
        }
        pieces
            .iter()
            .take(numeric.len())
            .zip(numeric)
            .map(|(piece, wants_number)| {
                if *wants_number {
                    piece
                        .parse::<f64>()
                        .map(Value::Number)
                        .map_err(|error| error.to_string())
                } else {
                    Ok(Value::String((*piece).to_owned()))
                }
            })
            .collect()
    }
    fn host_call(
        &mut self,
        receiver: Option<Value>,
        name: &str,
        arguments: Vec<Value>,
    ) -> Result<Value, String> {
        let _ = (receiver, arguments);
        Err(format!("host operation `{name}` is not supported"))
    }
    fn load_unit(&mut self, file_name: &str) -> Result<Option<String>, String> {
        match std::fs::read_to_string(file_name) {
            Ok(source) => Ok(Some(source)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.to_string()),
        }
    }
    /// Queue a request for later dispatch. An error must leave the host unchanged.
    /// The default forwards to the older launch callback.
    fn schedule_launch(&mut self, request: LaunchRequest) -> Result<(), String> {
        self.launch(&request.procedure, request.arguments)
    }
    /// Legacy callback for hosts that only observe launch requests.
    fn launch(&mut self, procedure: &str, arguments: Vec<Value>) -> Result<(), String> {
        let _ = arguments;
        Err(format!(
            "asynchronous procedure launch `{procedure}` is not supported by the host"
        ))
    }
    /// Register or replace an event handler. An error must leave the host unchanged.
    fn register_event(&mut self, event: &str, procedure: &str) -> Result<(), String> {
        Err(format!(
            "event registration `{event}` -> `{procedure}` is not supported by the host"
        ))
    }
    /// Remove a previously registered event. Hosts that retain registrations must override this.
    fn unregister_event(&mut self, _event: &str) {}
    fn create_channel(&mut self) -> Result<u64, String> {
        Err("channels are not supported by the host".to_owned())
    }
    fn send(&mut self, channel: u64, value: Option<Value>) -> Result<(), String> {
        let _ = value;
        Err(format!(
            "send on channel {channel} is not supported by the host"
        ))
    }
    fn receive(&mut self, channel: u64) -> Result<Option<Value>, String> {
        Err(format!(
            "receive on channel {channel} is not supported by the host"
        ))
    }
    fn select(&mut self, operations: &[ChannelOperation]) -> Result<SelectedOperation, String> {
        let _ = operations;
        Err("channel selection is not supported by the host".to_owned())
    }
    fn write_file(&mut self, file: Value, values: &[Value], newline: bool) -> Result<(), String> {
        self.host_call(
            Some(file),
            if newline { "write_line" } else { "write" },
            values.to_vec(),
        )
        .map(|_| ())
    }
    fn read_file(&mut self, file: Value, count: usize) -> Result<Vec<Value>, String> {
        self.host_call(Some(file), "read_values", vec![Value::Number(count as f64)])
            .and_then(|value| match value {
                Value::Array(values) => Ok(values.borrow().clone()),
                _ => Err("host file read must return an array".to_owned()),
            })
    }
}
