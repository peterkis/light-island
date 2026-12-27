//! Validate an entire envelope before replacing the current mirror. Rebuild
//! nested objects from known fields, especially identities reused in requests.
use super::{json, Value};
use std::collections::HashSet;

const ROUTES: [&str; 14] = [
    "orders",
    "critical",
    "reports",
    "finance",
    "handoff",
    "followup",
    "report-version",
    "specimen",
    "blood",
    "pharmacy",
    "examination",
    "transport",
    "consult",
    "equipment",
];

pub(super) fn route(id: &Value) -> Option<&'static str> {
    let digits = id.as_str()?.strip_prefix('S')?;
    if digits.len() != 2 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let number = digits.parse::<usize>().ok()?;
    ROUTES.get(number.checked_sub(2)?).copied()
}

pub(super) fn text(value: &Value, limit: usize) -> bool {
    value
        .as_str()
        .is_some_and(|s| !s.is_empty() && s.encode_utf16().count() <= limit)
}

fn valid_keys(input: &Value, keys: &[&str]) -> bool {
    input
        .as_object()
        .is_some_and(|map| map.keys().all(|k| keys.contains(&k.as_str())))
}
pub(super) fn copy(input: &Value, keys: &[&str]) -> Value {
    keys.iter()
        .filter_map(|key| input.get(key).map(|v| ((*key).to_owned(), v.clone())))
        .collect()
}
pub(super) fn identity(value: &Value) -> Option<Value> {
    let keys = ["source", "campus", "encounter", "object"];
    keys.iter()
        .all(|key| text(&value[key], 160))
        .then(|| copy(value, &keys))
}
pub(super) fn activity(a: &Value) -> Option<Value> {
    let id = identity(&a["identity"])?;
    if a["routeKind"] != route(&a["scenario"])?
        || !a["version"]
            .as_u64()
            .is_some_and(|n| (1..=9_007_199_254_740_991).contains(&n))
        || !a["stage"].is_u64()
        || ![
            ("title", 180),
            ("compact", 80),
            ("body", 900),
            ("sourceState", 160),
            ("guard", 400),
            ("patient", 120),
            ("actionLabel", 80),
        ]
        .iter()
        .all(|(k, limit)| text(&a[k], *limit))
        || !matches!(
            a["tone"].as_str()?,
            "info" | "warning" | "error" | "success" | "neutral"
        )
        || !matches!(a["priority"].as_str()?, "routine" | "important")
        || !matches!(a["scope"].as_str()?, "clinician" | "finance" | "logistics")
        || !a["withdrawn"].is_boolean()
        || !["sourceAt", "syncedAt"].iter().all(|key| {
            a.get(key)
                .is_some_and(|v| v.is_null() || v.as_f64().is_some_and(|n| n >= 0.0))
        })
    {
        return None;
    }
    let fields = a["fields"].as_array()?;
    if fields.len() > 8
        || !fields.iter().all(|f| {
            text(&f["label"], 80)
                && text(&f["value"], 400)
                && f.get("at").is_some_and(|n| n.is_null() || n.is_number())
        })
    {
        return None;
    }
    let mut clean = copy(
        a,
        &[
            "version",
            "stage",
            "title",
            "compact",
            "body",
            "sourceState",
            "guard",
            "patient",
            "actionLabel",
            "tone",
            "priority",
            "scope",
            "withdrawn",
            "sourceAt",
            "syncedAt",
            "scenario",
            "routeKind",
        ],
    );
    clean["identity"] = id;
    clean["fields"] = Value::Array(
        fields
            .iter()
            .map(|f| copy(f, &["label", "value", "at"]))
            .collect(),
    );
    if let Some(r) = a.get("labRef") {
        if a["scenario"] != "S04" || !text(&r["id"], 160) || r["abnormalCount"].as_u64()? > 128 {
            return None;
        }
        clean["labRef"] = copy(r, &["id", "abnormalCount"]);
    }
    Some(clean)
}

pub(super) fn report(r: &Value, activity: &Value) -> Option<Value> {
    let items = r["items"].as_array()?;
    let name = r["maskedName"].as_str()?.strip_suffix("**")?;
    if items.len() > 128
        || !text(&r["id"], 160)
        || r["id"] != activity["labRef"]["id"]
        || identity(&r["identity"])? != activity["identity"]
        || r["version"] != activity["version"]
        || !["title", "source", "sex", "specimen", "reportedAt"]
            .iter()
            .all(|k| text(&r[k], 160))
        || !(1..=2).contains(&name.encode_utf16().count())
        || r["age"].as_u64()? > 130
        || r.to_string().encode_utf16().count() > 65_536
    {
        return None;
    }
    let mut ids = HashSet::new();
    let mut rows = Vec::with_capacity(items.len());
    for i in items {
        if !text(&i["id"], 80)
            || !ids.insert(i["id"].as_str()?)
            || !text(&i["name"], 80)
            || !text(&i["abbr"], 24)
            || i["unit"].as_str()?.encode_utf16().count() > 32
            || !["value", "lo", "hi"]
                .iter()
                .all(|k| i.get(k).is_some_and(|n| n.is_null() || n.is_number()))
            || !matches!(i["flag"].as_str()?, "H" | "L" | "N" | "A" | "unknown")
            || i.get("text").is_some_and(|s| !text(s, 80))
        {
            return None;
        }
        rows.push(copy(
            i,
            &[
                "id", "name", "abbr", "unit", "value", "lo", "hi", "flag", "text",
            ],
        ));
    }
    let mut clean = copy(
        r,
        &[
            "id",
            "version",
            "title",
            "source",
            "sex",
            "maskedName",
            "specimen",
            "reportedAt",
            "age",
        ],
    );
    clean["identity"] = activity["identity"].clone();
    clean["items"] = Value::Array(rows);
    Some(clean)
}

const SOURCE: [&str; 6] = [
    "privacy",
    "role",
    "locked",
    "fullscreen",
    "connectivity",
    "routeFault",
];
const PREFERENCES: [&str; 8] = [
    "dock",
    "compactText",
    "backgroundDark",
    "hideIdle",
    "autoPreview",
    "reduced",
    "quiet",
    "textScale",
];

pub(super) fn settings(current: &Value, patch: &Value, source: bool) -> Option<Value> {
    if !valid_keys(patch, if source { &SOURCE } else { &PREFERENCES }) {
        return None;
    }
    let mut next = current.clone();
    for (key, v) in patch.as_object()? {
        let valid = match key.as_str() {
            "role" => matches!(v.as_str()?, "clinician" | "finance" | "logistics" | "none"),
            "dock" => matches!(v.as_str()?, "notch" | "floating"),
            "connectivity" => matches!(v.as_str()?, "fresh" | "offline" | "stale"),
            "routeFault" => matches!(v.as_str()?, "none" | "failed" | "mismatch"),
            "textScale" => {
                next[key] = json!(v.as_f64()?.clamp(1.0, 2.25));
                continue;
            }
            _ => v.is_boolean(),
        };
        if !valid {
            return None;
        }
        next[key] = v.clone();
    }
    Some(next)
}

#[cfg(feature = "qa")]
pub(super) fn fixture_settings(current: &Value, patch: &Value) -> Option<Value> {
    let merged = settings(current, &copy(patch, &SOURCE), true)?;
    settings(&merged, &copy(patch, &PREFERENCES), false)
}
