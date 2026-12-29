#[path = "support/mod.rs"]
mod support;

use serde_json::{Value, json};
use std::time::Duration;
use support::*;

#[test]
fn dashboard_runs_tracks_profiles_and_stops_application() {
    let dir = tempfile::tempdir().unwrap();
    write_maven_project(
        dir.path(),
        "server.port=18080\nserver.servlet.context-path=/api\n",
    );
    write_file(
        &dir.path()
            .join("src/main/resources/application-dev.properties"),
        "server.port=18090\n",
    );
    write_file(
        &dir.path().join("src/main/resources/application-local.yml"),
        "demo:\n  enabled: true\n",
    );
    let winc = MockWinc::spawn();
    winc.initialize(dir.path(), json!({}));
    let watch = winc.wait_request("winc/watchFiles", Duration::from_secs(5));
    let patterns: Vec<&str> = watch["patterns"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(patterns.contains(&"pom.xml"));
    assert!(patterns.contains(&"application*.properties"));
    assert!(winc.watch_patterns().contains(&"pom.xml".to_owned()));

    winc.page_opened("dashboard", 1);
    let render = winc.wait_render("dashboard");
    let nodes = &render["params"]["nodes"];
    let text = node_text(nodes);
    assert!(text.contains("demo"), "{text}");
    assert!(
        text.contains("mvn -B -ntp spring-boot:run"),
        "command preview missing: {text}"
    );
    let tree = find_node(nodes, "apps").expect("apps tree");
    assert_eq!(tree["selected"], json!("."));
    let profiles = find_node(nodes, "profiles").expect("profiles select");
    assert_eq!(profiles["kind"], json!("multi"));
    assert_eq!(profiles["options"], json!(["dev", "local"]));
    let run = find_node(nodes, "run").expect("run button");
    assert_eq!(run["disabled"], json!(false));
    let stop = find_node(nodes, "stop").expect("stop button");
    assert_eq!(stop["disabled"], json!(true));

    winc.set_default_terminal_output(
    "2026-01-01 INFO Starting DemoApplication\nTomcat started on port 18080 (http) with context path '/api'\nStarted DemoApplication in 2.345 seconds\n",
  );
    winc.click("dashboard", "run");
    let open = winc.wait_request("winc/openTerminal", Duration::from_secs(5));
    let argv: Vec<&str> = open["argv"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(argv.contains(&"spring-boot:run"), "{argv:?}");
    assert!(argv.contains(&"-B") && argv.contains(&"-ntp"));
    assert_eq!(open["cwd"]["path"], json!(dir.path().to_string_lossy()));
    assert_eq!(open["title"], json!("Spring Boot: demo"));
    assert_eq!(open["show"], json!(true));
    assert_eq!(open["save"], json!("all"));

    let status_update = winc.wait_message(
        "running status update",
        |message| {
            message.get("method") == Some(&json!("winc/update"))
                && message.pointer("/params/id") == Some(&json!("status-line"))
                && message
                    .pointer("/params/node/text")
                    .and_then(Value::as_str)
                    .is_some_and(|text| text.contains("Running on http://localhost:18080/api"))
        },
        Duration::from_secs(6),
    );
    assert_eq!(status_update["params"]["page"], json!("dashboard"));
    let row_update = winc.wait_update("dashboard", "actions-row1");
    let stop_button = find_node(&row_update["params"]["node"], "stop").unwrap();
    assert_eq!(stop_button["disabled"], json!(false));
    let log_update = winc.wait_update("dashboard", "log-tail");
    let log_text = log_update["params"]["node"]["text"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    assert!(log_text.contains("Started DemoApplication"), "{log_text}");

    winc.click("dashboard", "stop");
    let kill = winc.wait_request("winc/killTerminal", Duration::from_secs(5));
    assert_eq!(kill["id"], json!(1));
    let stopped = winc.wait_message(
        "stopped render",
        |message| {
            message.get("method") == Some(&json!("winc/render"))
                && message.pointer("/params/page") == Some(&json!("dashboard"))
                && node_text(&message["params"]["nodes"]).contains("Stopped")
        },
        Duration::from_secs(5),
    );
    assert!(!stopped["params"]["nodes"].is_null());

    // Profiles and arguments typed on the dashboard feed the preview and the next run.
    winc.change("dashboard", "profiles", json!([0]));
    winc.input("dashboard", "extra-profiles", "local");
    winc.input("dashboard", "args", "--server.port=18095");
    let preview = winc.wait_message(
        "preview with profiles and arguments",
        |message| {
            message.get("method") == Some(&json!("winc/update"))
                && message.pointer("/params/id") == Some(&json!("cmd-preview"))
                && message
                    .pointer("/params/node/text")
                    .and_then(Value::as_str)
                    .is_some_and(|text| {
                        text.contains("-Dspring-boot.run.profiles=dev,local")
                            && text.contains("-Dspring-boot.run.arguments=--server.port=18095")
                    })
        },
        Duration::from_secs(5),
    );
    assert!(node_text(&preview["params"]["node"]).contains("profiles=dev,local"));

    winc.action(
        "run",
        json!({"path": dir.path().to_string_lossy(), "target": "folder"}),
    );
    let second_open = winc.wait_request("winc/openTerminal", Duration::from_secs(5));
    let second_argv: Vec<&str> = second_open["argv"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(
        second_argv.contains(&"-Dspring-boot.run.profiles=dev,local"),
        "{second_argv:?}"
    );
    assert!(
        second_argv.contains(&"-Dspring-boot.run.arguments=--server.port=18095"),
        "{second_argv:?}"
    );
    winc.action(
        "stop",
        json!({"path": dir.path().to_string_lossy(), "target": "folder"}),
    );
    let second_kill = winc.wait_request("winc/killTerminal", Duration::from_secs(5));
    assert_eq!(second_kill["id"], json!(2));

    // Invalid arguments are reported in the preview and never reach a terminal.
    winc.input("dashboard", "args", "not-an-argument");
    let invalid = winc.wait_message(
        "invalid argument preview",
        |message| {
            message.get("method") == Some(&json!("winc/update"))
                && message.pointer("/params/id") == Some(&json!("cmd-preview"))
                && message
                    .pointer("/params/node/text")
                    .and_then(Value::as_str)
                    .is_some_and(|text| text.contains("must start with --"))
        },
        Duration::from_secs(5),
    );
    assert!(
        invalid["params"]["node"]["text"]
            .as_str()
            .unwrap()
            .contains("not-an-argument")
    );
}

#[test]
fn dashboard_handles_empty_workspace_and_scan() {
    let dir = tempfile::tempdir().unwrap();
    let winc = MockWinc::spawn();
    winc.initialize(dir.path(), json!({}));
    winc.wait_request("winc/watchFiles", Duration::from_secs(5));
    winc.page_opened("dashboard", 1);
    let render = winc.wait_render("dashboard");
    let text = node_text(&render["params"]["nodes"]);
    assert!(text.contains("No Spring Boot projects found"), "{text}");
    // Create a project while the workspace is open, then rescan through the button.
    write_maven_project(dir.path(), "server.port=18100\n");
    winc.click("dashboard", "scan");
    let scanned = winc.wait_render("dashboard");
    let text = node_text(&scanned["params"]["nodes"]);
    assert!(text.contains("demo"), "{text}");
    assert!(text.contains("1 applications"), "{text}");
}
