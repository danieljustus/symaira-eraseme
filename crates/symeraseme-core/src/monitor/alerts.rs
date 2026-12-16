use super::{Monitor, Result, db_error, key};
use crate::breach::Exposure;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::collections::BTreeSet;

// v1: stable step ids keep completed tasks when another provider adds detail.
fn guidance(
    classes: &[String],
    password_risk: &str,
) -> (&'static str, Vec<(&'static str, &'static str)>) {
    let mut credentials = !matches!(
        password_risk.trim().to_ascii_lowercase().as_str(),
        "" | "unknown" | "none" | "no" | "not applicable" | "n/a" | "0" | "not exposed"
    );
    let mut financial = false;
    let mut identity = classes.is_empty();
    for class in classes {
        let c = class.to_ascii_lowercase();
        credentials |= [
            "password",
            "credential",
            "secret question",
            "security question",
            "authentication",
            "auth token",
            "access token",
            "pin code",
            "passcode",
        ]
        .iter()
        .any(|term| c.contains(term));
        financial |= [
            "financial",
            "bank",
            "payment",
            "credit card",
            "debit card",
            "account number",
            "transaction",
            "iban",
        ]
        .iter()
        .any(|term| c.contains(term));
        identity |= !matches!(
            c.trim(),
            "email"
                | "emails"
                | "email address"
                | "email addresses"
                | "e-mail addresses"
                | "phone"
                | "phone numbers"
                | "phone number"
                | "telephone numbers"
        );
    }
    let mut steps = Vec::new();
    if credentials {
        steps.extend([
            (
                "change",
                "Change the affected password at the service and revoke old sessions.",
            ),
            (
                "reuse",
                "Replace reused passwords on other accounts with unique passwords.",
            ),
            ("mfa", "Enable two-factor authentication at the service."),
        ]);
    }
    if financial {
        steps.push((
            "statements",
            "Check statements and report unfamiliar transactions to your bank.",
        ));
    }
    steps.push((
        "phishing",
        "Expect phishing that quotes leaked details. Verify messages through the official service.",
    ));
    (
        if credentials || financial {
            "high"
        } else if identity {
            "medium"
        } else {
            "low"
        },
        steps,
    )
}

