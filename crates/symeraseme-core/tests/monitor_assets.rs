use serde_json::json;
use symeraseme_core::{
    monitor::{Monitor, configured},
    storage::{Store, clear_master_key, open_encrypted, set_master_key},
};

#[test]
fn upgrade_v2_and_reopen_encrypted_preferences() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("campaign.db");
    let old = Store::open(&path).unwrap();
    assert_eq!(old.user_version().unwrap(), 2);
    assert!(!configured(&old).unwrap());
    let profile = vec!["profile@example.invalid".to_string()];
    let m = Monitor::open(&old, &profile).unwrap();
    let initial = m.assets().unwrap();
    assert_eq!(initial["settings"]["enabled"], false);
    let id = &initial["assets"][0]["id"];
    for (action, enabled) in [
        ("enable", true),
        ("disable", false),
        ("enable", true),
        ("remove", false),
    ] {
        let response = m
            .update(&json!({"action":action,"id":id,"confirm":true}))
            .unwrap();
        assert_eq!(response["assets"][0]["enabled"], enabled);
        assert_eq!(response["assets"][0]["source"], "profile");
    }
    assert_eq!(profile[0], "profile@example.invalid");
    assert!(m.update(&json!({"action":"enable","id":id})).is_err());
    assert!(
        m.update(&json!({"action":"add","value":"PROFILE@example.invalid","confirm":true}))
            .is_err()
    );
    m.update(&json!({"action":"enable","id":id,"confirm":true}))
        .unwrap();
    assert_eq!(
        Monitor::open(&old, &[]).unwrap().assets().unwrap()["assets"],
        json!([])
    );
    assert_eq!(
        Monitor::open(&old, &profile).unwrap().assets().unwrap()["assets"][0]["enabled"],
        false
    );
    assert_eq!(old.user_version().unwrap(), 2);
    old.close().unwrap();

    set_master_key([0x33; 32]);
    let enc = tmp.path().join("private.db");
    let work = tmp.path().join("tmp");
    let store = open_encrypted(&enc, &work).unwrap();
    let m = Monitor::open(&store, &[]).unwrap();
    let address = "local-only@example.invalid";
    let add = json!({"action":"add","value":address,"confirm":true});
    let result = m.update(&add).unwrap();
    assert!(m.update(&add).is_err());
    let id = &result["assets"][0]["id"];
    for action in ["set-primary", "enable"] {
        m.update(&json!({"action":action,"id":id,"confirm":true}))
            .unwrap();
    }
    let reviews = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src/footprint/fixtures/Reviews.json");
    let import = |db: &Store| {
        symeraseme_core::footprint::execute(
            db,
            "import_google_takeout",
            &json!({"path":reviews}),
            &[],
            123,
        )
        .unwrap()
    };
    assert_eq!(import(&store)["imported"], 1);
    store.close().unwrap();
    let bytes = std::fs::read(&enc).unwrap();
    for coordinate in [12.3456_f64, 45.6789_f64] {
        assert!(!bytes.windows(8).any(|w| w == coordinate.to_be_bytes()));
    }
    assert!(
        !bytes
            .windows(address.len())
            .any(|w| w == address.as_bytes())
    );
    let store = open_encrypted(&enc, &work).unwrap();
    assert_eq!(import(&store)["imported"], 0);
    let view =
        symeraseme_core::footprint::execute(&store, "overview", &json!({}), &[], 124).unwrap();
    assert_eq!(view["locations"][0]["latitude"], 45.6789);
    let m = Monitor::open(&store, &[]).unwrap();
    let assets = m.assets().unwrap();
    let asset = &assets["assets"][0];
    assert_eq!(asset["value"], address);
    assert_eq!(asset["enabled"], true);
    assert_eq!(asset["primary"], true);
    assert_eq!(
        m.update(&json!({"action":"remove","id":id,"confirm":true}))
            .unwrap()["assets"],
        json!([])
    );
    store.close().unwrap();
    clear_master_key();
}
