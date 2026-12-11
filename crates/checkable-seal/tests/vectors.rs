use checkable_seal::{Fingerprint, Statement, Value, Why, canonical, number, parse};
use std::path::PathBuf;

fn vectors(name: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../seal/vectors")
        .join(name);
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    parse(&bytes).expect("the vector file is JSON")
}

fn text<'a>(v: &'a Value, name: &str) -> &'a str {
    v.get(name)
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("no string '{name}'"))
}

fn list<'a>(v: &'a Value, name: &str) -> &'a [Value] {
    v.get(name)
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("no list '{name}'"))
}

#[test]
fn fingerprint_vectors() {
    let file = vectors("fingerprint.json");
    let cases = list(&file, "vectors");
    assert_eq!(cases.len(), 13);
    for case in cases {
        let name = text(case, "name");
        let got = Fingerprint::read(text(case, "in"));
        match case.get("accept") {
            Some(Value::Bool(true)) => assert_eq!(
                got.map(|f| f.to_string()).as_deref(),
                Ok(text(case, "prints")),
                "{name}"
            ),
            _ => assert_eq!(got.map_err(|r| r.why.as_str()), Err(text(case, "why")), "{name}"),
        }
    }
    for group in list(&file, "equal") {
        let all: Vec<Fingerprint> = group
            .as_array()
            .unwrap()
            .iter()
            .map(|w| Fingerprint::read(w.as_str().unwrap()).unwrap())
            .collect();
        assert!(all.windows(2).all(|p| p[0] == p[1]));
    }
    assert_eq!(
        Fingerprint::of(b"").to_string(),
        "sha256:e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
}

#[test]
fn canonical_number_vectors() {
    let file = vectors("canonical.json");
    let cases = list(&file, "numbers");
    assert_eq!(cases.len(), 26);
    for case in cases {
        let ieee = text(case, "ieee");
        let n = f64::from_bits(u64::from_str_radix(ieee, 16).unwrap());
        let got = number(n).map_err(|r| format!("refused:{}", r.why));
        assert_eq!(got.unwrap_or_else(|e| e), text(case, "prints"), "{ieee}");
    }
}

#[test]
fn a_power_of_two_prints_the_shortest_digits_that_read_back() {
    let n = f64::from_bits(0x0060_0000_0000_0000);
    let printed = number(n).unwrap();
    assert_eq!(printed, "7.120236347223045e-307");
    assert_eq!(printed.parse::<f64>(), Ok(n));
}

#[test]
fn every_power_of_two_reads_back_as_itself() {
    for exponent in 1..2047u64 {
        let n = f64::from_bits(exponent << 52);
        let printed = number(n).unwrap();
        assert_eq!(printed.parse::<f64>(), Ok(n), "{printed}");
    }
}

#[test]
fn canonical_value_vectors() {
    let file = vectors("canonical.json");
    assert_eq!((list(&file, "values").len(), list(&file, "refused").len()), (8, 5));
    for case in list(&file, "values") {
        let value = parse(text(case, "text").as_bytes()).unwrap_or_else(|r| panic!("{}: {r}", text(case, "name")));
        assert_eq!(
            canonical(&value).unwrap(),
            text(case, "prints"),
            "{}",
            text(case, "name")
        );
    }
    for case in list(&file, "refused") {
        let got = parse(text(case, "text").as_bytes()).and_then(|v| canonical(&v));
        assert_eq!(
            got.map_err(|r| r.why.as_str()),
            Err(text(case, "why")),
            "{}",
            text(case, "name")
        );
    }
}

#[test]
fn statement_vectors() {
    let file = vectors("statement.json");
    let good = list(&file, "statements");
    assert_eq!(good.len(), 3);
    for case in good {
        let name = text(case, "name");
        let statement = Statement::of(case.get("statement").unwrap().clone()).unwrap_or_else(|r| panic!("{name}: {r}"));
        assert_eq!(statement.bytes(), text(case, "bytes"), "{name}");
        assert_eq!(statement.fingerprint().to_string(), text(case, "fingerprint"), "{name}");
        let want: Vec<(String, String)> = list(case, "references")
            .iter()
            .map(|r| (text(r, "at").to_string(), text(r, "over").to_string()))
            .collect();
        let got: Vec<(String, String)> = statement
            .references()
            .into_iter()
            .map(|(at, r)| (at, r.over().to_string()))
            .collect();
        assert_eq!(got, want, "{name}");
    }
    let bad = list(&file, "refused");
    assert_eq!(bad.len(), 20);
    for case in bad {
        let name = text(case, "name");
        let want: Vec<&str> = list(case, "why").iter().map(|w| w.as_str().unwrap()).collect();
        let value = case.get("statement").unwrap();
        let got: Vec<&str> = Statement::problems(value).into_iter().map(Why::as_str).collect();
        assert_eq!(got, want, "{name}");
        assert_eq!(
            Statement::of(value.clone()).map(|_| ()).map_err(|r| r.why.as_str()),
            Err(want[0]),
            "{name}"
        );
    }
}

#[test]
fn a_value_built_with_a_name_twice_has_no_canonical_form_and_seals_nothing() {
    let member = |name: &str, value: Value| (name.to_string(), value);
    let twice = Value::Object(vec![
        member("form", Value::str("a.b/1")),
        member(
            "x",
            Value::Array(vec![Value::Object(vec![
                member("a", Value::int(1)),
                member("a", Value::int(2)),
            ])]),
        ),
    ]);
    let refused = canonical(&twice).unwrap_err();
    assert_eq!(
        (refused.why, refused.pointer.as_deref()),
        (Why::DuplicateName, Some("/x/0/a"))
    );
    assert_eq!(Statement::of(twice).unwrap_err().why, Why::DuplicateName);
}

#[test]
fn a_statement_refusal_points_at_the_member_at_fault() {
    for (text, why, pointer) in [
        (
            r#"{"form":"a.b/1","x":{"\u0000n":1}}"#,
            Why::NameStartsWithNul,
            "/x/\0n",
        ),
        (r#"{"form":"a.b/1","x":[1,1.5]}"#, Why::FractionInStatement, "/x/1"),
        (r#"{"form":"A","stated_at":"x"}"#, Why::FormPattern, "/form"),
        (
            r#"{"form":"a.b/1","r":{"fingerprint":"x","over":"bytes"}}"#,
            Why::FingerprintSpelling,
            "/r",
        ),
    ] {
        let refused = Statement::read(text.as_bytes()).unwrap_err();
        assert_eq!(
            (refused.why, refused.pointer.as_deref()),
            (why, Some(pointer)),
            "{text}"
        );
    }
}

#[test]
fn a_statement_read_from_text_refuses_a_name_twice() {
    let refused = Statement::read(br#"{"form":"example.file/1","a":1,"a":2}"#).unwrap_err();
    assert_eq!(
        (refused.why, refused.pointer.as_deref()),
        (Why::DuplicateName, Some("/a"))
    );
}
