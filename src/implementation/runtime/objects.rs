use super::*;

impl<H: Host> Interpreter<H> {
    pub(super) fn find_method(&self, class_name: &str, name: &str) -> Option<&syntax::MethodDef> {
        if let Some(method) = self.program().method(class_name, name) {
            return Some(method);
        }
        let class = self.program().classes.get(class_name)?;
        let mut seen = HashSet::new();
        seen.insert(class_name.to_owned());
        class
            .bases
            .iter()
            .find_map(|base| self.find_method_inner(base, name, &mut seen))
    }

    pub(super) fn find_method_inner(
        &self,
        class_name: &str,
        name: &str,
        seen: &mut HashSet<String>,
    ) -> Option<&syntax::MethodDef> {
        if !seen.insert(class_name.to_owned()) {
            return None;
        }
        self.program().method(class_name, name).or_else(|| {
            self.program().classes.get(class_name).and_then(|class| {
                class
                    .bases
                    .iter()
                    .find_map(|base| self.find_method_inner(base, name, seen))
            })
        })
    }

    pub(super) fn find_method_signature(
        &self,
        class_name: &str,
        name: &str,
    ) -> Option<&syntax::MethodSignature> {
        let class = self.program().classes.get(class_name)?;
        if let Some(signature) = class
            .declared_methods
            .iter()
            .find(|method| method.name == name)
        {
            return Some(signature);
        }
        let mut seen = HashSet::new();
        seen.insert(class_name.to_owned());
        class
            .bases
            .iter()
            .find_map(|base| self.find_method_signature_inner(base, name, &mut seen))
    }

    pub(super) fn find_method_signature_inner(
        &self,
        class_name: &str,
        name: &str,
        seen: &mut HashSet<String>,
    ) -> Option<&syntax::MethodSignature> {
        if !seen.insert(class_name.to_owned()) {
            return None;
        }
        self.program().classes.get(class_name).and_then(|class| {
            class
                .declared_methods
                .iter()
                .find(|method| method.name == name)
                .or_else(|| {
                    class
                        .bases
                        .iter()
                        .find_map(|base| self.find_method_signature_inner(base, name, seen))
                })
        })
    }

    pub(super) fn new_object(&self, name: &str, span: Span) -> Result<Value, RuntimeError> {
        if !self.program().classes.contains_key(name) {
            return Err(runtime_error_at(&span, format!("undefined class `{name}`")));
        }
        self.validate_bases(name, &mut HashMap::new())?;
        let mut fields = HashMap::new();
        self.collect_fields(name, &mut fields, &mut HashSet::new());
        Ok(Value::Object(Rc::new(RefCell::new(ObjectValue {
            class_name: name.to_owned(),
            fields,
        }))))
    }

    pub(super) fn validate_bases(
        &self,
        name: &str,
        visited: &mut HashMap<String, bool>,
    ) -> Result<(), RuntimeError> {
        if let Some(complete) = visited.get(name) {
            return if *complete {
                Ok(())
            } else {
                Err(runtime_error_at(
                    &self.program().classes[name].span,
                    format!("inheritance cycle includes `{name}`"),
                ))
            };
        }
        visited.insert(name.to_owned(), false);
        let class = &self.program().classes[name];
        for base in &class.bases {
            if !self.program().classes.contains_key(base) {
                return Err(runtime_error_at(
                    &class.span,
                    format!("undefined base class `{base}`"),
                ));
            }
            self.validate_bases(base, visited)?;
        }
        *visited.get_mut(name).unwrap() = true;
        Ok(())
    }

    pub(super) fn collect_fields(
        &self,
        name: &str,
        fields: &mut HashMap<String, Value>,
        seen: &mut HashSet<String>,
    ) {
        if !seen.insert(name.to_owned()) {
            return;
        }
        if let Some(class) = self.program().classes.get(name) {
            for base in &class.bases {
                self.collect_fields(base, fields, seen);
            }
            for field in &class.fields {
                fields.entry(field.clone()).or_insert(Value::Uninitialized);
            }
        }
    }
}
