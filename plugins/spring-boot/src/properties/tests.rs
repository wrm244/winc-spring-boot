use super::*;
use serde_json::json;

fn sample_catalog() -> Catalog {
    Catalog::parse(
        "# sample\n\
         server.port\tInteger\t8080\t\tServer HTTP port.\n\
         spring.application.name\tString\t\t\tApplication name.\n\
         spring.datasource.url\tString\t\t\tJDBC URL.\n\
         spring.datasource.username\tString\t\t\tDatabase user.\n\
         spring.datasource.password\tString\t\t\tDatabase password.\n\
         spring.datasource.hikari.maximum-pool-size\tInteger\t10\t\tMaximum pool size.\n\
         spring.jpa.show-sql\tBoolean\tfalse\t\tShow SQL.\n\
         spring.jpa.hibernate.ddl-auto\tString\t\t\tSchema generation.\n\
         logging.level.root\tString\tINFO\t\tRoot logger level.\n\
         logging.file\tString\t\te:logging.file.name\tOld log file.\n\
         @spring.jpa.hibernate.ddl-auto\tnone\tvalidate\tupdate\tcreate\tcreate-drop\n",
    )
}

fn labels(completion: &Completion) -> Vec<String> {
    completion
        .items
        .iter()
        .filter_map(|item| item["label"].as_str().map(str::to_owned))
        .collect()
}

#[test]
fn parses_catalog_hints_and_project_overrides() {
    let base = sample_catalog();
    assert_eq!(base.get("server.port").unwrap().default, "8080");
    assert!(!base.get("server.port").unwrap().is_boolean());
    assert_eq!(
        base.hints_for("spring.jpa.hibernate.ddl-auto").unwrap(),
        &["none", "validate", "update", "create", "create-drop"]
    );
    let deprecated = base.get("logging.file").unwrap();
    let info = deprecated.deprecation().unwrap();
    assert!(info.error);
    assert_eq!(info.replacement, "logging.file.name");
    assert!(deprecated.documentation().contains("logging.file.name"));

    let mut overlay = ProjectMetadata::default();
    overlay.merge_json(&json!({
        "properties": [{
            "name": "app.custom.enabled",
            "type": "java.lang.Boolean",
            "defaultValue": true,
            "description": "Custom switch"
        }, {
            "name": "server.port",
            "type": "java.lang.Integer",
            "description": "Overridden port"
        }],
        "hints": [{"name": "app.custom.enabled", "values": [{"value": "on"}, {"value": "off"}]}]
    }));
    let view = CatalogView::new(&base, &overlay);
    assert_eq!(view.get("app.custom.enabled").unwrap().ty, "Boolean");
    assert_eq!(
        view.get("server.port").unwrap().description,
        "Overridden port"
    );
    let (matches, _) = view.matching("app.custom", 10);
    assert_eq!(matches.len(), 1);
}

#[test]
fn completes_properties_keys_and_deprecation_docs() {
    let base = sample_catalog();
    let overlay = ProjectMetadata::default();
    let text = "server.po";
    let completion = complete(&base, &overlay, "properties", text, 1, 10);
    assert_eq!(labels(&completion), vec!["server.port"]);
    let item = &completion.items[0];
    assert_eq!(item["insertText"], "server.port");
    assert_eq!(item["kind"], 10);
    assert_eq!(item["range"]["start"], json!({"line": 1, "column": 1}));
    assert_eq!(item["range"]["end"], json!({"line": 1, "column": 10}));
    assert!(item["detail"].as_str().unwrap().contains("Integer"));

    let deprecated = complete(&base, &overlay, "properties", "logging.fi", 1, 11);
    assert_eq!(labels(&deprecated), vec!["logging.file"]);
    assert!(
        deprecated.items[0]["documentation"]
            .as_str()
            .unwrap()
            .contains("Deprecated")
    );

    let empty = complete(&base, &overlay, "properties", "", 1, 1);
    assert!(labels(&empty).contains(&"server.port".to_owned()));

    let comment = complete(&base, &overlay, "properties", "# server.p", 1, 11);
    assert!(comment.items.is_empty());
}

