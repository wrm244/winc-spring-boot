#[path = "support/mod.rs"]
mod support;

use serde_json::{Value, json};
use std::time::Duration;
use support::*;

fn click_open_config_tab(winc: &MockWinc, dashboard_button: &str, tab: u64) -> Value {
    winc.click("dashboard", dashboard_button);
    let open = winc.wait_message(
        "winc/openFile for .springrun descriptor",
        |message| {
            message.get("method") == Some(&json!("winc/openFile"))
                && message
                    .pointer("/params/path")
                    .and_then(Value::as_str)
                    .is_some_and(|path| path.ends_with(".springrun"))
        },
        Duration::from_secs(5),
    );
    assert!(!open.is_null(), "expected plugin to call winc/openFile");
    // Omitting `view` (no "text") lets Winc open the file in our plugin page instead of a text editor.
    assert!(open.pointer("/params/view").is_none());
    let path = open["params"]["path"].as_str().unwrap().to_owned();
    assert!(
        std::path::Path::new(&path).is_file(),
        "descriptor file must exist"
    );
    winc.notify(
        "winc/pageOpened",
        json!({"page": "runconfig", "tab": tab, "path": path}),
    );
    winc.wait_message(
        "runconfig form rendered in the new tab",
        |message| {
            message.get("method") == Some(&json!("winc/render"))
                && message.pointer("/params/page") == Some(&json!("runconfig"))
                && message.pointer("/params/tab") == Some(&json!(tab))
                && message
                    .pointer("/params/nodes")
                    .is_some_and(|nodes| find_node(nodes, "cfg-name").is_some())
        },
        Duration::from_secs(5),
    )
}

