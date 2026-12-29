//! Followed documents and configuration completion requests.

use crate::plugin::lock;
use crate::plugin::state::State;
use crate::properties::{FollowedDoc, catalog, complete};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use winc_plugin::{Fault, Host, Reply};

pub fn notify(shared: &Arc<Mutex<State>>, method: &str, params: &Value) {
    let mut state = lock(shared);
    match method {
        "winc/documentOpened" => {
            if let Some((id, doc)) = FollowedDoc::from_opened(params) {
                state.docs.insert(id, doc);
            }
        }
        "winc/documentChanged" => {
            if let Some(id) = params.get("document").and_then(Value::as_u64)
                && let Some(doc) = state.docs.get_mut(&id)
            {
                doc.apply_changed(params);
            }
        }
        "winc/documentClosed" => {
            if let Some(id) = params.get("document").and_then(Value::as_u64) {
                state.docs.remove(&id);
            }
        }
        _ => {}
    }
}

pub fn complete_request(_host: &Host, shared: &Arc<Mutex<State>>, params: &Value) -> Reply {
    let Some(document) = params.get("document").and_then(Value::as_u64) else {
        return Err(Fault::Invalid.into());
    };
    let line = params.pointer("/position/line").and_then(Value::as_u64);
    let column = params.pointer("/position/column").and_then(Value::as_u64);
    let (Some(line), Some(column)) = (line, column) else {
        return Err(Fault::Invalid.into());
    };
    let state = lock(shared);
    let Some(doc) = state.docs.get(&document) else {
        return Ok(json!({"items": [], "isIncomplete": false}));
    };
    let language = if !doc.language.is_empty() {
        doc.language.clone()
    } else {
        infer_language(doc.path.as_deref())
            .unwrap_or_default()
            .to_owned()
    };
    let result = complete(
        catalog(),
        &state.project_metadata,
        &language,
        &doc.text,
        line as usize,
        column as usize,
    );
    Ok(json!({
      "items": result.items,
      "isIncomplete": result.incomplete,
    }))
}

fn infer_language(path: Option<&str>) -> Option<&'static str> {
    let path = path?.to_lowercase();
    if path.ends_with(".properties") {
        Some("properties")
    } else if path.ends_with(".yml") || path.ends_with(".yaml") {
        Some("yaml")
    } else {
        None
    }
}
