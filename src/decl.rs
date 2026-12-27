// SPDX-License-Identifier: LGPL-3.0-only WITH LGPL-3.0-linking-exception
// Copyright (C) 2026 Julian Corbet

//! The declaration: LLDAP `users.json` and `groups.json`. Both are arrays of
//! objects; custom attributes are flat keys next to the standard ones.

use serde_json::{Map, Value};

#[derive(Debug, Clone, PartialEq)]
pub struct Person {
    pub id: String,
    pub display_name: Option<String>,
    /// The first names as declared (may be empty).
    pub first_name: String,
    /// The surname as declared (may be empty).
    pub last_name: String,
    /// A contact address. Not a mailbox; cmlu never uses it as a mail address.
    pub email: Option<String>,
    pub groups: Vec<String>,
    attrs: Map<String, Value>,
}

impl Person {
    /// A person without custom attributes, e.g. one that is about to be added.
    pub fn new(
        id: &str,
        first_name: &str,
        last_name: &str,
        display_name: Option<&str>,
        email: Option<&str>,
        groups: &[String],
    ) -> Person {
        Person {
            id: id.to_string(),
            display_name: display_name.map(str::to_string),
            first_name: first_name.to_string(),
            last_name: last_name.to_string(),
            email: email.map(str::to_string),
            groups: groups.to_vec(),
            attrs: Map::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub name: String,
    attrs: Map<String, Value>,
}

/// A declared entry that carries flat custom attributes.
pub trait Attrs {
    /// How errors name the entry, e.g. `user alice`.
    fn label(&self) -> String;
    fn attrs(&self) -> &Map<String, Value>;

    /// A string attribute: `Ok(None)` when absent, an error when it is not a
    /// string. An empty string counts as absent.
    fn attr(&self, key: &str) -> Result<Option<&str>, String> {
        match self.attrs().get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(s)) if s.trim().is_empty() => Ok(None),
            Some(Value::String(s)) => Ok(Some(s.trim())),
            Some(_) => Err(format!("{}: attribute {key} is not a string", self.label())),
        }
    }

    /// A list-of-strings attribute: empty when absent or null. Anything but
    /// an array of non-empty strings is an error naming the entry.
    fn list(&self, key: &str) -> Result<Vec<String>, String> {
        match self.attrs().get(key) {
            None | Some(Value::Null) => Ok(Vec::new()),
            Some(Value::Array(a)) => a
                .iter()
                .map(|v| match v {
                    Value::String(s) if !s.trim().is_empty() => Ok(s.trim().to_string()),
                    Value::String(_) => {
                        Err(format!("{}: {key} holds an empty element", self.label()))
                    }
                    _ => Err(format!(
                        "{}: {key} holds a non-string element",
                        self.label()
                    )),
                })
                .collect(),
            Some(_) => Err(format!(
                "{}: attribute {key} is not an array of strings",
                self.label()
            )),
        }
    }

    /// The keys that are `<prefix>` plus digits (the retired numbered alias
    /// attributes) and carry a value, sorted.
    fn numbered_keys(&self, prefix: &str) -> Vec<String> {
        let mut v: Vec<String> = self
            .attrs()
            .iter()
            .filter(|(k, v)| {
                k.strip_prefix(prefix)
                    .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
                    && !matches!(v, Value::Null)
                    && !matches!(v, Value::String(s) if s.trim().is_empty())
            })
            .map(|(k, _)| k.clone())
            .collect();
        v.sort();
        v
    }

    /// Whether the key carries a value (not absent, null or blank).
    fn has_value(&self, key: &str) -> bool {
        match self.attrs().get(key) {
            None | Some(Value::Null) => false,
            Some(Value::String(s)) => !s.trim().is_empty(),
            Some(_) => true,
        }
    }
}

impl Attrs for Person {
    fn label(&self) -> String {
        format!("user {}", self.id)
    }
    fn attrs(&self) -> &Map<String, Value> {
        &self.attrs
    }
}

impl Attrs for Group {
    fn label(&self) -> String {
        format!("group {}", self.name)
    }
    fn attrs(&self) -> &Map<String, Value> {
        &self.attrs
    }
}

fn entries(text: &str, what: &str) -> Result<Vec<Map<String, Value>>, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("{what}: {e}"))?;
    let Value::Array(a) = v else {
        return Err(format!("{what}: expected an array of objects"));
    };
    a.into_iter()
        .enumerate()
        .map(|(i, e)| match e {
            Value::Object(m) => Ok(m),
            _ => Err(format!("{what}[{i}]: not an object")),
        })
        .collect()
}

fn text_field(m: &Map<String, Value>, key: &str, at: &str) -> Result<String, String> {
    match m.get(key) {
        Some(Value::String(s)) if !s.is_empty() => Ok(s.clone()),
        _ => Err(format!("{at}: missing or empty string field {key}")),
    }
}

fn text_or_empty(m: &mut Map<String, Value>, key: &str, id: &str) -> Result<String, String> {
    match m.remove(key) {
        Some(Value::String(s)) => Ok(s),
        Some(Value::Null) | None => Ok(String::new()),
        Some(_) => Err(format!("user {id}: {key} is not a string")),
    }
}

