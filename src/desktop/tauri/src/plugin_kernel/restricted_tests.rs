use fuyu_kernel::builtins::builtins_file;

#[test]
fn trusting_a_plugin_installed_by_hand_writes_trusted_and_untrusting_removes_it() {
    let text = "- id: \"@ann/hand\"\n  source: manual\n- id: \"@ann/shop\"\n  source: market\n- id: \"@acme/team\"\n  source: market\n  unreviewed: true\n- id: \"@fuyu/signed\"\n  source: manual\n  verified: true\n";
    let trusted = builtins_file::set_trusted(text, "@ann/hand", true).expect("trust");
    assert_eq!(trusted, "- id: \"@ann/hand\"\n  source: manual\n  trusted: true\n- id: \"@ann/shop\"\n  source: market\n- id: \"@acme/team\"\n  source: market\n  unreviewed: true\n- id: \"@fuyu/signed\"\n  source: manual\n  verified: true\n");
    assert_eq!(builtins_file::set_trusted(&trusted, "@ann/hand", true).expect("again"), trusted);
    assert_eq!(builtins_file::set_trusted(&trusted, "@ann/hand", false).expect("untrust"), text);
    let team_trusted = builtins_file::set_trusted(text, "@acme/team", true).expect("trust team");
    assert!(team_trusted.contains("- id: \"@acme/team\"\n  source: market\n  unreviewed: true\n  trusted: true\n"));
    assert_eq!(builtins_file::set_trusted(&team_trusted, "@acme/team", false).expect("untrust team"), text);
    assert!(builtins_file::set_trusted(text, "@ann/shop", true).is_err(), "an official market plugin is not trusted by hand");
    assert!(builtins_file::set_trusted(text, "@fuyu/signed", true).is_err(), "a verified-market manual package already runs in the main host");
    assert!(builtins_file::set_trusted(text, "@ann/none", true).is_err());
    assert!(builtins_file::set_trusted("[]\n", "@ann/hand", true).is_err());
}
