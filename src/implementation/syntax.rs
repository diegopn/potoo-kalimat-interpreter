#[derive(Clone, Debug)]
pub struct Program {
    parsed: syntax::ParsedProgram,
}

pub fn parse(source: &str) -> Result<Program, Vec<Diagnostic>> {
    syntax::parse(source).map(|parsed| Program { parsed })
}
