use potoo_kalimat_interpreter::parse;

#[test]
fn public_api_parses_documented_collection_access() {
    parse("values = {}\nvalues[1] = 7\nاطبع values[1]")
        .expect("documented dictionary lookup should parse");
}

#[test]
fn mixed_case_english_and_arabic_commands_are_recognized() {
    parse("PrInT 1\nإذا صحيح:\nاطبع 2\nتم").unwrap();
    parse("ClAsS A\nHaS field\nEnD").unwrap();
}

#[test]
fn shared_suffix_accepts_mixed_case_and_preserves_longer_statements() {
    parse("count ShArEd\ncount = 1\nprint count").unwrap();
    parse("print shared\n").unwrap();
    assert!(parse("count shared extra\n").is_err());
}
