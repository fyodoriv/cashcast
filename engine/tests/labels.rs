use cashcast_engine::labels::{Labels, readable, unique};

fn profile() -> toml::Value {
    toml::from_str(
        r#"
[[banking.accounts]]
id = "test-package"
name = "Package"
[[wallet.cards]]
id = "test-flat"
name = "Test Flat 2%"
"#,
    )
    .unwrap()
}

fn catalog() -> toml::Value {
    toml::from_str(
        r#"
[[accounts]]
id = "test-package"
bank = "Test Bank"
name = "Ultimate Package"
[[accounts]]
id = "test-other"
bank = "Test Bank"
name = "Other Package"
"#,
    )
    .unwrap()
}

#[test]
fn the_profile_name_beats_the_catalog_name_beats_a_readable_id() {
    let l = Labels::default()
        .with_catalog(&catalog())
        .with_profile(&profile());
    assert_eq!(l.label("test-package"), "Package");
    assert_eq!(l.label("test-other"), "Test Bank Other Package");
    assert_eq!(l.label("scotia-ultimate-package"), "Scotia ultimate package");
    assert_eq!(l.label("test-flat"), "Test Flat 2%");
}

#[test]
fn a_service_name_is_a_label() {
    let l = Labels::default().with_service("td", "TD Canada Trust");
    assert_eq!(l.label("td"), "TD Canada Trust");
}

#[test]
fn a_label_is_never_the_raw_id() {
    for id in ["alpha-visa", "x_y", "ABC", "a.b", "", "---"] {
        let text = readable(id);
        assert!(!text.is_empty(), "{id}");
        assert_ne!(text, id, "{id}");
    }
}

#[test]
fn two_ids_with_one_label_get_a_short_addition() {
    let l = Labels::default()
        .with_service("a-1234", "Same")
        .with_service("b-5678", "Same");
    let m = unique(&l, &["a-1234", "b-5678", "c"]);
    assert_ne!(m["a-1234"], m["b-5678"]);
    assert!(
        m["a-1234"].contains("1234") && m["b-5678"].contains("5678"),
        "{m:?}"
    );
    assert_eq!(m["c"], "C");
}

#[test]
fn equal_last_characters_still_give_different_names() {
    let l = Labels::default()
        .with_service("x-a1234", "Same")
        .with_service("x-b1234", "Same")
        .with_service("x-b1234-c", "Same");
    let m = unique(&l, &["x-a1234", "x-b1234", "x-b1234-c"]);
    let names: std::collections::BTreeSet<&String> = m.values().collect();
    assert_eq!(names.len(), 3, "{m:?}");
    // The same id twice is one id.
    assert_eq!(unique(&l, &["x-a1234", "x-a1234"]).len(), 1);
    // A distinct set changes the labels the plan prints.
    let d = l.distinct(&["x-a1234", "x-b1234"]);
    assert_ne!(d.label("x-a1234"), d.label("x-b1234"));
}
