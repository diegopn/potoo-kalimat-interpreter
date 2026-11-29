use potoo_kalimat_interpreter::parse;

#[test]
fn public_api_parses_documented_collection_access() {
    parse("values = {}\nvalues[1] = 7\nاطبع values[1]")
        .expect("documented dictionary lookup should parse");
}
