use super::{Monitor, Result, db_error};
use crate::breach::{BreachSource, Hibp, XposedOrNot};
use rusqlite::params;
use serde_json::{Value, json};
use std::time::Duration;

const DAY: i64 = 86400;

#[cfg(test)]
#[path = "checks_tests.rs"]
mod tests;

impl Monitor<'_> {
    pub fn notify(&self, id: &str, kind: &str) -> Result<()> {
        let s = self.settings()?;
        if (s.email_notifications || s.mac_notifications)
            && ((kind == "alert" && s.enabled) || (kind == "footprint" && s.monthly))
        {
            self.db
                .execute(
                    "INSERT OR IGNORE INTO monitor_notifications VALUES(?,?,?,?)",
                    params![id, kind, s.mac_notifications, s.email_notifications],
                )
                .map_err(db_error)?;
        }
        Ok(())
    }

    /// Only send a generic notice, never an address, service name or finding.
    pub fn deliver_email(&self, mut send: impl FnMut(&str) -> Result<()>) -> Result<usize> {
        let mut count = 0;
        let pending = self
            .db
            .prepare("SELECT id,kind FROM monitor_notifications WHERE email=1 ORDER BY rowid")
            .map_err(db_error)?
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map_err(db_error)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(db_error)?;
        for (id, kind) in pending {
            let tx = self.db.unchecked_transaction().map_err(db_error)?;
            if tx
                .execute(
                    "UPDATE monitor_notifications SET email=0 WHERE id=? AND email=1",
                    [id],
                )
                .map_err(db_error)?
                == 1
            {
                send(&kind)?;
                count += 1;
            }
            tx.commit().map_err(db_error)?;
        }
        Ok(count)
    }

    pub fn check(&self, now: i64, dry_run: bool, scheduled: bool) -> Result<Value> {
        let default = XposedOrNot::default();
        let reference = std::env::var("SYMERASEME_HIBP_KEY_REF").ok();
        let hibp = if !dry_run && self.settings()?.enabled {
            Hibp::from_optional_reference(reference.as_deref())?
        } else {
            None
        };
        let mut sources: Vec<&dyn BreachSource> = vec![&default];
        if let Some(ref h) = hibp {
            sources.push(h);
        }
        self.check_with(now, dry_run, scheduled, &sources, std::thread::sleep)
    }

    fn check_with(
        &self,
        now: i64,
        dry_run: bool,
        scheduled: bool,
        sources: &[&dyn BreachSource],
        sleep: impl Fn(Duration),
    ) -> Result<Value> {
        let mut planned = Vec::new();
        let mut errors = Vec::new();
        let mut fresh = 0;
        let enabled = self.settings()?.enabled;
        if enabled {
            let assets = self.assets()?;
            let mut candidates: Vec<_> = assets["assets"]
                .as_array()
                .ok_or("invalid assets")?
                .iter()
                .filter(|a| a["kind"] == "email" && a["enabled"] == true)
                .collect();
            candidates.sort_by_key(|a| a["last_checked"].as_i64());
            // Every adapter makes at most two attempts. Reserve both before I/O,
            // including failures, so concurrent runs cannot exceed 24/hour, 96/day.
            let mut budget = self.remaining(now)?;
            let mut started = false;
            for asset in candidates {
                if scheduled
                    && asset["last_checked"]
                        .as_i64()
                        .is_some_and(|last| now.saturating_sub(last) < DAY)
                {
                    continue;
                }
                if budget == 0 {
                    break;
                }
                let id = asset["id"].as_str().ok_or("missing id")?;
                let address = asset["value"].as_str().ok_or("missing address")?;
                super::validate("email", address)?;
                if !dry_run {
                    if started {
                        sleep(Duration::from_secs(1));
                    }
                    let tx = self.db.unchecked_transaction().map_err(db_error)?;
                    let changed=tx.execute("UPDATE monitor_assets SET last_checked=?1 WHERE id=?2 AND enabled=1 AND (?3=0 OR last_checked IS NULL OR last_checked<=?4)",params![now,id,scheduled,now.saturating_sub(DAY)]).map_err(db_error)?;
                    if changed == 0 || !self.settings()?.enabled {
                        continue;
                    }
                    if self.remaining(now)? == 0 {
                        break;
                    }
                    tx.execute(
                        "DELETE FROM monitor_calls WHERE at<=?",
                        [now.saturating_sub(DAY)],
                    )
                    .map_err(db_error)?;
                    tx.execute("INSERT INTO monitor_calls VALUES(?,'lookup')", [now])
                        .map_err(db_error)?;
                    tx.commit().map_err(db_error)?;
                    started = true;
                    for source in sources {
                        if !self.settings()?.enabled
                            || !self
                                .db
                                .query_row(
                                    "SELECT enabled FROM monitor_assets WHERE id=?",
                                    [id],
                                    |r| r.get::<_, bool>(0),
                                )
                                .map_err(db_error)?
                        {
                            break;
                        }
                        match source.lookup(address) {
                            Ok(findings)=>{
                                let tx=self.db.unchecked_transaction().map_err(db_error)?;
                                for finding in findings {fresh+=usize::from(self.record(&tx,id,source.name(),finding,now)?);}
                                tx.commit().map_err(db_error)?;
                            }
                            Err(_)=>errors.push(json!({"asset_id":id,"source":source.name(),"error":"lookup failed"})),
                        }
                    }
                }
                planned.push(json!({"id":id,"email":address}));
                budget -= 1;
            }
        }
        Ok(
            json!({"enabled":enabled,"dry_run":dry_run,"checks":planned,"errors":errors,"new_alerts":fresh}),
        )
    }

    fn remaining(&self, now: i64) -> Result<i64> {
        self.db.query_row("SELECT max(0,min(12-count(CASE WHEN at>?1 THEN 1 END),48-count(*))) FROM monitor_calls WHERE at>?2",params![now.saturating_sub(3600),now.saturating_sub(DAY)],|r|r.get(0)).map_err(db_error)
    }
}
