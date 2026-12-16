use super::*;
use crate::{breach::Exposure, storage::Store};
use std::cell::Cell;
struct Fake(&'static str, Cell<usize>);
impl BreachSource for Fake {
    fn name(&self) -> &'static str {
        self.0
    }
    fn lookup(&self, email: &str) -> Result<Vec<Exposure>> {
        self.1.set(self.1.get() + 1);
        if email.starts_with("error") {
            return Err("private diagnostic".into());
        }
        Ok(vec![Exposure {
            breach: "Example".into(),
            domain: "example.invalid".into(),
            breach_date: "2020-01-02".into(),
            classes: vec![
                if self.0 == "one" {
                    "Email addresses"
                } else {
                    "Passwords"
                }
                .into(),
            ],
            password_risk: "unknown".into(),
            records: 5,
            description: String::new(),
        }])
    }
}
#[test]
fn consent_quota_history_and_delivery() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open(tmp.path().join("db")).unwrap();
    let m = Monitor::open(
        &store,
        &[
            "a@example.invalid".into(),
            "error@example.invalid".into(),
            "off@example.invalid".into(),
        ],
    )
    .unwrap();
    let one = Fake("one", Cell::new(0));
    let two = Fake("two", Cell::new(0));
    let check = |at, dry, scheduled| {
        m.check_with(at, dry, scheduled, &[&one, &two], |_| {})
            .unwrap()
    };
    for a in m.assets().unwrap()["assets"].as_array().unwrap() {
        if a["value"] != "off@example.invalid" {
            m.update(&json!({"action":"enable","confirm":true,"id":a["id"]}))
                .unwrap();
        }
    }
    assert_eq!(check(0, false, true)["enabled"], false);
    m.update(&json!({"action":"settings","enabled":true,"email_notifications":true,"mac_notifications":true,"confirm":true})).unwrap();
    assert_eq!(check(0, true, false)["checks"].as_array().unwrap().len(), 2);
    assert_eq!(one.1.get(), 0);
    let result = check(0, false, true);
    assert_eq!(result["new_alerts"], 1);
    assert!(!result.to_string().contains("private diagnostic"));
    assert_eq!(result["errors"].as_array().unwrap().len(), 2);
    assert_eq!(check(1, false, true)["checks"], json!([]));
    assert_eq!(one.1.get(), 2);
    let alert = m.alerts("unresolved", "risk").unwrap()["alerts"][0].clone();
    assert_eq!(alert["sources"], json!(["one", "two"]));
    assert_eq!(alert["risk"], "high");
    let id = alert["id"].as_str().unwrap();
    let act = |action| {
        m.update_alert(
            &json!({"action":action,"id":id,"confirm":true,"note":"checked"}),
            2,
        )
        .unwrap()
    };
    act("create_tasks");
    act("create_tasks");
    assert_eq!(
        store
            .db()
            .execute("UPDATE manual_tasks SET status='completed'", [])
            .unwrap(),
        alert["steps"].as_array().unwrap().len()
    );
    assert_eq!(act("resolve")["ready_to_resolve"], true);
    let mut sent = 0;
    assert!(m.deliver_email(|_| Err("offline".into())).is_err());
    for day in 1..=3 {
        assert_eq!(check(DAY * day, false, true)["new_alerts"], 0);
        m.deliver_email(|kind| {
            assert_eq!(kind, "alert");
            sent += 1;
            Ok(())
        })
        .unwrap();
    }
    assert_eq!(sent, 1);
    assert_eq!(
        m.assets().unwrap()["notifications"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(m.show(id).unwrap()["state"], "resolved");
    assert_eq!(act("reopen")["history"][2]["action"], "reopen");
    let before = one.1.get();
    for hour in 0..5 {
        for _ in 0..8 {
            check(5 * DAY + hour * 3600, false, false);
        }
        assert_eq!(one.1.get() - before, ((hour as usize + 1) * 12).min(48));
    }
    assert_eq!(
        check(6 * DAY, false, false)["checks"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}
