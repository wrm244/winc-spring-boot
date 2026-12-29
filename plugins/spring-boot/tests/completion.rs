#[path = "support/mod.rs"]
mod support;

use serde_json::{Value, json};
use std::time::Duration;
use support::*;

fn labels(result: &Value) -> Vec<String> {
    result["items"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item["label"].as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn completes_properties_and_yaml_from_followed_documents() {
    let dir = tempfile::tempdir().unwrap();
    write_file(
        &dir.path()
            .join("src/main/resources/META-INF/additional-spring-configuration-metadata.json"),
        r#"{
      "properties": [{
        "name": "app.feature.enabled",
        "type": "java.lang.Boolean",
        "defaultValue": true,
        "description": "Custom feature switch"
      }],
      "hints": [{"name": "app.feature.mode", "values": [{"value": "fast"}, {"value": "safe"}]}]
    }"#,
    );
    write_file(
        &dir.path().join("src/main/resources/application.properties"),
        "server.po\n",
    );
    let winc = MockWinc::spawn();
    winc.initialize(dir.path(), json!({}));
    winc.wait_request("winc/watchFiles", Duration::from_secs(5));

    let properties_text = "server.po";
    winc.notify(
        "winc/documentOpened",
        json!({
          "document": 1,
          "revision": 1,
          "name": "application.properties",
          "path": dir.path().join("src/main/resources/application.properties").to_string_lossy(),
          "language": "properties",
          "text": properties_text
        }),
    );
    let result = winc.completion(
    101,
    json!({"document": 1, "revision": 1, "position": {"line": 1, "column": 10}, "trigger": "invoked"}),
  );
    assert_eq!(labels(&result), vec!["server.port"]);
    let item = &result["items"][0];
    assert_eq!(item["insertText"], "server.port");
    assert_eq!(item["kind"], 10);
    assert_eq!(item["range"]["start"], json!({"line": 1, "column": 1}));
    assert_eq!(item["range"]["end"], json!({"line": 1, "column": 10}));
    assert!(item["detail"].as_str().unwrap().contains("Integer"));
    assert!(
        item["documentation"]
            .as_str()
            .unwrap()
            .contains("Server HTTP port")
    );
    assert_eq!(result["isIncomplete"], json!(false));

    // Incremental change: replace the value of show-sql, then complete a boolean.
    winc.notify(
        "winc/documentChanged",
        json!({"document": 1, "revision": 2, "text": "spring.jpa.show-sql=t"}),
    );
    let values = winc.completion(
    102,
    json!({"document": 1, "revision": 2, "position": {"line": 1, "column": 22}, "trigger": "invoked"}),
  );
    assert_eq!(labels(&values), vec!["true"]);
    assert_eq!(
        values["items"][0]["range"]["start"],
        json!({"line": 1, "column": 21})
    );
    assert_eq!(
        values["items"][0]["range"]["end"],
        json!({"line": 1, "column": 22})
    );

    winc.notify(
        "winc/documentChanged",
        json!({
          "document": 1,
          "revision": 3,
          "baseRevision": 2,
          "changes": [{
            "start": {"line": 1, "column": 21},
            "end": {"line": 1, "column": 22},
            "text": "fa"
          }]
        }),
    );
    let incremental = winc.completion(
    103,
    json!({"document": 1, "revision": 3, "position": {"line": 1, "column": 24}, "trigger": "invoked"}),
  );
    assert_eq!(labels(&incremental), vec!["false"]);

    // Project metadata overrides extend completion.
    winc.notify(
        "winc/documentChanged",
        json!({"document": 1, "revision": 4, "text": "app.feature."}),
    );
    let custom = winc.completion(
    104,
    json!({"document": 1, "revision": 4, "position": {"line": 1, "column": 13}, "trigger": "."}),
  );
    let names = labels(&custom);
    assert!(
        names.contains(&"app.feature.enabled".to_owned()),
        "{names:?}"
    );
    let feature = custom["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["label"] == "app.feature.enabled")
        .unwrap();
    assert!(
        feature["documentation"]
            .as_str()
            .unwrap()
            .contains("Custom feature switch")
    );
    assert!(feature["detail"].as_str().unwrap().contains("Boolean"));

    // A broad prefix returns a bounded list marked incomplete.
    winc.notify(
        "winc/documentChanged",
        json!({"document": 1, "revision": 5, "text": "spring."}),
    );
    let broad = winc.completion(
        105,
        json!({"document": 1, "revision": 5, "position": {"line": 1, "column": 8}, "trigger": "."}),
    );
    assert_eq!(broad["items"].as_array().unwrap().len(), 300);
    assert_eq!(broad["isIncomplete"], json!(true));

    // YAML key path and nested value completion.
    winc.notify(
        "winc/documentOpened",
        json!({
          "document": 2,
          "revision": 1,
          "name": "application.yml",
          "path": dir.path().join("src/main/resources/application.yml").to_string_lossy(),
          "language": "yaml",
          "text": "server:\n  po"
        }),
    );
    let yaml = winc.completion(
    106,
    json!({"document": 2, "revision": 1, "position": {"line": 2, "column": 5}, "trigger": "invoked"}),
  );
    assert_eq!(labels(&yaml), vec!["port"]);
    assert_eq!(yaml["items"][0]["insertText"], "port: ");
    assert_eq!(
        yaml["items"][0]["range"]["start"],
        json!({"line": 2, "column": 3})
    );

    winc.notify(
        "winc/documentChanged",
        json!({"document": 2, "revision": 2, "text": "logging:\n  level:\n    root: de"}),
    );
    let value = winc.completion(
    107,
    json!({"document": 2, "revision": 2, "position": {"line": 3, "column": 13}, "trigger": "invoked"}),
  );
    assert_eq!(labels(&value), vec!["debug"]);
    assert_eq!(
        value["items"][0]["range"]["start"],
        json!({"line": 3, "column": 11})
    );

    // Closed documents produce an empty completion list, not an error.
    winc.notify("winc/documentClosed", json!({"document": 2}));
    let closed = winc.completion(
    108,
    json!({"document": 2, "revision": 2, "position": {"line": 1, "column": 1}, "trigger": "invoked"}),
  );
    assert!(labels(&closed).is_empty());
}