#[test]
fn services_page_runs_tracks_profiles_and_stops_application() {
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
    winc.wait_request("winc/watchFiles", Duration::from_secs(5));

    winc.page_opened("dashboard", 1);
    let render = winc.wait_render("dashboard");
    let nodes = &render["params"]["nodes"];
    assert!(node_text(nodes).contains("demo"));
    assert!(find_node(nodes, "services-tree").is_some());
    assert!(find_node(nodes, "svc-detail").is_none());
    assert!(find_node(nodes, "svc-customize").is_none());
    assert_eq!(
        find_node(nodes, "svc-edit").unwrap()["disabled"],
        json!(false)
    );

    winc.set_default_terminal_output(
        "2026-01-01 INFO Starting DemoApplication\nTomcat started on port 18080 (http) with context path '/api'\nStarted DemoApplication in 2.345 seconds\n",
    );
    winc.click("dashboard", "svc-run");
    let open = winc.wait_request("winc/openTerminal", Duration::from_secs(5));
    assert_eq!(open["cwd"]["path"], json!(dir.path().to_string_lossy()));

    winc.wait_message(
        "running status update",
        |message| {
            message.get("method") == Some(&json!("winc/update"))
                && message.pointer("/params/id") == Some(&json!("svc-status"))
                && message
                    .pointer("/params/node/text")
                    .and_then(Value::as_str)
                    .is_some_and(|text| text.contains("Running on http://localhost:18080/api"))
        },
        Duration::from_secs(6),
    );

    winc.click("dashboard", "svc-stop");
    winc.wait_request("winc/killTerminal", Duration::from_secs(5));
    winc.wait_message(
        "stopped status update",
        |message| {
            message.get("method") == Some(&json!("winc/update"))
                && message.pointer("/params/id") == Some(&json!("svc-status"))
                && message
                    .pointer("/params/node/text")
                    .and_then(Value::as_str)
                    .is_some_and(|text| text.contains("Stopped") || text.contains("Stopped ("))
        },
        Duration::from_secs(5),
    );

    // Open IDEA-style configuration page in its own editor tab.
    let form = click_open_config_tab(&winc, "svc-edit", 7);
    let form_nodes = &form["params"]["nodes"];
    for id in [
        "cfg-name",
        "cfg-share",
        "cfg-target",
        "cfg-main-class",
        "cfg-vm",
        "cfg-args",
        "cfg-profiles",
        "cfg-on-update",
        "cfg-on-defocus",
        "cfg-jre",
        "cfg-cancel",
        "cfg-apply",
        "cfg-ok",
        "cfg-run",
        "cfg-side-list",
    ] {
        assert!(
            find_node(form_nodes, id).is_some(),
            "missing IDEA form node {id}"
        );
    }
    assert_eq!(
        find_node(form_nodes, "cfg-vm").unwrap()["multiline"],
        json!(true)
    );
    assert_eq!(
        find_node(form_nodes, "cfg-side-list").unwrap()["kind"],
        json!("list")
    );

    // Draft edits update preview immediately but are discarded on Cancel.
    winc.input_on("runconfig", 7, "cfg-profiles", "dev,local");
    winc.input_on("runconfig", 7, "cfg-vm", "-Xms256m -Xmx1g -Ddemo.flag=true");
    winc.input_on("runconfig", 7, "cfg-args", "--server.port=18095");
    winc.wait_message(
        "live preview reflects draft vm options and profiles",
        |message| {
            message.get("method") == Some(&json!("winc/update"))
                && message.pointer("/params/page") == Some(&json!("runconfig"))
                && message.pointer("/params/tab") == Some(&json!(7))
                && message.pointer("/params/id") == Some(&json!("cfg-preview"))
                && message
                    .pointer("/params/node/text")
                    .and_then(Value::as_str)
                    .is_some_and(|text| {
                        text.contains(
                            "-Dspring-boot.run.jvmArguments=-Xms256m -Xmx1g -Ddemo.flag=true",
                        ) && text.contains("-Dspring-boot.run.arguments=--server.port=18095")
                            && text.contains("-Dspring-boot.run.profiles=dev,local")
                    })
        },
        Duration::from_secs(5),
    );

    winc.click_on("runconfig", 7, "cfg-cancel");
    winc.wait_message(
        "cancel restores saved options into form",
        |message| {
            message.get("method") == Some(&json!("winc/render"))
                && message.pointer("/params/tab") == Some(&json!(7))
                && message.pointer("/params/nodes").is_some_and(|nodes| {
                    find_node(nodes, "cfg-args").is_some_and(|n| n["value"] == json!(""))
                        && find_node(nodes, "cfg-vm").is_some_and(|n| n["value"] == json!(""))
                })
        },
        Duration::from_secs(5),
    );

    // Apply edits with OK (确定) and run via double-click from the Services list.
    winc.input_on("runconfig", 7, "cfg-profiles", "dev,local");
    winc.input_on("runconfig", 7, "cfg-vm", "-Xms256m -Xmx1g -Ddemo.flag=true");
    winc.input_on("runconfig", 7, "cfg-args", "--server.port=18095");
    winc.click_on("runconfig", 7, "cfg-ok");
    winc.wait_message(
        "OK commits draft back to configuration form",
        |message| {
            message.get("method") == Some(&json!("winc/render"))
                && message.pointer("/params/tab") == Some(&json!(7))
                && message.pointer("/params/nodes").is_some_and(|nodes| {
                    find_node(nodes, "cfg-args")
                        .is_some_and(|n| n["value"] == json!("--server.port=18095"))
                })
        },
        Duration::from_secs(5),
    );

    winc.click_item("dashboard", "services-tree", "default:.");
    winc.click_item("dashboard", "services-tree", "default:.");
    let second_open = winc.wait_request("winc/openTerminal", Duration::from_secs(5));
    let second_argv: Vec<String> = second_open["argv"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    assert!(
        second_argv.contains(&"-Dspring-boot.run.profiles=dev,local".to_owned()),
        "{second_argv:?}"
    );
    assert!(
        second_argv.contains(&"-Dspring-boot.run.arguments=--server.port=18095".to_owned()),
        "{second_argv:?}"
    );
    assert!(
        second_argv
            .iter()
            .any(|a| a.contains("-Dspring-boot.run.jvmArguments=-Xms256m -Xmx1g -Ddemo.flag=true")),
        "{second_argv:?}"
    );

    assert!(
        !winc
            .requests()
            .iter()
            .any(|(method, _)| method == "winc/showPage"),
        "plugin must never call unsupported winc/showPage"
    );
}

#[test]
fn custom_configurations_are_added_reset_and_removed() {
    let dir = tempfile::tempdir().unwrap();
    write_maven_project(dir.path(), "server.port=18081\n");
    let winc = MockWinc::spawn();
    winc.initialize(dir.path(), json!({}));
    winc.wait_request("winc/watchFiles", Duration::from_secs(5));
    winc.page_opened("dashboard", 1);
    winc.wait_render("dashboard");

    // Clicking Add on the Services list adds an entry directly into the current list (no new tab).
    winc.click("dashboard", "add-config");
    winc.wait_message(
        "custom config added directly into services tree",
        |message| {
            message.get("method") == Some(&json!("winc/render"))
                && message.pointer("/params/page") == Some(&json!("dashboard"))
                && message
                    .pointer("/params/nodes")
                    .and_then(|n| find_node(n, "services-tree"))
                    .is_some_and(|tree| {
                        tree["items"]
                            .as_array()
                            .is_some_and(|items| items.len() == 2)
                            && tree["selected"] != json!("default:.")
                    })
        },
        Duration::from_secs(5),
    );
    assert!(
        !winc
            .messages_snapshot()
            .iter()
            .any(|m| m.get("method") == Some(&json!("winc/openFile"))),
        "adding on the Services list must not open a new page"
    );

    // Open the configuration page, then press 新建 (cfg-add) inside it: adds to the
    // left list on the same page without spawning a new tab.
    let _ = click_open_config_tab(&winc, "svc-edit", 9);
    let open_calls_before = winc
        .messages_snapshot()
        .iter()
        .filter(|m| m.get("method") == Some(&json!("winc/openFile")))
        .count();
    winc.click_on("runconfig", 9, "cfg-add");
    let added = winc.wait_message(
        "new custom config added to left list in the same page",
        |message| {
            message.get("method") == Some(&json!("winc/render"))
                && message.pointer("/params/page") == Some(&json!("runconfig"))
                && message.pointer("/params/tab") == Some(&json!(9))
                && message.pointer("/params/nodes").is_some_and(|nodes| {
                    find_node(nodes, "cfg-name")
                        .is_some_and(|n| n["value"] == json!("demo (Custom) 2"))
                        && find_node(nodes, "cfg-side-list").is_some_and(|list| {
                            list["options"]
                                .as_array()
                                .is_some_and(|opts| opts.len() == 3)
                                && list["value"] == json!(2)
                        })
                })
        },
        Duration::from_secs(5),
    );
    assert!(!added.is_null());
    let open_calls_after = winc
        .messages_snapshot()
        .iter()
        .filter(|m| m.get("method") == Some(&json!("winc/openFile")))
        .count();
    assert_eq!(
        open_calls_after, open_calls_before,
        "clicking New inside configuration page must not open a new page"
    );
    assert_eq!(
        find_node(&added["params"]["nodes"], "cfg-delete").unwrap()["disabled"],
        json!(false)
    );

    winc.input_on("runconfig", 9, "cfg-name", "Renamed");
    winc.input_on("runconfig", 9, "cfg-args", "--server.port=18082");
    winc.click_on("runconfig", 9, "cfg-apply");
    winc.wait_message(
        "custom config applied",
        |message| {
            message.get("method") == Some(&json!("winc/render"))
                && message.pointer("/params/tab") == Some(&json!(9))
                && message.pointer("/params/nodes").is_some_and(|nodes| {
                    find_node(nodes, "cfg-name").is_some_and(|n| n["value"] == json!("Renamed"))
                        && find_node(nodes, "cfg-args")
                            .is_some_and(|n| n["value"] == json!("--server.port=18082"))
                })
        },
        Duration::from_secs(5),
    );

    winc.click_on("runconfig", 9, "cfg-reset");
    winc.wait_message(
        "custom config reset clears draft options",
        |message| {
            message.get("method") == Some(&json!("winc/render"))
                && message.pointer("/params/tab") == Some(&json!(9))
                && message.pointer("/params/nodes").is_some_and(|nodes| {
                    find_node(nodes, "cfg-args").is_some_and(|n| n["value"] == json!(""))
                })
        },
        Duration::from_secs(5),
    );

    // Deleting the custom configuration falls back to the default configuration in the tab.
    winc.click_on("runconfig", 9, "cfg-delete");
    winc.wait_message(
        "default config shown after deleting custom",
        |message| {
            message.get("method") == Some(&json!("winc/render"))
                && message.pointer("/params/tab") == Some(&json!(9))
                && message.pointer("/params/nodes").is_some_and(|nodes| {
                    find_node(nodes, "cfg-delete").is_some_and(|n| n["disabled"] == json!(true))
                        && find_node(nodes, "cfg-name").is_some_and(|n| n["value"] == json!("demo"))
                })
        },
        Duration::from_secs(5),
    );
}

#[test]
fn saved_configurations_survive_plugin_restart() {
    let dir = tempfile::tempdir().unwrap();
    write_maven_project(dir.path(), "server.port=18083\n");

    {
        let winc = MockWinc::spawn();
        winc.initialize(dir.path(), json!({}));
        winc.wait_request("winc/watchFiles", Duration::from_secs(5));
        winc.page_opened("dashboard", 1);
        winc.wait_render("dashboard");

        click_open_config_tab(&winc, "svc-edit", 11);
        winc.input_on("runconfig", 11, "cfg-profiles", "dev,staging");
        winc.input_on("runconfig", 11, "cfg-vm", "-Xmx768m -Dpersisted=yes");
        winc.input_on("runconfig", 11, "cfg-args", "--server.port=18099");
        winc.click_on("runconfig", 11, "cfg-ok");
        winc.wait_message(
            "configuration saved and re-rendered",
            |message| {
                message.get("method") == Some(&json!("winc/render"))
                    && message.pointer("/params/tab") == Some(&json!(11))
                    && message.pointer("/params/nodes").is_some_and(|nodes| {
                        find_node(nodes, "cfg-args")
                            .is_some_and(|n| n["value"] == json!("--server.port=18099"))
                    })
            },
            Duration::from_secs(5),
        );
    } // Dropping MockWinc kills the plugin process, simulating Winc suspending it.

    assert!(
        dir.path()
            .join(".winc/spring-boot/run-configurations.json")
            .is_file(),
        "run configurations must be persisted under workspace .winc directory"
    );

    // A brand-new plugin process opens the same project and reloads persisted settings.
    let winc = MockWinc::spawn();
    winc.initialize(dir.path(), json!({}));
    winc.wait_request("winc/watchFiles", Duration::from_secs(5));
    winc.page_opened("dashboard", 1);
    winc.wait_render("dashboard");

    let reopened = click_open_config_tab(&winc, "svc-edit", 21);
    let nodes = &reopened["params"]["nodes"];
    assert_eq!(
        find_node(nodes, "cfg-profiles").unwrap()["value"],
        json!("dev,staging"),
        "profiles must survive plugin restart"
    );
    assert_eq!(
        find_node(nodes, "cfg-vm").unwrap()["value"],
        json!("-Xmx768m -Dpersisted=yes"),
        "VM options must survive plugin restart"
    );
    assert_eq!(
        find_node(nodes, "cfg-args").unwrap()["value"],
        json!("--server.port=18099"),
        "program arguments must survive plugin restart"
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
    write_maven_project(dir.path(), "server.port=18100\n");
    winc.click("dashboard", "scan");
    let scanned = winc.wait_render("dashboard");
    let text = node_text(&scanned["params"]["nodes"]);
    assert!(text.contains("demo"), "{text}");
    assert!(text.contains("1 services"), "{text}");
}
