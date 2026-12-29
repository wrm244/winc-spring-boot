#[path = "support/mod.rs"]
mod support;

use serde_json::json;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use support::*;

fn actuator_response(path: &str) -> TestResponse {
    match path {
        "/actuator/health" => TestResponse::json(json!({
          "status": "UP",
          "components": {
            "db": {"status": "UP", "details": {"database": "H2", "password": "db-secret"}}
          }
        })),
        "/actuator/info" => TestResponse::json(json!({"app": {"name": "demo"}})),
        "/actuator/beans" => TestResponse::json(json!({
          "contexts": {
            "application": {
              "beans": {
                "demoController": {
                  "type": "com.example.DemoController",
                  "scope": "singleton",
                  "dependencies": ["demoService"]
                },
                "demoService": {
                  "type": "com.example.DemoService",
                  "scope": "singleton",
                  "dependencies": []
                }
              }
            }
          }
        })),
        "/actuator/mappings" => TestResponse::json(json!({
          "contexts": {
            "application": {
              "mappings": {
                "dispatcherServlets": {
                  "dispatcherServlet": [{
                    "handler": "com.example.DemoController#hello",
                    "details": {
                      "requestMappingConditions": {"methods": ["GET"], "patterns": ["/hello"]},
                      "handlerMethod": {"className": "com.example.DemoController", "name": "hello"}
                    }
                  }]
                }
              }
            }
          }
        })),
        "/actuator/env" => TestResponse::json(json!({
          "activeProfiles": ["dev"],
          "propertySources": [{
            "name": "applicationConfig: [classpath:/application.properties]",
            "properties": {
              "server.port": {"value": 8080},
              "spring.datasource.password": {"value": "hunter2"},
              "spring.datasource.url": {"value": "jdbc:mysql://user:pass@localhost/db"}
            }
          }]
        })),
        "/actuator/configprops" => TestResponse::json(json!({
          "contexts": {
            "application": {
              "beans": {
                "demo-com.example.DemoProperties": {
                  "prefix": "demo",
                  "properties": {"enabled": {"value": true}}
                }
              }
            }
          }
        })),
        "/actuator/conditions" => TestResponse::json(json!({
          "contexts": {"application": {"positiveMatches": [{}], "negativeMatches": [{}, {}]}}
        })),
        "/actuator/loggers" => TestResponse::json(json!({
          "loggers": {
            "ROOT": {"configuredLevel": null, "effectiveLevel": "INFO"},
            "com.example": {"configuredLevel": "DEBUG", "effectiveLevel": "DEBUG"},
            "org.springframework": {"configuredLevel": null, "effectiveLevel": "INFO"}
          }
        })),
        "/actuator/scheduledtasks" => TestResponse::json(json!({
          "cron": [{"runnable": {"target": "com.example.Tasks#clean"}, "expression": "0 0 * * * *"}]
        })),
        "/actuator/caches" => TestResponse::json(json!({
          "cacheManagers": {
            "cacheManager": {"caches": {"users": {"target": "ConcurrentMapCache"}}}
          }
        })),
        _ => TestResponse::status(404),
    }
}

