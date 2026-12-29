use super::*;
use std::sync::Arc;

impl Parser {
    pub(super) fn parse_procedure(
        &mut self,
        returns_value: bool,
    ) -> Result<(String, Procedure), Vec<Diagnostic>> {
        let source = self.current().cloned().expect("procedure header exists");
        let keyword = if returns_value {
            "دالة"
        } else {
            "إجراء"
        };
        let english = if returns_value { "func" } else { "proc" };
        let header = strip_keyword(&source.text, &[keyword, english]);
        let (name, parameters) = parse_header_call(&source, header)?;
        self.at += 1;
        let body = self.parse_block(&["نهاية", "end"])?;
        self.consume_terminator(&["نهاية", "end"], source.number)?;
        Ok((
            name,
            Procedure {
                parameters: Arc::from(parameters),
                body: Arc::from(body),
                span: Self::line_span(&source),
            },
        ))
    }

    pub(super) fn parse_class(&mut self) -> Result<(String, ClassDef), Vec<Diagnostic>> {
        let source = self.current().cloned().expect("class header exists");
        let header = strip_keyword(&source.text, &["فصيلة", "class"])
            .trim_end_matches(':')
            .trim();
        if header.is_empty() {
            return Err(vec![diagnostic(
                source.number,
                source.column,
                "expected class name",
            )]);
        }
        let mut class = ClassDef {
            span: Self::line_span(&source),
            ..ClassDef::default()
        };
        self.at += 1;
        while let Some(line) = self.current().cloned() {
            let text = line.text.trim();
            if matches_word(text, &["نهاية", "end"]) {
                break;
            }
            if starts_any(&text.to_lowercase(), &["له ", "has "]) {
                let fields = strip_keyword(text, &["له", "has"]);
                class.fields.extend(
                    split_top_level(fields, ',')
                        .into_iter()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned),
                );
            } else if starts_any(&text.to_lowercase(), &["مبني على ", "built on "]) {
                let bases = strip_keyword(text, &["مبني على", "built on"]);
                class.bases.extend(
                    split_top_level(bases, ',')
                        .into_iter()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned),
                );
            } else if starts_any(
                &text.to_lowercase(),
                &["يستجيب ل", "responds to", "يرد على", "replies to"],
            ) {
                let returns = starts_any(&text.to_lowercase(), &["يرد على", "replies to"]);
                let tail =
                    strip_keyword(text, &["يستجيب ل", "responds to", "يرد على", "replies to"])
                        .trim()
                        .trim_start_matches(':')
                        .trim();
                for signature in split_top_level(tail, ',') {
                    let (name, parameters) = parse_header_call(&line, signature.trim())?;
                    class.declared_methods.push(MethodSignature {
                        name,
                        parameters,
                        returns_value: returns,
                    });
                }
            } else {
                return Err(vec![diagnostic(
                    line.number,
                    line.column,
                    "unsupported class member",
                )]);
            }
            self.at += 1;
        }
        self.consume_terminator(&["نهاية", "end"], source.number)?;
        Ok((header.to_owned(), class))
    }

    pub(super) fn parse_method(&mut self) -> Result<MethodDef, Vec<Diagnostic>> {
        let source = self.current().cloned().expect("method header exists");
        let returns_value = starts_any(&source.text.to_lowercase(), &["رد ", "reply "]);
        let tail = strip_keyword(&source.text, &["استجابة", "رد", "response", "reply"]);
        let (owner_and_receiver, method) = split_word_top_level(
            tail,
            if starts_any(&source.text.to_lowercase(), &["رد ", "reply "]) {
                "على"
            } else {
                "ل"
            },
        )
        .or_else(|| split_word_top_level(tail, if returns_value { "to" } else { "for" }))
        .ok_or_else(|| {
            vec![diagnostic(
                source.number,
                source.column,
                "expected method receiver and method name",
            )]
        })?;
        let mut owner_words = owner_and_receiver.split_whitespace();
        let class_name = owner_words.next().unwrap_or_default().to_owned();
        let receiver = owner_words.next().unwrap_or_default().to_owned();
        if class_name.is_empty() || receiver.is_empty() {
            return Err(vec![diagnostic(
                source.number,
                source.column,
                "expected class name and explicit receiver",
            )]);
        }
        let (name, parameters) = parse_header_call(
            &source,
            method
                .trim()
                .trim_start_matches(':')
                .trim()
                .trim_end_matches(':'),
        )?;
        self.at += 1;
        let body = self.parse_block(&["نهاية", "end"])?;
        self.consume_terminator(&["نهاية", "end"], source.number)?;
        Ok(MethodDef {
            class_name,
            receiver,
            name,
            parameters: Arc::from(parameters),
            body: Arc::from(body),
            returns_value,
            span: Self::line_span(&source),
        })
    }
}
