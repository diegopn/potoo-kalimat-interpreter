use potoo_kalimat_interpreter::{Host, Interpreter, parse};

#[test]
fn diagnostics_point_to_original_unicode_columns() {
    for (source, marker) in [
        ("  دالة جمع(س، ٣)\nنهاية", "٣"),
        ("  دالة جمع(س، س)\nنهاية", "س)"),
        ("  دالة جمع(س) خطأ\nنهاية", "خطأ"),
        ("  فصيلة أ\nيرد على جمع(س)، طرح(س، ٣)\nنهاية", "٣"),
        ("  رد أ نفسي على جمع(س، ٣)\nنهاية", "٣"),
        ("  شغل مهمة(\"عربي\", @)", "@"),
        ("  وكل إلى مهمة(\"عربي\", @)", "@"),
        ("  x $ @ = 2", "@"),
        ("  اطبع كائن:٣", "٣"),
        ("  draw.line(\"ع\", 1) - (2", "(2"),
        ("  using \"عربي", "\"عربي"),
        ("  إذا \"عربي\" = \"عربي\" + @: اطبع 1", "@"),
        ("إذا صحيح\nاطبع 1\n  وإلا إذا \"عربي\" + @:\nاطبع 2\nتم", "@"),
    ] {
        let diagnostic = parse(source).unwrap_err().remove(0);
        let line = source.lines().nth(diagnostic.span.line - 1).unwrap();
        let byte = if marker == "س)" {
            line.rfind(marker).unwrap()
        } else {
            line.find(marker).unwrap()
        };
        assert_eq!(
            diagnostic.span.column,
            line[..byte].chars().count() + 1,
            "{source}: {diagnostic}"
        );
    }
}

#[test]
fn missing_values_point_to_end_of_expression() {
    let source = "    إذا صحيح +:";
    let diagnostic = parse(source).unwrap_err().remove(0);
    assert_eq!(
        diagnostic.span.column,
        source.chars().count(),
        "{diagnostic}"
    );
}

#[test]
fn runtime_errors_use_original_statement_and_expression_columns() {
    struct EmptyHost;
    impl Host for EmptyHost {}

    for (source, marker) in [
        ("  return 1", "return"),
        ("  شغل مهمة(\"عربي\", مجهول)", "مجهول"),
        ("  x $ مجهول = 2", "مجهول"),
    ] {
        let column = source[..source.find(marker).unwrap()].chars().count() + 1;
        let program = parse(source).unwrap();
        let error = Interpreter::new(EmptyHost).run(&program).unwrap_err();
        assert!(
            error.message.starts_with(&format!("1:{column}:")),
            "{source}: {error}"
        );
    }
}