/// Parse `users.json`. Sorted by id; a duplicate id is an error.
pub fn parse_users(text: &str) -> Result<Vec<Person>, String> {
    let mut out: Vec<Person> = Vec::new();
    for (i, mut m) in entries(text, "users")?.into_iter().enumerate() {
        let id = text_field(&m, "id", &format!("users[{i}]"))?;
        let display_name = match m.remove("displayName") {
            Some(Value::String(s)) if !s.is_empty() => Some(s),
            Some(Value::String(_)) | Some(Value::Null) | None => None,
            Some(_) => return Err(format!("user {id}: displayName is not a string")),
        };
        let first_name = text_or_empty(&mut m, "firstName", &id)?;
        let last_name = text_or_empty(&mut m, "lastName", &id)?;
        let email = match m.remove("email") {
            Some(Value::String(s)) if !s.trim().is_empty() => Some(s.trim().to_string()),
            Some(Value::String(_)) | Some(Value::Null) | None => None,
            Some(_) => return Err(format!("user {id}: email is not a string")),
        };
        let groups = match m.remove("groups") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(a)) => a
                .into_iter()
                .map(|g| match g {
                    Value::String(s) => Ok(s),
                    _ => Err(format!("user {id}: groups holds a non-string")),
                })
                .collect::<Result<_, _>>()?,
            Some(_) => return Err(format!("user {id}: groups is not an array")),
        };
        if out.iter().any(|p| p.id == id) {
            return Err(format!("user {id} is declared twice"));
        }
        out.push(Person {
            id,
            display_name,
            first_name,
            last_name,
            email,
            groups,
            attrs: m,
        });
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(out)
}

/// Parse `groups.json`. Sorted by name; a duplicate name is an error.
pub fn parse_groups(text: &str) -> Result<Vec<Group>, String> {
    let mut out: Vec<Group> = Vec::new();
    for (i, m) in entries(text, "groups")?.into_iter().enumerate() {
        let name = text_field(&m, "name", &format!("groups[{i}]"))?;
        if out.iter().any(|g| g.name == name) {
            return Err(format!("group {name} is declared twice"));
        }
        out.push(Group { name, attrs: m });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_sorts() {
        let u = parse_users(
            r#"[{"id":"zed","groups":["g"],"mailbox":"z@example.org"},{"id":"amy","displayName":"Amy"}]"#,
        )
        .unwrap();
        assert_eq!(u[0].id, "amy");
        assert_eq!(u[0].display_name.as_deref(), Some("Amy"));
        assert_eq!(u[1].attr("mailbox").unwrap(), Some("z@example.org"));
        assert_eq!(u[1].groups, ["g"]);
    }

    #[test]
    fn rejects_bad_input() {
        for t in [
            "{}",
            "[1]",
            "[{}]",
            r#"[{"id":"a"},{"id":"a"}]"#,
            r#"[{"id":"a","groups":"x"}]"#,
            r#"[{"id":"a","groups":[1]}]"#,
            "nope",
        ] {
            assert!(parse_users(t).is_err(), "{t}");
        }
        assert!(parse_groups(r#"[{"name":"g"},{"name":"g"}]"#).is_err());
        assert!(parse_groups(r#"[{"gid":1}]"#).is_err());
    }

    #[test]
    fn attribute_access() {
        let u = parse_users(r#"[{"id":"a","mailbox":5,"mailalias2":"x","mailalias10":"y","mailaliasx":"z","mailalias3":"","empty":" ","mailalias":["a@x.org"," b@x.org "]}]"#)
            .unwrap();
        assert!(u[0].attr("mailbox").is_err());
        assert_eq!(u[0].attr("empty").unwrap(), None);
        assert_eq!(u[0].attr("missing").unwrap(), None);
        assert_eq!(
            u[0].numbered_keys("mailalias"),
            ["mailalias10", "mailalias2"]
        );
        assert_eq!(u[0].list("mailalias").unwrap(), ["a@x.org", "b@x.org"]);
        assert_eq!(u[0].list("missing").unwrap(), Vec::<String>::new());
        assert!(u[0].has_value("mailbox") && !u[0].has_value("empty"));
    }

    #[test]
    fn list_attribute_errors_name_the_entry() {
        for (t, what) in [
            (r#"[{"id":"a","mailalias":"x@y.org"}]"#, "not an array"),
            (r#"[{"id":"a","mailalias":[1]}]"#, "non-string"),
            (r#"[{"id":"a","mailalias":[" "]}]"#, "empty element"),
        ] {
            let u = parse_users(t).unwrap();
            let e = u[0].list("mailalias").unwrap_err();
            assert!(e.starts_with("user a:") && e.contains(what), "{e}");
        }
    }

    #[test]
    fn names_and_contact_are_read() {
        let u = parse_users(
            r#"[{"id":"a","firstName":"Ann","lastName":"Lee","email":"a@b.c"},{"id":"b"}]"#,
        )
        .unwrap();
        assert_eq!(
            (u[0].first_name.as_str(), u[0].last_name.as_str()),
            ("Ann", "Lee")
        );
        assert_eq!(u[0].email.as_deref(), Some("a@b.c"));
        assert_eq!((u[1].first_name.as_str(), u[1].email.clone()), ("", None));
        assert!(parse_users(r#"[{"id":"a","firstName":1}]"#).is_err());
    }
}