fn canonical(value: &str) -> String {
    value
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

impl Monitor<'_> {
    pub(super) fn record(
        &self,
        db: &Connection,
        asset: &str,
        source: &str,
        finding: Exposure,
        now: i64,
    ) -> Result<bool> {
        let name = canonical(&finding.breach);
        if name.is_empty() {
            return Err("invalid breach name".into());
        }
        let domain = finding
            .domain
            .trim()
            .trim_end_matches('.')
            .to_ascii_lowercase();
        let domain = if domain == "unknown" {
            String::new()
        } else {
            domain
        };
        let mut matches = Vec::new();
        let mut query = db
            .prepare("SELECT id,finding FROM monitor_alerts WHERE asset_id=? ORDER BY id")
            .map_err(db_error)?;
        let mut rows = query.query([asset]).map_err(db_error)?;
        while let Some(row) = rows.next().map_err(db_error)? {
            let item: Value = serde_json::from_str(&row.get::<_, String>(1).map_err(db_error)?)
                .map_err(|_| "invalid stored alert")?;
            if canonical(item["breach"].as_str().unwrap_or_default()) != name {
                continue;
            }
            let d = item["domain"].as_str().unwrap_or_default();
            if d == domain {
                matches.clear();
                matches.push((row.get::<_, String>(0).map_err(db_error)?, item));
                break;
            }
            if d.is_empty() || domain.is_empty() {
                matches.push((row.get::<_, String>(0).map_err(db_error)?, item));
            }
        }
        let new = matches.len() != 1;
        let (id, mut data) = if new {
            (
                key(asset, &format!("{name}:{domain}")),
                json!({"breach":finding.breach,"domain":domain,"classes":[],"sources":[],"records":0,"breach_date":"","description":"","password_risk":""}),
            )
        } else {
            matches.remove(0)
        };
        if !domain.is_empty() {
            data["domain"] = json!(domain);
        }
        for (field, val) in [
            ("description", finding.description),
            ("breach_date", finding.breach_date),
        ] {
            if data[field] == "" || data[field] == "unknown" {
                data[field] = json!(val);
            }
        }
        if data["password_risk"] == "" || guidance(&[], &finding.password_risk).0 == "high" {
            data["password_risk"] = json!(finding.password_risk);
        }
        data["records"] = json!(
            finding
                .records
                .max(data["records"].as_u64().unwrap_or_default())
        );
        for (field, items) in [
            ("sources", vec![source.to_string()]),
            ("classes", finding.classes),
        ] {
            let mut merged: BTreeSet<String> =
                serde_json::from_value(data[field].clone()).map_err(|_| "invalid finding")?;
            merged.extend(items);
            data[field] = json!(merged);
        }
        db.execute("INSERT INTO monitor_alerts(id,asset_id,finding,discovered) VALUES(?,?,?,?) ON CONFLICT(id) DO UPDATE SET finding=excluded.finding",params![id,asset,data.to_string(),now]).map_err(db_error)?;
        if new {
            db.execute(
                "INSERT INTO monitor_history VALUES(?,?,'discovered','')",
                params![id, now],
            )
            .map_err(db_error)?;
            self.notify(&id, "alert")?;
        }
        Ok(new)
    }

    pub fn alerts(&self, state: &str, sort: &str) -> Result<Value> {
        if !matches!(state, "" | "unresolved" | "resolved") || !matches!(sort, "" | "risk" | "date")
        {
            return Err("invalid alert state or sort".into());
        }
        let mut query=self.db.prepare("SELECT a.id,a.asset_id,a.finding,a.discovered,a.resolved,m.added FROM monitor_alerts a JOIN monitor_assets m ON m.id=a.asset_id ORDER BY a.discovered DESC,a.id").map_err(db_error)?;
        let mut rows = query.query([]).map_err(db_error)?;
        let mut alerts = Vec::new();
        let (mut unresolved, mut resolved) = (0, 0);
        let mut progress = self
            .db
            .prepare("SELECT done FROM monitor_tasks WHERE id=?")
            .map_err(db_error)?;
        while let Some(row) = rows.next().map_err(db_error)? {
            let at: Option<i64> = row.get(4).map_err(db_error)?;
            let status = if at.is_some() {
                resolved += 1;
                "resolved"
            } else {
                unresolved += 1;
                "unresolved"
            };
            if !state.is_empty() && state != status {
                continue;
            }
            let id: String = row.get(0).map_err(db_error)?;
            let asset: String = row.get(1).map_err(db_error)?;
            let address = self
                .profile
                .get(&asset)
                .cloned()
                .or(row.get(5).map_err(db_error)?)
                .unwrap_or_default();
            let mut item: Value = serde_json::from_str(&row.get::<_, String>(2).map_err(db_error)?)
                .map_err(|_| "invalid stored finding")?;
            let classes: Vec<String> =
                serde_json::from_value(item["classes"].clone()).map_err(|_| "invalid classes")?;
            let (risk, catalogue) =
                guidance(&classes, item["password_risk"].as_str().unwrap_or_default());
            let mut steps = Vec::new();
            for (code, text) in catalogue {
                let step = format!("alert:{id}:v1:{code}");
                let done = progress
                    .query_row([&step], |r| r.get::<_, bool>(0))
                    .optional()
                    .map_err(db_error)?
                    .unwrap_or(false);
                steps.push(json!({"id":step,"text":text,"done":done}));
            }
            item["id"] = json!(id);
            item["asset_id"] = json!(asset);
            item["address"] = json!(address);
            item["state"] = json!(status);
            item["risk"] = json!(risk);
            item["discovered_at"] = json!(row.get::<_, i64>(3).map_err(db_error)?);
            item["resolved_at"] = json!(at);
            item["ready_to_resolve"] = json!(steps.iter().all(|s| s["done"] == true));
            item["steps"] = Value::Array(steps);
            alerts.push(item);
        }
        if sort != "date" {
            alerts.sort_by_key(|v| match v["risk"].as_str() {
                Some("high") => 0,
                Some("medium") => 1,
                _ => 2,
            });
        }
        Ok(json!({"alerts":alerts,"unresolved":unresolved,"resolved":resolved}))
    }

    pub fn show(&self, id: &str) -> Result<Value> {
        let mut list = self.alerts("", "date")?;
        let mut alert = list["alerts"]
            .as_array_mut()
            .and_then(|a| a.iter_mut().find(|v| v["id"] == id))
            .ok_or("unknown alert")?
            .take();
        let events=self.db.prepare("SELECT at,action,note FROM monitor_history WHERE alert_id=? ORDER BY rowid").map_err(db_error)?.query_map([id],|r|Ok(json!({"at":r.get::<_,i64>(0)?,"action":r.get::<_,String>(1)?,"note":r.get::<_,String>(2)?}))).map_err(db_error)?.collect::<rusqlite::Result<Vec<_>>>().map_err(db_error)?;
        alert["history"] = Value::Array(events);
        Ok(alert)
    }

    pub fn update_alert(&self, args: &Value, now: i64) -> Result<Value> {
        if args["confirm"] != true {
            return Err("explicit confirmation required".into());
        }
        let id = args["id"].as_str().ok_or("alert id required")?;
        let action = args["action"].as_str().ok_or("action required")?;
        let tx = self.db.unchecked_transaction().map_err(db_error)?;
        let current = self.show(id)?;
        match action {
            "create_tasks" => {
                for step in current["steps"].as_array().ok_or("missing steps")? {
                    tx.execute("INSERT INTO monitor_tasks(id,owner,title,created_at) VALUES(?,?,?,?) ON CONFLICT(id) DO NOTHING",params![step["id"].as_str(),format!("alert:{id}"),step["text"].as_str(),now]).map_err(db_error)?;
                }
            }
            "resolve" | "reopen" => {
                let at = (action == "resolve").then_some(now);
                if current["resolved_at"].is_null() == at.is_some() {
                    tx.execute(
                        "UPDATE monitor_alerts SET resolved=? WHERE id=?",
                        params![at, id],
                    )
                    .map_err(db_error)?;
                    tx.execute(
                        "INSERT INTO monitor_history VALUES(?,?,?,?)",
                        params![id, now, action, args["note"].as_str().unwrap_or_default()],
                    )
                    .map_err(db_error)?;
                }
            }
            _ => return Err("invalid alert action".into()),
        }
        tx.commit().map_err(db_error)?;
        self.show(id)
    }
}

#[test]
fn risk_and_steps_cover_every_class_including_unknowns() {
    for (class, expected, step) in [
        ("Email addresses", "low", "phishing"),
        ("Phone numbers", "low", "phishing"),
        ("Passwords", "high", "mfa"),
        ("Bank account numbers", "high", "statements"),
        ("Names", "medium", "phishing"),
        ("Unrecognized data", "medium", "phishing"),
    ] {
        let (risk, steps) = guidance(&[class.into()], "unknown");
        assert_eq!(risk, expected);
        assert!(steps.iter().any(|s| s.0 == step));
    }
    assert_eq!(guidance(&[], "plaintext").0, "high");
}