#[test]
fn runtime_page_fetches_filters_and_masks_actuator_data() {
    let seen_authorization: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let recorder = seen_authorization.clone();
    let server = TestServer::start(move |request| {
        if let Some(header) = request.headers.get("authorization") {
            *recorder.lock().unwrap() = Some(header.clone());
        }
        actuator_response(&request.path)
    });
    let port = server.address.port();
    let dir = tempfile::tempdir().unwrap();
    write_maven_project(
        dir.path(),
        &format!("server.port={port}\nspring.application.name=demo\n"),
    );

    let winc = MockWinc::spawn();
    winc.set_secret(Some("secret-token"));
    winc.initialize(dir.path(), json!({}));
    winc.wait_request("winc/watchFiles", Duration::from_secs(5));
    winc.page_opened("runtime", 2);
    let initial = winc.wait_render("runtime");
    let initial_text = node_text(&initial["params"]["nodes"]);
    assert!(
        initial_text.contains("No Actuator snapshot yet"),
        "{initial_text}"
    );
    assert!(
        initial_text.contains(&format!("http://127.0.0.1:{port}/actuator")),
        "{initial_text}"
    );

    winc.click("runtime", "rt-refresh");
    let ready = winc.wait_message(
        "runtime snapshot",
        |message| {
            message.get("method") == Some(&json!("winc/render"))
                && message.pointer("/params/page") == Some(&json!("runtime"))
                && node_text(&message["params"]["nodes"]).contains("Updated")
        },
        Duration::from_secs(8),
    );
    let nodes = &ready["params"]["nodes"];
    let text = node_text(nodes);
    assert!(text.contains("UP"), "{text}");
    assert!(text.contains("2 beans") || text.contains("Beans"), "{text}");
    assert_eq!(
        *seen_authorization.lock().unwrap(),
        Some("Bearer secret-token".to_owned())
    );

    // Beans tab.
    winc.change("runtime", "rt-tabs", json!(1));
    let beans_render = winc.wait_render("runtime");
    let beans_text = node_text(&beans_render["params"]["nodes"]);
    assert!(beans_text.contains("demoController"), "{beans_text}");
    assert!(
        beans_text.contains("com.example.DemoService"),
        "{beans_text}"
    );
    let table = find_node(&beans_render["params"]["nodes"], "rt-table").expect("beans table");
    assert_eq!(table["body"].as_array().unwrap().len(), 2);

    // Filtering updates only the table and its count.
    winc.input("runtime", "rt-filter", "Controller");
    let count_update = winc.wait_update("runtime", "rt-count");
    assert!(
        count_update["params"]["node"]["text"]
            .as_str()
            .unwrap()
            .contains("showing 1 of 2"),
        "{count_update}"
    );
    let table_update = winc.wait_update("runtime", "rt-table");
    let rows = table_update["params"]["node"]["body"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0][0], json!("demoController"));
    winc.input("runtime", "rt-filter", "");

    // Mappings tab.
    winc.change("runtime", "rt-tabs", json!(2));
    let mappings_render = winc.wait_render("runtime");
    let mappings_text = node_text(&mappings_render["params"]["nodes"]);
    assert!(mappings_text.contains("/hello"), "{mappings_text}");
    assert!(mappings_text.contains("GET"), "{mappings_text}");
    assert!(
        mappings_text.contains("DemoController#hello"),
        "{mappings_text}"
    );

    // Configuration tab masks secrets.
    winc.change("runtime", "rt-tabs", json!(3));
    let config_render = winc.wait_render("runtime");
    let config_text = node_text(&config_render["params"]["nodes"]);
    assert!(
        config_text.contains("Active profiles: dev"),
        "{config_text}"
    );
    assert!(
        config_text.contains("spring.datasource.password"),
        "{config_text}"
    );
    assert!(config_text.contains("******"), "{config_text}");
    assert!(config_text.contains("******@localhost"), "{config_text}");
    assert!(
        !config_text.contains("hunter2"),
        "password leaked: {config_text}"
    );
    assert!(
        !config_text.contains("user:pass@"),
        "URL credentials leaked: {config_text}"
    );

    // Health tab masks sensitive details.
    winc.change("runtime", "rt-tabs", json!(4));
    let health_render = winc.wait_render("runtime");
    let health_text = node_text(&health_render["params"]["nodes"]);
    assert!(health_text.contains("db"), "{health_text}");
    assert!(health_text.contains("******"), "{health_text}");
    assert!(
        !health_text.contains("db-secret"),
        "detail leaked: {health_text}"
    );

    // Loggers tab shows ROOT and configured loggers by default.
    winc.change("runtime", "rt-tabs", json!(5));
    let logger_render = winc.wait_render("runtime");
    let logger_text = node_text(&logger_render["params"]["nodes"]);
    assert!(logger_text.contains("ROOT"), "{logger_text}");
    assert!(logger_text.contains("com.example"), "{logger_text}");
    assert!(
        !logger_text.contains("org.springframework"),
        "{logger_text}"
    );

    // Overview reports scheduled tasks, caches and counts.
    winc.change("runtime", "rt-tabs", json!(0));
    let overview = winc.wait_render("runtime");
    let overview_text = node_text(&overview["params"]["nodes"]);
    assert!(
        overview_text.contains("com.example.Tasks#clean"),
        "{overview_text}"
    );
    assert!(
        overview_text.contains("ConcurrentMapCache"),
        "{overview_text}"
    );
    assert!(overview_text.contains("demo (1)"), "{overview_text}");
}

#[test]
fn runtime_page_reports_invalid_and_unreachable_urls() {
    let dir = tempfile::tempdir().unwrap();
    write_maven_project(dir.path(), "server.port=19090\n");
    let winc = MockWinc::spawn();
    winc.initialize(dir.path(), json!({}));
    winc.wait_request("winc/watchFiles", Duration::from_secs(5));
    winc.page_opened("runtime", 2);
    winc.wait_render("runtime");

    winc.input("runtime", "rt-url", "ftp://example.test/actuator");
    winc.click("runtime", "rt-refresh");
    let invalid = winc.wait_message(
        "invalid URL status",
        |message| {
            message.get("method") == Some(&json!("winc/render"))
                && message.pointer("/params/page") == Some(&json!("runtime"))
                && node_text(&message["params"]["nodes"]).contains("No Actuator URL is known")
        },
        Duration::from_secs(5),
    );
    assert!(!invalid["params"]["nodes"].is_null());

    winc.input("runtime", "rt-url", "http://127.0.0.1:1/actuator");
    winc.click("runtime", "rt-refresh");
    let unreachable = winc.wait_message(
        "unreachable status",
        |message| {
            message.get("method") == Some(&json!("winc/render"))
                && message.pointer("/params/page") == Some(&json!("runtime"))
                && node_text(&message["params"]["nodes"]).contains("Could not reach Actuator")
        },
        Duration::from_secs(8),
    );
    assert!(!unreachable["params"]["nodes"].is_null());
}
