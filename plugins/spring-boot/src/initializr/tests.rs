use super::*;
use serde_json::json;
use std::collections::BTreeSet;
use std::io::{Cursor, Write};
use std::net::TcpListener;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

fn form() -> Form {
    let mut form = Form::new(Some(std::path::Path::new("/tmp")));
    form.description = "Demo project".to_owned();
    form.java_version = "21".to_owned();
    form.boot_version = "3.4.0".to_owned();
    form
}

fn starter_zip(entries: &[(&str, &[u8], u32)]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data, mode) in entries {
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .unix_permissions(*mode);
        writer.start_file(*name, options).unwrap();
        writer.write_all(data).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

#[test]
fn validates_form_and_builds_encoded_urls() {
    let mut form = form();
    let mut deps = BTreeSet::new();
    deps.insert("web".to_owned());
    deps.insert("actuator".to_owned());
    let params = request_params(&form, &deps).unwrap();
    let names: Vec<&str> = params.iter().map(|(key, _)| key.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "type",
            "language",
            "bootVersion",
            "groupId",
            "artifactId",
            "name",
            "baseDir",
            "description",
            "packageName",
            "packaging",
            "javaVersion",
            "dependencies"
        ]
    );
    let download = download_url("https://start.spring.io/", &params).unwrap();
    assert!(
        download
            .starts_with("https://start.spring.io/starter.zip?type=maven-project&language=java")
    );
    assert!(download.contains("dependencies=actuator%2Cweb"));
    let explore = explore_url("https://start.spring.io/", &params).unwrap();
    assert!(explore.starts_with("https://start.spring.io/#!type=maven-project"));
    assert!(matches!(
        download_url("ftp://example.test", &params),
        Err(InitError::InvalidUrl(_))
    ));

    form.artifact = "../evil".to_owned();
    assert!(matches!(
        request_params(&form, &deps),
        Err(InitError::InvalidArtifact(_))
    ));
    form.artifact = "demo".to_owned();
    form.group = "com.exa mple".to_owned();
    assert!(matches!(
        request_params(&form, &deps),
        Err(InitError::InvalidGroup(_))
    ));
    form.group = "com.example".to_owned();
    deps.insert("../bad".to_owned());
    assert!(matches!(
        request_params(&form, &deps),
        Err(InitError::InvalidDependency(_))
    ));
}

#[test]
fn parses_initializr_metadata() {
    let metadata = parse_metadata(&json!({
        "type": {
            "default": "maven-project",
            "values": [
                {"id": "maven-project", "name": "Maven"},
                {"id": "gradle-project", "name": "Gradle - Groovy"},
                {"id": "gradle-project-kotlin", "name": "Gradle - Kotlin"},
                {"id": "other", "name": "Other"}
            ]
        },
        "javaVersion": {"default": "21", "values": [{"id": "17", "name": "17"}, {"id": "21", "name": "21"}]},
        "bootVersion": {"default": "3.4.0", "values": [{"id": "3.4.0", "name": "3.4.0"}]},
        "packaging": {"default": "jar", "values": [{"id": "jar", "name": "Jar"}, {"id": "war", "name": "War"}]},
        "dependencies": {
            "values": [{
                "name": "Developer Tools",
                "values": [{"id": "web", "name": "Spring Web", "description": "REST"}]
            }, {
                "name": "Ops",
                "values": [
                    {"id": "actuator", "name": "Spring Boot Actuator"},
                    {"name": "Nested", "values": [{"id": "nested", "name": "Nested dependency"}]}
                ]
            }]
        }
    }));
    assert_eq!(metadata.default_type, "maven-project");
    assert_eq!(metadata.default_java, "21");
    assert_eq!(metadata.types.len(), 3);
    assert_eq!(metadata.categories.len(), 2);
    assert_eq!(metadata.categories[1].dependencies.len(), 2);
    assert_eq!(metadata.categories[1].dependencies[1].id, "nested");
}

#[test]
fn extracts_artifact_rooted_archive_and_preserves_executable_bit() {
    let temp = tempfile::tempdir().unwrap();
    let archive = starter_zip(&[
        ("demo/mvnw", b"#!/bin/sh\n", 0o755),
        ("demo/pom.xml", b"<project/>", 0o644),
        ("demo/src/main/java/App.java", b"class App {}", 0o644),
    ]);
    let generated = extract_starter(&archive, temp.path(), "demo").unwrap();
    assert_eq!(generated.target, temp.path().join("demo"));
    assert_eq!(generated.files, 3);
    assert!(temp.path().join("demo/pom.xml").is_file());
    assert!(temp.path().join("demo/src/main/java/App.java").is_file());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(temp.path().join("demo/mvnw"))
            .unwrap()
            .permissions()
            .mode();
        assert!(mode & 0o111 != 0);
    }
    let again = extract_starter(&archive, temp.path(), "demo");
    assert!(matches!(again, Err(InitError::TargetExists(_))));
}

#[test]
fn rejects_unsafe_archive_entries() {
    let temp = tempfile::tempdir().unwrap();
    let archive = starter_zip(&[
        ("demo/mvnw", b"#!/bin/sh\n", 0o755),
        ("../evil.txt", b"oops", 0o644),
    ]);
    let error = extract_starter(&archive, temp.path(), "demo").unwrap_err();
    assert!(matches!(error, InitError::Archive(_)));
    assert!(!temp.path().join("evil.txt").exists());

    let archive = starter_zip(&[("/abs.txt", b"oops", 0o644)]);
    assert!(matches!(
        extract_starter(&archive, temp.path(), "demo"),
        Err(InitError::Archive(_))
    ));
}

#[test]
fn fetches_metadata_over_http() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut buffer = [0u8; 2048];
        let _ = std::io::Read::read(&mut stream, &mut buffer);
        let body = r#"{"type":{"default":"maven-project","values":[{"id":"maven-project","name":"Maven"}]},"javaVersion":{"default":"21","values":[{"id":"21","name":"21"}]},"dependencies":{"values":[{"name":"Web","values":[{"id":"web","name":"Spring Web"}]}]}}"#;
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(response.as_bytes()).unwrap();
    });
    let base = format!("http://{address}");
    let metadata = fetch_metadata(&base).unwrap();
    server.join().unwrap();
    assert_eq!(metadata.default_type, "maven-project");
    assert_eq!(metadata.categories[0].dependencies[0].id, "web");
}
