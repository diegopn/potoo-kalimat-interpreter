use std::collections::HashMap;
use std::sync::Arc;

/// Source positions use one-based lines and Unicode scalar columns when available.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Span {
    pub line: usize,
    pub column: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub span: Span,
    pub message: String,
}

impl std::fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}:{}: {}",
            self.span.line, self.span.column, self.message
        )
    }
}

#[derive(Clone, Debug)]
pub(crate) struct ParsedProgram {
    pub main: Arc<Vec<Stmt>>,
    pub unit_globals: Arc<Vec<Stmt>>,
    pub procedures: HashMap<String, Procedure>,
    pub functions: HashMap<String, Procedure>,
    pub classes: HashMap<String, ClassDef>,
    pub methods: MethodTable,
    pub units: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct MethodTable {
    definitions: Vec<MethodDef>,
    indices: Option<HashMap<String, HashMap<String, usize>>>,
}

impl MethodTable {
    pub(crate) fn get(&self, class: &str, name: &str) -> Option<&MethodDef> {
        if let Some(indices) = &self.indices {
            let index = indices.get(class)?.get(name)?;
            self.definitions.get(*index)
        } else {
            self.definitions
                .iter()
                .find(|method| method.class_name == class && method.name == name)
        }
    }

    pub(crate) fn push(&mut self, method: MethodDef) {
        // Small method tables are cheaper to scan than to index.
        const INDEX_THRESHOLD: usize = 32;
        if self.definitions.len() == INDEX_THRESHOLD && self.indices.is_none() {
            let mut indices: HashMap<String, HashMap<String, usize>> = HashMap::new();
            for (index, existing) in self.definitions.iter().enumerate() {
                indices
                    .entry(existing.class_name.clone())
                    .or_default()
                    .insert(existing.name.clone(), index);
            }
            self.indices = Some(indices);
        }
        if let Some(indices) = &mut self.indices {
            indices
                .entry(method.class_name.clone())
                .or_default()
                .insert(method.name.clone(), self.definitions.len());
        }
        self.definitions.push(method);
    }

    pub(crate) fn into_methods(self) -> Vec<MethodDef> {
        self.definitions
    }
}

impl ParsedProgram {
    pub(crate) fn method(&self, class: &str, name: &str) -> Option<&MethodDef> {
        self.methods.get(class, name)
    }

    pub(crate) fn push_method(&mut self, method: MethodDef) {
        self.methods.push(method);
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Procedure {
    pub parameters: Arc<[String]>,
    pub body: Arc<[Stmt]>,
    pub span: Span,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct ClassDef {
    pub fields: Vec<String>,
    pub bases: Vec<String>,
    pub declared_methods: Vec<MethodSignature>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub(crate) struct MethodSignature {
    pub name: String,
    pub parameters: Vec<String>,
    pub returns_value: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct MethodDef {
    pub class_name: String,
    pub receiver: String,
    pub name: String,
    pub parameters: Arc<[String]>,
    pub body: Arc<[Stmt]>,
    pub returns_value: bool,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub(crate) struct Stmt {
    pub span: Span,
    pub kind: StmtKind,
}

#[derive(Clone, Debug)]
pub(crate) enum StmtKind {
    Assign {
        target: Target,
        value: Expr,
    },
    Read {
        prompt: Option<Expr>,
        targets: Vec<(Target, bool)>,
    },
    ReadFile {
        file: Expr,
        targets: Vec<Target>,
    },
    Print {
        values: Vec<Expr>,
        newline: bool,
    },
    PrintFile {
        file: Expr,
        values: Vec<Expr>,
        newline: bool,
    },
    Graphics {
        command: String,
        arguments: Vec<Option<Expr>>,
    },
    If {
        branches: Vec<(Expr, Vec<Stmt>)>,
        otherwise: Vec<Stmt>,
    },
    While {
        condition: Expr,
        body: Vec<Stmt>,
    },
    Loop {
        body: Vec<Stmt>,
    },
    For {
        variable: String,
        start: Expr,
        end: Expr,
        step: Option<Expr>,
        descending: bool,
        body: Vec<Stmt>,
    },
    Label(String),
    Goto(String),
    Return(Option<Expr>),
    TailCall {
        name: String,
        arguments: Vec<Expr>,
    },
    Launch {
        name: String,
        arguments: Vec<Expr>,
    },
    Send {
        channel: Expr,
        value: Option<Expr>,
    },
    Receive {
        channel: Expr,
        target: Option<Target>,
    },
    Select(Vec<SelectBranch>),
    RegisterEvent {
        event: String,
        procedure: String,
    },
    Shared(String),
    UseUnit(String),
    Expression(Expr),
}

#[derive(Clone, Debug)]
pub(crate) struct SelectBranch {
    pub operation: SelectOperation,
    pub body: Vec<Stmt>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub(crate) enum SelectOperation {
    Send {
        channel: Expr,
        value: Option<Expr>,
    },
    Receive {
        channel: Expr,
        target: Option<Target>,
    },
}

#[derive(Clone, Debug)]
pub(crate) struct Target {
    pub span: Span,
    pub kind: TargetKind,
}

#[derive(Clone, Debug)]
pub(crate) enum TargetKind {
    Variable(String),
    Index { object: Expr, indices: Vec<Expr> },
    Field { object: Expr, name: String },
}

#[derive(Clone, Debug)]
pub(crate) struct Expr {
    pub span: Span,
    pub kind: ExprKind,
}

#[derive(Clone, Debug)]
pub(crate) enum ExprKind {
    Number(f64),
    String(String),
    Boolean(bool),
    Variable(String),
    Array(Vec<Expr>),
    Dictionary(Vec<(Expr, Expr)>),
    Unary {
        operator: UnaryOp,
        value: Box<Expr>,
    },
    Binary {
        left: Box<Expr>,
        operator: BinaryOp,
        right: Box<Expr>,
    },
    Call {
        name: String,
        arguments: Vec<Expr>,
    },
    Index {
        object: Box<Expr>,
        indices: Vec<Expr>,
    },
    Field {
        object: Box<Expr>,
        name: String,
    },
    MethodCall {
        object: Box<Expr>,
        name: String,
        arguments: Vec<Expr>,
    },
    NewObject(String),
    NewWidget(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UnaryOp {
    Negate,
    Not,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BinaryOp {
    Add,
    Subtract,
    Multiply,
    Divide,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    And,
    Or,
    Nor,
    IsA,
}
