#[test]
fn public_catalog_configuration_requires_https_and_a_publishable_key() {
    assert!(
        librelula_web::public_catalog_client("https://catalog.example.test", "sb_publishable_test")
            .is_ok()
    );
    for (url, key) in [
        ("http://catalog.example.test", "sb_publishable_test"),
        (
            "https://user:password@catalog.example.test",
            "sb_publishable_test",
        ),
        (
            "https://catalog.example.test?token=example",
            "sb_publishable_test",
        ),
        ("https://catalog.example.test/path", "sb_publishable_test"),
        ("not a url", "sb_publishable_test"),
        ("https://catalog.example.test", "sb_secret_test"),
        ("https://catalog.example.test", "service_role_test"),
        ("https://catalog.example.test", ""),
    ] {
        assert!(librelula_web::public_catalog_client(url, key).is_err());
    }
}
