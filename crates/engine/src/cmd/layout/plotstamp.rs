// Added by BridgeTower GP, December 2026. See BRIDGETOWER-CHANGES.md.
//! PLOTSTAMP: which fields the plot stamp prints (AutoCAD's Plot Stamp dialog): drawing name,
//! layout name, date and time, login name, device name, paper size, plot scale and two
//! user-defined fields. A user setting, like AutoCAD's: the host keeps it in the user profile
//! ([`profile`], [`restore`]), not in the drawing.
//!
//! `plotstamp {}` reports the settings; `{"login": true, "user1": "Job 2041"}` changes some (all
//! or nothing); `{"reset": true}` restores the defaults first. Typed in the desktop app, PLOTSTAMP
//! opens the Plot Stamp dialog.

use std::sync::Mutex;

use serde_json::{Map, Value, json};

use super::{CommandSpec, Result, Session, bad};
use crate::cmd::always;

/// The longest user-defined field.
pub const MAX_USER_FIELD: usize = 100;

/// The fields a plot stamp prints.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StampFields {
    pub drawing: bool,
    pub layout: bool,
    pub date: bool,
    pub login: bool,
    pub device: bool,
    pub paper: bool,
    pub scale: bool,
    pub user1: String,
    pub user2: String,
}

impl StampFields {
    /// What a plot stamp prints until the user changes it.
    pub const DEFAULT: StampFields = StampFields {
        drawing: true,
        layout: true,
        date: true,
        login: false,
        device: true,
        paper: true,
        scale: true,
        user1: String::new(),
        user2: String::new(),
    };

    /// The switches by their JSON names, in the order the stamp prints them.
    fn switches(&mut self) -> [(&'static str, &mut bool); 7] {
        [
            ("drawing", &mut self.drawing),
            ("layout", &mut self.layout),
            ("date", &mut self.date),
            ("login", &mut self.login),
            ("device", &mut self.device),
            ("paper", &mut self.paper),
            ("scale", &mut self.scale),
        ]
    }

    pub fn to_json(&self) -> Value {
        let mut c = self.clone();
        let mut m = Map::new();
        for (k, on) in c.switches() {
            m.insert(k.into(), json!(*on));
        }
        m.insert("user1".into(), json!(self.user1));
        m.insert("user2".into(), json!(self.user2));
        Value::Object(m)
    }

    /// `self` with the entries of `p` applied; unknown or malformed entries are errors.
    fn with(&self, cmd: &str, p: &Value) -> Result<StampFields> {
        let obj = match p {
            Value::Null => return Ok(self.clone()),
            Value::Object(o) => o,
            _ => return Err(bad(cmd, "expected an object")),
        };
        let mut out = if obj.get("reset").and_then(Value::as_bool) == Some(true) { StampFields::DEFAULT } else { self.clone() };
        for (k, v) in obj {
            match k.as_str() {
                "reset" => {
                    v.as_bool().ok_or_else(|| bad(cmd, "`reset` must be true or false"))?;
                }
                "user1" | "user2" => {
                    let t = v.as_str().map(str::trim).ok_or_else(|| bad(cmd, format!("`{k}` must be text")))?;
                    if t.chars().count() > MAX_USER_FIELD || t.chars().any(char::is_control) {
                        return Err(bad(cmd, format!("`{k}` must be one line of at most {MAX_USER_FIELD} characters")));
                    }
                    if k == "user1" { out.user1 = t.to_string() } else { out.user2 = t.to_string() }
                }
                _ => {
                    let on = v.as_bool().ok_or_else(|| bad(cmd, format!("`{k}` must be true or false")))?;
                    let slot =
                        out.switches().into_iter().find(|(n, _)| *n == k).map(|(_, s)| s).ok_or_else(|| bad(cmd, format!("unknown field `{k}`")))?;
                    *slot = on;
                }
            }
        }
        Ok(out)
    }
}

static FIELDS: Mutex<StampFields> = Mutex::new(StampFields::DEFAULT);

/// The current plot stamp fields.
pub fn fields() -> StampFields {
    FIELDS.lock().map(|g| g.clone()).unwrap_or(StampFields::DEFAULT)
}

fn set_fields(f: StampFields) {
    if let Ok(mut g) = FIELDS.lock() {
        *g = f;
    }
}

/// The settings for the user profile.
pub fn profile() -> Value {
    fields().to_json()
}

/// Restore settings saved by [`profile`]; a malformed profile leaves them as they are.
pub fn restore(v: &Value) {
    if let Ok(f) = fields().with("plotstamp", v) {
        set_fields(f);
    }
}

/// The login name the stamp prints (the OS user).
pub fn login_name() -> String {
    ["USERNAME", "USER", "LOGNAME"]
        .iter()
        .find_map(|k| std::env::var(k).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty()))
        .unwrap_or_default()
        .chars()
        .take(64)
        .collect()
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("plotstamp", "Plot Stamp...", run_plotstamp)
            .params("{reset?: bool, drawing?, layout?, date?, login?, device?, paper?, scale?: bool, user1?, user2?: text} (no parameters: the current settings)")
            .enabled(always)
            .noundo(),
    ]
}

fn run_plotstamp(_s: &mut Session, p: &Value) -> Result<Value> {
    let f = fields().with("plotstamp", p)?;
    set_fields(f.clone());
    Ok(f.to_json())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_parse_and_refuse_bad_values() {
        let base = StampFields::DEFAULT;
        let f = base.with("plotstamp", &json!({"login": true, "scale": false, "user1": " Job 2041 "})).unwrap();
        assert!(f.login && !f.scale && f.drawing);
        assert_eq!(f.user1, "Job 2041");
        assert_eq!(f.with("plotstamp", &json!({"reset": true})).unwrap(), StampFields::DEFAULT);
        for bad_value in [json!({"login": 1}), json!({"nope": true}), json!({"user2": "a\nb"}), json!({"user1": "x".repeat(101)}), json!([1])] {
            assert!(base.with("plotstamp", &bad_value).is_err(), "{bad_value}");
        }
        assert_eq!(base.to_json()["device"], json!(true));
    }
}