#[test]
fn completes_properties_values_from_hints_and_booleans() {
    let base = sample_catalog();
    let overlay = ProjectMetadata::default();
    let text = "spring.jpa.show-sql=t";
    let completion = complete(&base, &overlay, "properties", text, 1, 22);
    assert_eq!(labels(&completion), vec!["true"]);
    assert_eq!(
        completion.items[0]["range"]["start"],
        json!({"line": 1, "column": 21})
    );
    assert_eq!(
        completion.items[0]["range"]["end"],
        json!({"line": 1, "column": 22})
    );

    let text = "spring.jpa.hibernate.ddl-auto=";
    let completion = complete(
        &base,
        &overlay,
        "properties",
        text,
        1,
        text.chars().count() + 1,
    );
    assert_eq!(
        labels(&completion),
        vec!["none", "validate", "update", "create", "create-drop"]
    );

    let overlay = ProjectMetadata::default();
    let text = "logging.level.root=de";
    let completion = complete(&base, &overlay, "properties", text, 1, 23);
    assert_eq!(labels(&completion), vec!["debug"]);
}

#[test]
fn completes_yaml_nested_flat_and_value_positions() {
    let base = sample_catalog();
    let overlay = ProjectMetadata::default();

    let text = "spring:\n  datasource:\n    ";
    let completion = complete(&base, &overlay, "yaml", text, 3, 5);
    let names = labels(&completion);
    assert!(names.contains(&"url".to_owned()));
    assert!(names.contains(&"username".to_owned()));
    let url = completion
        .items
        .iter()
        .find(|item| item["label"] == "url")
        .unwrap();
    assert_eq!(url["insertText"], "url: ");
    assert_eq!(url["range"]["start"], json!({"line": 3, "column": 5}));

    let text = "server:\n  po";
    let completion = complete(&base, &overlay, "yaml", text, 2, 5);
    assert_eq!(labels(&completion), vec!["port"]);
    assert_eq!(completion.items[0]["insertText"], "port: ");
    assert_eq!(
        completion.items[0]["range"]["start"],
        json!({"line": 2, "column": 3})
    );
    assert_eq!(
        completion.items[0]["range"]["end"],
        json!({"line": 2, "column": 5})
    );

    let text = "spring.dataso";
    let completion = complete(&base, &overlay, "yaml", text, 1, 14);
    assert_eq!(labels(&completion), vec!["datasource"]);
    assert_eq!(completion.items[0]["insertText"], "datasource:");
    assert_eq!(
        completion.items[0]["range"]["start"],
        json!({"line": 1, "column": 8})
    );

    let text = "logging:\n  level:\n    root: de";
    let completion = complete(&base, &overlay, "yaml", text, 3, 13);
    assert_eq!(labels(&completion), vec!["debug"]);
    assert_eq!(
        completion.items[0]["range"]["start"],
        json!({"line": 3, "column": 11})
    );
    assert_eq!(
        completion.items[0]["range"]["end"],
        json!({"line": 3, "column": 13})
    );

    let existing = "server:\n  po: 8080";
    let completion = complete(&base, &overlay, "yaml", existing, 2, 5);
    assert_eq!(completion.items[0]["insertText"], "port");
}

#[test]
fn bundled_catalog_has_spring_boot_properties() {
    let base = super::catalog();
    let port = base.get("server.port").expect("bundled server.port");
    assert!(port.detail().contains("default 8080"));
    assert!(base.get("spring.datasource.url").is_some());
    let overlay = ProjectMetadata::default();
    let (matches, more) = CatalogView::new(base, &overlay).matching("spring.", 300);
    assert_eq!(matches.len(), 300);
    assert!(more);
}
