use super::*;

impl<H: Host> Interpreter<H> {
    pub(super) fn load_units(
        &mut self,
        parsed: &mut syntax::ParsedProgram,
        loaded: &mut HashSet<String>,
    ) -> Result<(), RuntimeError> {
        let names = std::mem::take(&mut parsed.units);
        for file_name in names {
            if !loaded.insert(file_name.clone()) {
                continue;
            }
            let source = self
                .host
                .load_unit(&file_name)
                .map_err(|error| runtime_error(format!("loading unit `{file_name}`: {error}")))?
                .ok_or_else(|| runtime_error(format!("unit `{file_name}` was not found")))?;
            let mut unit = syntax::parse(&source).map_err(|errors| {
                runtime_error(format!(
                    "unit `{file_name}`: {}",
                    errors
                        .into_iter()
                        .map(|error| error.to_string())
                        .collect::<Vec<_>>()
                        .join("; ")
                ))
            })?;
            if !unit.main.is_empty() {
                return Err(runtime_error(format!(
                    "unit `{file_name}` contains executable statements"
                )));
            }
            self.load_units(&mut unit, loaded)?;
            for (name, procedure) in unit.procedures {
                if parsed.functions.contains_key(&name) {
                    return Err(runtime_error(format!(
                        "duplicate procedure or function `{name}` while loading unit `{file_name}`"
                    )));
                }
                if parsed.procedures.insert(name.clone(), procedure).is_some() {
                    return Err(runtime_error(format!(
                        "duplicate procedure `{name}` while loading unit `{file_name}`"
                    )));
                }
            }
            for (name, function) in unit.functions {
                if parsed.procedures.contains_key(&name) {
                    return Err(runtime_error(format!(
                        "duplicate procedure or function `{name}` while loading unit `{file_name}`"
                    )));
                }
                if parsed.functions.insert(name.clone(), function).is_some() {
                    return Err(runtime_error(format!(
                        "duplicate function `{name}` while loading unit `{file_name}`"
                    )));
                }
            }
            for (name, class) in unit.classes {
                if parsed.classes.insert(name.clone(), class).is_some() {
                    return Err(runtime_error(format!(
                        "duplicate class `{name}` while loading unit `{file_name}`"
                    )));
                }
            }
            for method in unit.methods {
                if parsed.methods.iter().any(|existing| {
                    existing.class_name == method.class_name && existing.name == method.name
                }) {
                    return Err(runtime_error(format!(
                        "duplicate method `{}:{}` while loading unit `{file_name}`",
                        method.class_name, method.name
                    )));
                }
                parsed.methods.push(method);
            }
            Arc::make_mut(&mut parsed.unit_globals)
                .extend(std::mem::take(Arc::make_mut(&mut unit.unit_globals)));
        }
        Ok(())
    }
}
