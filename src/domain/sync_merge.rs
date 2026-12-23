//! Fusion à trois des objets simples (#44) : l'état commun, celui de l'appareil et celui
//! du service.
//!
//! Un champ changé d'un seul côté garde ce changement. Changé des deux, la valeur de
//! l'appareil qui synchronise en dernier l'emporte. Sans état commun, le service
//! l'emporte, mais son absence de liste n'efface pas celle de l'appareil. Les résultats de révision ne passent jamais par ici : voir `cycle_line`.
use serde_json::{Map, Value};

/// Comment fusionner une liste de lignes.
#[derive(Debug, Clone, Copy)]
pub enum List {
    /// Lignes indépendantes, désignées par ces colonnes.
    Keyed(&'static [&'static str]),
    /// Listes qui n'ont de sens qu'ensemble : toutes viennent du même côté.
    Whole,
}

type Object = Map<String, Value>;

fn pick<'a>(
    base: Option<Option<&'a Value>>,
    local: Option<&'a Value>,
    remote: Option<&'a Value>,
) -> Option<&'a Value> {
    match base {
        Some(base) if local != base => local,
        _ => remote,
    }
}

/// Fusionne deux contenus de même genre. `groups` réunit les colonnes de `row` qui ne se
/// séparent pas, `lists` décrit les autres champs.
pub fn merge(
    base: Option<&Value>,
    local: &Value,
    remote: &Value,
    groups: &[&[&str]],
    lists: &[(&str, List)],
) -> Value {
    if local == remote || base == Some(local) {
        return remote.clone();
    }
    if base == Some(remote) {
        return local.clone();
    }
    let mut merged = remote.clone();
    if let (Some(l), Some(r)) = (local["row"].as_object(), remote["row"].as_object()) {
        let b = base.and_then(|b| b["row"].as_object());
        merged["row"] = Value::Object(row(b, l, r, groups));
    }
    let whole = lists
        .iter()
        .filter(|(_, list)| matches!(list, List::Whole))
        .map(|(name, _)| *name);
    let whole: Vec<&str> = whole.collect();
    let empty = |side: &Value| {
        let rows = |name: &&str| side[*name].as_array().is_none_or(Vec::is_empty);
        whole.iter().all(rows)
    };
    let ours = match base {
        Some(base) => whole.iter().any(|name| base[*name] != local[*name]),
        None => empty(remote),
    };
    if ours {
        for name in whole {
            merged[name] = local[name].clone();
        }
    }
    for (name, list) in lists {
        if let List::Keyed(key) = list {
            let base = base.map(|b| &b[*name]);
            merged[*name] = keyed(base, &local[*name], &remote[*name], key);
        }
    }
    merged
}

fn row(base: Option<&Object>, local: &Object, remote: &Object, groups: &[&[&str]]) -> Object {
    let mut merged = Object::new();
    for name in remote.keys() {
        let alone = [name.as_str()];
        let group = groups.iter().find(|g| g.contains(&name.as_str()));
        let group = group.map_or(&alone[..], |g| *g);
        // Un groupe changé d'un côté vient de ce côté en entier.
        let changed = base.is_some_and(|base| group.iter().any(|n| base.get(*n) != local.get(*n)));
        let side = if changed { local } else { remote };
        merged.insert(name.clone(), side.get(name).cloned().unwrap_or(Value::Null));
    }
    merged
}

