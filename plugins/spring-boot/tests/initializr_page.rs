#[path = "support/mod.rs"]
mod support;

use serde_json::{Value, json};
use std::io::{Cursor, Write};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use support::*;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

fn starter_zip(artifact: &str) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let files: [(&str, &[u8], u32); 3] = [
        ("pom.xml", b"<project/>", 0o644),
        ("mvnw", b"#!/bin/sh\n", 0o755),
        (
            "src/main/java/com/example/demo/DemoApplication.java",
            b"class DemoApplication {}",
            0o644,
        ),
    ];
    for (name, data, mode) in files {
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .unix_permissions(mode);
        writer
            .start_file(format!("{artifact}/{name}"), options)
            .unwrap();
        writer.write_all(data).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

fn metadata_json() -> Value {
    json!({
      "type": {
        "default": "maven-project",
        "values": [
          {"id": "maven-project", "name": "Maven"},
          {"id": "gradle-project", "name": "Gradle - Groovy"},
          {"id": "gradle-project-kotlin", "name": "Gradle - Kotlin"}
        ]
      },
      "javaVersion": {
        "default": "21",
        "values": [{"id": "17", "name": "17"}, {"id": "21", "name": "21"}]
      },
      "bootVersion": {
        "default": "3.4.0",
        "values": [{"id": "3.4.0", "name": "3.4.0"}, {"id": "3.5.0", "name": "3.5.0"}]
      },
      "packaging": {
        "default": "jar",
        "values": [{"id": "jar", "name": "Jar"}, {"id": "war", "name": "War"}]
      },
      "dependencies": {
        "values": [
          {"name": "Web", "values": [
            {"id": "web", "name": "Spring Web", "description": "REST and MVC"},
            {"id": "webflux", "name": "Spring Reactive Web"}
          ]},
          {"name": "Ops", "values": [
            {"id": "actuator", "name": "Spring Boot Actuator"}
          ]}
        ]
      }
    })
}

#[test]
fn initializr_page_loads_metadata_selects_dependencies_and_generates_project() {
    let zip = starter_zip("my-app");
    let starter_query: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let query_recorder = starter_query.clone();
    let server = TestServer::start(move |request| {
        if request.path == "/metadata/client" {
            return TestResponse::json(metadata_json());
        }
        if let Some(query) = request.path.strip_prefix("/starter.zip?") {
            *query_recorder.lock().unwrap() = Some(query.to_owned());
            return TestResponse::bytes(zip.clone(), "application/zip");
        }
        TestResponse::status(404)
    });
    let dir = tempfile::tempdir().unwrap();
    let winc = MockWinc::spawn();
    winc.initialize(dir.path(), json!({"initializrUrl": server.base_url()}));
    winc.wait_request("winc/watchFiles", Duration::from_secs(5));
    winc.page_opened("initializr", 3);
    let loaded = winc.wait_message(
        "initializr metadata render",
        |message| {
            message.get("method") == Some(&json!("winc/render"))
                && message.pointer("/params/page") == Some(&json!("initializr"))
                && node_text(&message["params"]["nodes"]).contains("Spring Web (web)")
        },
        Duration::from_secs(8),
    );
    let nodes = &loaded["params"]["nodes"];
    let text = node_text(nodes);
    assert!(text.contains("Maven"), "{text}");
    assert!(text.contains("Spring Web (web)"), "{text}");
    let build = find_node(nodes, "init-build").expect("build select");
    assert_eq!(
        build["options"],
        json!(["Maven", "Gradle - Groovy", "Gradle - Kotlin"])
    );
    let java = find_node(nodes, "init-java").expect("java select");
    assert_eq!(java["value"], json!(1));
    let boot = find_node(nodes, "init-boot").expect("boot select");
    assert_eq!(boot["options"], json!(["Server default", "3.4.0", "3.5.0"]));
    let dep_ids = find_node(nodes, "init-dep-ids").expect("dependency ids input");
    assert_eq!(dep_ids["value"], json!(""));

    // Select Spring Web, then add Actuator from the second category.
    winc.change("initializr", "init-deps", json!([0]));
    let one = winc.wait_render("initializr");
    let one_text = node_text(&one["params"]["nodes"]);
    assert!(one_text.contains("Dependencies (1)"), "{one_text}");
    assert_eq!(
        find_node(&one["params"]["nodes"], "init-dep-ids").unwrap()["value"],
        json!("web")
    );
    winc.change("initializr", "init-category", json!(1));
    let ops = winc.wait_render("initializr");
    let ops_text = node_text(&ops["params"]["nodes"]);
    assert!(
        ops_text.contains("Spring Boot Actuator (actuator)"),
        "{ops_text}"
    );
    winc.change("initializr", "init-deps", json!([0]));
    let two = winc.wait_render("initializr");
    let two_text = node_text(&two["params"]["nodes"]);
    assert!(two_text.contains("Dependencies (2)"), "{two_text}");
    assert_eq!(
        find_node(&two["params"]["nodes"], "init-dep-ids").unwrap()["value"],
        json!("actuator,web")
    );

    // Build, Java and Boot choices update the request preview.
    winc.change("initializr", "init-build", json!(1));
    let gradle = winc.wait_render("initializr");
    assert!(
        find_node(&gradle["params"]["nodes"], "init-url-preview").unwrap()["text"]
            .as_str()
            .unwrap()
            .contains("type=gradle-project")
    );
    winc.change("initializr", "init-java", json!(0));
    let java17 = winc.wait_render("initializr");
    assert!(
        find_node(&java17["params"]["nodes"], "init-url-preview").unwrap()["text"]
            .as_str()
            .unwrap()
            .contains("javaVersion=17")
    );
    winc.change("initializr", "init-boot", json!(1));
    let boot = winc.wait_render("initializr");
    let boot_preview = find_node(&boot["params"]["nodes"], "init-url-preview").unwrap()["text"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(boot_preview.contains("bootVersion=3.4.0"), "{boot_preview}");
    assert!(
        boot_preview.contains("dependencies=actuator%2Cweb"),
        "{boot_preview}"
    );

    // Typing project fields updates the preview without a full re-render.
    winc.input("initializr", "init-artifact", "my-app");
    winc.input("initializr", "init-package", "com.example.myapp");
    let preview = winc.wait_message(
        "updated initializr preview",
        |message| {
            message.get("method") == Some(&json!("winc/update"))
                && message.pointer("/params/id") == Some(&json!("init-url-preview"))
                && message
                    .pointer("/params/node/text")
                    .and_then(Value::as_str)
                    .is_some_and(|text| {
                        text.contains("artifactId=my-app")
                            && text.contains("packageName=com.example.myapp")
                    })
        },
        Duration::from_secs(5),
    );
    assert!(
        preview["params"]["node"]["text"]
            .as_str()
            .unwrap()
            .contains("/starter.zip?")
    );

    // Opening in a browser uses the same parameters.
    winc.click("initializr", "init-explore");
    let explore = winc.wait_message(
        "explore URL",
        |message| {
            message.get("method") == Some(&json!("winc/openUrl"))
                && message
                    .pointer("/params/url")
                    .and_then(Value::as_str)
                    .is_some_and(|url| url.contains("/#!") && url.contains("artifactId=my-app"))
        },
        Duration::from_secs(5),
    );
    assert!(
        explore["params"]["url"]
            .as_str()
            .unwrap()
            .starts_with(&server.base_url())
    );

    // Generate the project and open the generated folder.
    winc.click("initializr", "init-generate");
    let generated = winc.wait_message(
        "generated project",
        |message| {
            message.get("method") == Some(&json!("winc/render"))
                && message.pointer("/params/page") == Some(&json!("initializr"))
                && node_text(&message["params"]["nodes"]).contains("Generated 3 files")
        },
        Duration::from_secs(10),
    );
    let generated_text = node_text(&generated["params"]["nodes"]);
    assert!(generated_text.contains("my-app"), "{generated_text}");
    assert!(find_node(&generated["params"]["nodes"], "init-open").is_some());
    let target = dir.path().join("my-app");
    assert!(target.join("pom.xml").is_file());
    assert!(target.join("mvnw").is_file());
    assert!(
        target
            .join("src/main/java/com/example/demo/DemoApplication.java")
            .is_file()
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(target.join("mvnw"))
            .unwrap()
            .permissions()
            .mode();
        assert!(mode & 0o111 != 0, "wrapper must stay executable");
    }
    let query = starter_query
        .lock()
        .unwrap()
        .clone()
        .expect("starter request");
    assert!(query.contains("type=gradle-project"), "{query}");
    assert!(query.contains("artifactId=my-app"), "{query}");
    assert!(query.contains("bootVersion=3.4.0"), "{query}");
    assert!(query.contains("javaVersion=17"), "{query}");
    assert!(query.contains("dependencies=actuator%2Cweb"), "{query}");
    assert!(query.contains("baseDir=my-app"), "{query}");

    winc.click("initializr", "init-open");
    let open = winc.wait_request("winc/openFolder", Duration::from_secs(5));
    assert_eq!(open["path"], json!(target.to_string_lossy()));
    assert_eq!(open["newWindow"], json!(true));

    // Generating into the same folder again is refused without overwriting files.
    winc.click("initializr", "init-generate");
    let refused = winc.wait_message(
        "target exists error",
        |message| {
            message.get("method") == Some(&json!("winc/render"))
                && message.pointer("/params/page") == Some(&json!("initializr"))
                && node_text(&message["params"]["nodes"]).contains("Target folder already exists")
        },
        Duration::from_secs(10),
    );
    assert!(refused["params"]["nodes"].as_array().unwrap().len() > 1);
    assert!(target.join("pom.xml").is_file());
}

#[test]
fn initializr_page_reports_invalid_form_and_metadata_errors() {
    let server = TestServer::start(|request| {
        if request.path == "/metadata/client" {
            TestResponse::status(500)
        } else {
            TestResponse::status(404)
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let winc = MockWinc::spawn();
    winc.initialize(dir.path(), json!({"initializrUrl": server.base_url()}));
    winc.wait_request("winc/watchFiles", Duration::from_secs(5));
    winc.page_opened("initializr", 3);
    let failed = winc.wait_message(
        "metadata error",
        |message| {
            message.get("method") == Some(&json!("winc/render"))
                && message.pointer("/params/page") == Some(&json!("initializr"))
                && node_text(&message["params"]["nodes"])
                    .contains("Spring Initializr request failed")
        },
        Duration::from_secs(8),
    );
    assert!(find_node(&failed["params"]["nodes"], "init-retry").is_some());

    // Invalid artifact and argument values are reported inline before any request.
    let winc2 = MockWinc::spawn();
    let dir2 = tempfile::tempdir().unwrap();
    winc2.initialize(dir2.path(), json!({}));
    winc2.wait_request("winc/watchFiles", Duration::from_secs(5));
    winc2.page_opened("initializr", 3);
    winc2.wait_render("initializr");
    winc2.input("initializr", "init-artifact", "../bad");
    winc2.click("initializr", "init-generate");
    let invalid = winc2.wait_message(
        "artifact error",
        |message| {
            message.get("method") == Some(&json!("winc/render"))
                && message.pointer("/params/page") == Some(&json!("initializr"))
                && node_text(&message["params"]["nodes"]).contains("Invalid artifact id")
        },
        Duration::from_secs(5),
    );
    assert!(invalid["params"]["nodes"].as_array().unwrap().len() > 1);
}
