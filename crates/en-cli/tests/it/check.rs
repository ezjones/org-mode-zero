#[test]
fn fixtures_check_clean() {
    for (name, t) in org_fixtures::edge_cases() {
        assert!(en_cli::check::check_text(name, &t).is_empty(), "{name}");
    }
    assert!(en_cli::check::check_text("journal", &org_fixtures::journal(500_000, 1)).is_empty());
}