fn keyed(base: Option<&Value>, local: &Value, remote: &Value, key: &[&str]) -> Value {
    let rows = |list: &Value| list.as_array().cloned().unwrap_or_default();
    let same = |a: &Value, b: &Value| key.iter().all(|column| a[*column] == b[*column]);
    let (local, remote) = (rows(local), rows(remote));
    let base = base.map(rows);
    let find = |list: &[Value], row: &Value| list.iter().find(|r| same(r, row)).cloned();
    let mut merged: Vec<Value> = Vec::new();
    for row in remote.iter().chain(&local) {
        if merged.iter().any(|m| same(m, row)) {
            continue;
        }
        let (l, r) = (find(&local, row), find(&remote, row));
        let before = base.as_ref().map(|b| find(b, row));
        // Sans état commun, une ligne d'un seul côté est un ajout.
        let kept = match &before {
            None => r.as_ref().or(l.as_ref()),
            Some(before) => pick(Some(before.as_ref()), l.as_ref(), r.as_ref()),
        };
        merged.extend(kept.cloned());
    }
    let order = |row: &Value| -> Vec<String> {
        key.iter().map(|column| row[*column].to_string()).collect()
    };
    merged.sort_by_key(order);
    Value::Array(merged)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const GROUPS: &[&[&str]] = &[&["outcome", "score"]];
    const LISTS: &[(&str, List)] = &[
        ("days", List::Keyed(&["day"])),
        ("programs", List::Whole),
        ("items", List::Whole),
    ];

    fn object(row: Value, days: Value) -> Value {
        json!({ "v": 1, "row": row, "days": days, "programs": [], "items": [] })
    }

    fn merged(base: Option<&Value>, local: &Value, remote: &Value) -> Value {
        merge(base, local, remote, GROUPS, LISTS)
    }

    #[test]
    fn changes_to_different_fields_are_both_kept() {
        let base = object(json!({ "name": "A", "color": "x" }), json!([]));
        let local = object(json!({ "name": "B", "color": "x" }), json!([]));
        let remote = object(json!({ "name": "A", "color": "y" }), json!([]));
        let both = object(json!({ "name": "B", "color": "y" }), json!([]));
        assert_eq!(merged(Some(&base), &local, &remote), both);
        // Le même champ : le dernier à synchroniser l'emporte. Sans base, le service.
        let other = object(json!({ "name": "C", "color": "x" }), json!([]));
        assert_eq!(merged(Some(&base), &local, &other), local);
        assert_eq!(merged(None, &local, &other), other);
    }

    #[test]
    fn grouped_columns_come_from_one_side() {
        let exam = |outcome: Value, score: Value| {
            object(json!({ "outcome": outcome, "score": score }), json!([]))
        };
        let base = exam(Value::Null, Value::Null);
        let local = exam(json!("absent"), Value::Null);
        let remote = exam(json!("score"), json!(1500));
        assert_eq!(merged(Some(&base), &local, &remote), local);
        let row = json!({ "outcome": Value::Null, "score": Value::Null, "day": "z" });
        let elsewhere = object(row, json!([]));
        let with_day = merged(Some(&base), &local, &elsewhere);
        assert_eq!(with_day["row"]["outcome"], "absent");
    }

    #[test]
    fn additions_and_removals_of_both_sides_apply() {
        let days = |list: &[&str]| {
            let list: Vec<_> = list.iter().map(|day| json!({ "day": day })).collect();
            object(json!({}), json!(list))
        };
        let base = days(&["1", "2", "3"]);
        let result = merged(
            Some(&base),
            &days(&["1", "2", "5"]),
            &days(&["2", "3", "4"]),
        );
        assert_eq!(result, days(&["2", "4", "5"]));
        assert_eq!(
            merged(None, &days(&["1"]), &days(&["2"])),
            days(&["1", "2"])
        );
    }

    #[test]
    fn linked_lists_are_never_mixed() {
        let program = |level: &str, item: &str| json!({ "v": 1, "row": {}, "days": [], "programs": [level], "items": [item] });
        let base = program("a", "x");
        let local = program("a", "y");
        let remote = program("b", "z");
        assert_eq!(merged(Some(&base), &local, &remote), local);
        assert_eq!(merged(None, &local, &remote), remote);
        // Rien n'est effacé par un appareil qui n'a encore rien reçu.
        let nothing = object(json!({}), json!([]));
        assert_eq!(merged(None, &local, &nothing), local);
        assert_eq!(merged(None, &nothing, &local), local);
    }
}
