use super::*;
use serde_json::json;
use std::io::{Read, Write};
use std::net::TcpListener;

#[test]
fn masks_sensitive_keys_and_url_credentials() {
    assert!(sensitive_key("spring.datasource.password"));
    assert!(sensitive_key("api.accessKey"));
    assert!(sensitive_key("my.secret-token"));
    assert!(sensitive_key("authorization"));
    assert!(!sensitive_key("server.port"));
    assert!(!sensitive_key("spring.datasource.username"));
    assert_eq!(masked_value("spring.datasource.password", "hunter2"), MASK);
    assert_eq!(
        masked_value(
            "spring.datasource.url",
            "jdbc:postgresql://user:pass@db:5432/app"
        ),
        "jdbc:postgresql://******@db:5432/app"
    );
    assert_eq!(
        masked_value(
            "sun.java.command",
            "java --db.password=x -Dapi.key=y app.jar"
        ),
        "java --db.password=****** -Dapi.key=****** app.jar"
    );
    assert_eq!(masked_value("server.port", "8080"), "8080");
}

#[test]
fn parses_boot3_actuator_payloads() {
    let beans = parse_beans(&json!({
        "contexts": {
            "application": {
                "beans": {
                    "demoController": {"type": "com.example.DemoController", "scope": "singleton", "dependencies": ["demoService"]},
                    "demoService": {"type": "com.example.DemoService", "dependencies": []}
                }
            }
        }
    }));
    assert_eq!(beans.len(), 2);
    assert_eq!(beans[0].name, "demoController");
    assert_eq!(beans[0].dependencies, vec!["demoService"]);

    let mappings = parse_mappings(&json!({
        "contexts": {
            "application": {
                "mappings": {
                    "dispatcherServlets": {
                        "dispatcherServlet": [{
                            "handler": "com.example.DemoController#greet",
                            "predicate": "{GET [/hello]}",
                            "details": {
                                "requestMappingConditions": {
                                    "methods": ["GET"],
                                    "patterns": ["/hello", "/hi"]
                                },
                                "handlerMethod": {"className": "com.example.DemoController", "name": "greet"}
                            }
                        }, {
                            "handler": "com.example.Other#run",
                            "predicate": "{POST [/run]}"
                        }]
                    }
                }
            }
        }
    }));
    assert_eq!(mappings.len(), 3);
    assert_eq!(mappings[0].methods, "GET");
    assert_eq!(mappings[0].path, "/hello");
    assert_eq!(
        mappings[0].handler,
        "dispatcherServlets/dispatcherServlet com.example.DemoController#greet"
    );
    assert_eq!(mappings[2].methods, "POST");
    assert_eq!(mappings[2].path, "/run");

    let (profiles, sources, total) = parse_env(&json!({
        "activeProfiles": ["dev"],
        "propertySources": [{
            "name": "applicationConfig: [classpath:/application.yml]",
            "properties": {
                "server.port": {"value": 8080},
                "spring.datasource.password": {"value": "secret"},
                "spring.datasource.url": {"value": "jdbc:mysql://u:p@localhost/db"}
            }
        }]
    }));
    assert_eq!(profiles, vec!["dev"]);
    assert_eq!(total, 3);
    assert_eq!(
        sources[0].properties[0],
        ("server.port".to_owned(), "8080".to_owned())
    );
    assert_eq!(
        sources[0].properties[1],
        ("spring.datasource.password".to_owned(), MASK.to_owned())
    );
    assert!(sources[0].properties[2].1.contains("******@localhost"));
}

#[test]
fn parses_health_conditions_loggers_and_schedule() {
    let (status, rows) = parse_health(&json!({
        "status": "UP",
        "components": {
            "db": {"status": "UP", "details": {"database": "H2", "password": "secret"}},
            "diskSpace": {"status": "UP", "components": {"path": {"status": "UP"}}}
        }
    }));
    assert_eq!(status.as_deref(), Some("UP"));
    assert_eq!(rows[0].component, "application");
    assert!(
        rows.iter()
            .any(|row| row.component == "db" && row.details.contains(MASK))
    );
    assert!(rows.iter().any(|row| row.component == "diskSpace/path"));

    let (positive, negative) = parse_conditions(&json!({
        "contexts": {"app": {"positiveMatches": [1, 2], "negativeMatches": [1]}}
    }));
    assert_eq!((positive, negative), (2, 1));

    let loggers = parse_loggers(&json!({
        "loggers": {
            "com.example": {"configuredLevel": "DEBUG", "effectiveLevel": "DEBUG"},
            "ROOT": {"configuredLevel": null, "effectiveLevel": "INFO"},
            "org.springframework": {"configuredLevel": null, "effectiveLevel": "INFO"}
        }
    }));
    assert_eq!(loggers[0].name, "ROOT");
    assert_eq!(loggers[1].name, "com.example");
    assert_eq!(loggers[1].configured, "DEBUG");

    let scheduled = parse_scheduled(&json!({
        "cron": [{"runnable": {"target": "com.example.Tasks#clean"}, "expression": "0 0 * * * *"}],
        "fixedDelay": [{"runnable": {"target": "com.example.Tasks#poll"}, "delay": 5000, "initialDelay": 1000}]
    }));
    assert_eq!(scheduled.len(), 2);
    assert_eq!(scheduled[0].schedule, "0 0 * * * *");
    assert_eq!(scheduled[1].kind, "fixedDelay");

    let caches = parse_caches(&json!({
        "cacheManagers": {"cacheManager": {"caches": {"users": {"target": "ConcurrentMapCache"}}}}
    }));
    assert_eq!(caches[0].name, "users");
}

#[test]
fn normalises_urls() {
    assert_eq!(
        normalize_base_url("localhost:8080/actuator/"),
        Some("http://localhost:8080/actuator".to_owned())
    );
    assert_eq!(
        normalize_base_url("https://example.test/actuator?x=1#frag"),
        Some("https://example.test/actuator".to_owned())
    );
    assert_eq!(normalize_base_url("ftp://example.test"), None);
    assert_eq!(normalize_base_url(""), None);
}

#[test]
fn fetches_actuator_over_http_and_handles_missing_endpoints() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        for _ in 0..ENDPOINTS.len() {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buffer = [0u8; 4096];
            let read = stream.read(&mut buffer).unwrap_or(0);
            let request = String::from_utf8_lossy(&buffer[..read]).to_string();
            let path = request
                .lines()
                .next()
                .and_then(|line| line.split_whitespace().nth(1))
                .unwrap_or("/");
            let authorized = request
                .to_ascii_lowercase()
                .contains("authorization: bearer test-token");
            let (status, body) = match path {
                "/actuator/health" => ("200 OK", r#"{"status":"UP"}"#.to_owned()),
                "/actuator/beans" if authorized => (
                    "200 OK",
                    r#"{"contexts":{"app":{"beans":{"demo":{"type":"Demo","dependencies":[]}}}}}"#
                        .to_owned(),
                ),
                "/actuator/beans" => ("401 Unauthorized", "{}".to_owned()),
                _ => ("404 Not Found", "{}".to_owned()),
            };
            let response = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).unwrap();
        }
    });
    let base = format!("http://{address}/actuator");
    let snapshot = fetch_snapshot(&base, Some("test-token")).unwrap();
    server.join().unwrap();
    assert_eq!(snapshot.health_status.as_deref(), Some("UP"));
    assert_eq!(snapshot.beans.len(), 1);
    assert!(snapshot.missing.iter().any(|item| item == "mappings (404)"));
    assert!(snapshot.missing.iter().any(|item| item == "info (404)"));
}
