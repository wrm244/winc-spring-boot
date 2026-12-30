use super::*;
use std::fs;
use std::path::Path;

fn write(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, text).unwrap();
}

const POM: &str = r#"<project xmlns="http://maven.apache.org/POM/4.0.0">
  <modelVersion>4.0.0</modelVersion>
  <parent>
    <groupId>org.springframework.boot</groupId>
    <artifactId>spring-boot-starter-parent</artifactId>
    <version>3.3.2</version>
    <relativePath/>
  </parent>
  <groupId>com.example</groupId>
  <artifactId>demo</artifactId>
  <version>0.0.1-SNAPSHOT</version>
  <name>demo</name>
  <properties><java.version>21</java.version></properties>
  <dependencies>
    <dependency>
      <groupId>org.springframework.boot</groupId>
      <artifactId>spring-boot-starter-web</artifactId>
    </dependency>
  </dependencies>
  <build><plugins><plugin>
    <groupId>org.springframework.boot</groupId>
    <artifactId>spring-boot-maven-plugin</artifactId>
  </plugin></plugins></build>
</project>"#;

const MAIN_JAVA: &str = r#"package com.example.demo;

import org.springframework.boot.SpringApplication;
import org.springframework.boot.autoconfigure.SpringBootApplication;

@SpringBootApplication
public class DemoApplication {
    public static void main(String[] args) {
        SpringApplication.run(DemoApplication.class, args);
    }
}
"#;

#[test]
fn finds_boot_app_and_resolves_configuration() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(&root.join("pom.xml"), POM);
    write(&root.join("mvnw"), "#!/bin/sh\n");
    write(
        &root.join("src/main/java/com/example/demo/DemoApplication.java"),
        MAIN_JAVA,
    );
    write(
        &root.join("src/main/resources/application.properties"),
        "server.port=8081\nspring.application.name=demo\n",
    );
    write(
        &root.join("src/main/resources/application-dev.yml"),
        "server:\n  port: 9090\nmanagement:\n  server:\n    port: 9091\n  endpoints:\n    web:\n      base-path: /manage\n",
    );
    let apps = discover_apps(&[root.to_path_buf()]);
    assert_eq!(apps.len(), 1);
    let app = &apps[0];
    assert_eq!(app.id, ".");
    assert_eq!(app.name, "demo");
    assert_eq!(app.build, BuildSystem::Maven);
    assert_eq!(app.boot_version, "3.3.2");
    assert_eq!(
        app.main_class.as_ref().unwrap().class,
        "com.example.demo.DemoApplication"
    );
    assert_eq!(app.profiles, vec!["dev"]);
    assert_eq!(app.wrapper.as_ref().unwrap(), &root.join("mvnw"));
    assert_eq!(app.config.app_port, Some(8081));
    assert_eq!(app.config.app_url.as_deref(), Some("http://localhost:8081"));
    let dev = effective_config(&app.config_data, &["dev".to_owned()], &[]);
    assert_eq!(dev.profiles, vec!["dev"]);
    assert_eq!(dev.app_port, Some(9090));
    assert_eq!(dev.management_port, Some(9091));
    assert_eq!(
        dev.actuator_url.as_deref(),
        Some("http://127.0.0.1:9091/manage")
    );
    let cli = effective_config(
        &app.config_data,
        &["dev".to_owned()],
        &[
            "--server.port=7070".to_owned(),
            "--management.server.port=7071".to_owned(),
        ],
    );
    assert_eq!(cli.app_port, Some(7070));
    assert_eq!(
        cli.actuator_url.as_deref(),
        Some("http://127.0.0.1:7071/manage")
    );
}

#[test]
fn ignores_non_boot_projects_and_detects_gradle_subprojects() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        &root.join("lib/pom.xml"),
        "<project><artifactId>lib</artifactId></project>",
    );
    write(
        &root.join("settings.gradle.kts"),
        "rootProject.name = \"platform\"\ninclude(\"web\")\n",
    );
    write(
        &root.join("web/build.gradle.kts"),
        "plugins { java; id(\"org.springframework.boot\") version \"3.4.0\" }\n",
    );
    write(
        &root.join("web/src/main/kotlin/com/example/WebApp.kt"),
        "package com.example\n@SpringBootApplication\nclass WebApp\n",
    );
    write(&root.join("gradlew"), "#!/bin/sh\n");
    let apps = discover_apps(&[root.to_path_buf()]);
    assert_eq!(apps.len(), 1);
    let app = &apps[0];
    assert_eq!(app.build, BuildSystem::Gradle);
    assert_eq!(app.id, "web");
    assert_eq!(app.boot_version, "3.4.0");
    assert_eq!(app.main_class.as_ref().unwrap().class, "com.example.WebApp");
    assert_eq!(app.wrapper_dir.as_ref().unwrap(), root);
    let spec = launch_spec(
        app,
        &Settings::default(),
        &["dev".to_owned()],
        &["--server.port=8081".to_owned()],
        CommandKind::Run,
        Platform::Unix,
    );
    assert_eq!(spec.cwd, root);
    assert!(
        spec.display
            .starts_with("./gradlew --console=plain :web:bootRun")
    );
    assert!(spec.argv.ends_with(&[
        ":web:bootRun".to_owned(),
        "--args=--spring.profiles.active=dev --server.port=8081".to_owned()
    ]));

    let gradle_vm = launch_spec_with_vm(
        app,
        &Settings::default(),
        &["dev".to_owned()],
        &["--server.port=8082".to_owned()],
        &["-Xmx512m".to_owned(), "-Ddemo=1".to_owned()],
        CommandKind::Run,
        Platform::Unix,
    );
    assert_eq!(
        gradle_vm.env.get("JAVA_TOOL_OPTIONS").map(String::as_str),
        Some("-Xmx512m -Ddemo=1")
    );
    assert!(
        !gradle_vm
            .argv
            .iter()
            .any(|arg| arg.starts_with("--jvm-args")),
        "Gradle bootRun rejects --jvm-args"
    );
}

#[test]
fn multi_module_maven_runs_module_pom_through_root_wrapper() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(&root.join("mvnw"), "#!/bin/sh\n");
    write(
        &root.join("pom.xml"),
        "<project><artifactId>parent</artifactId><modules><module>app</module></modules></project>",
    );
    write(&root.join("app/pom.xml"), POM);
    write(
        &root.join("app/src/main/java/com/example/demo/DemoApplication.java"),
        MAIN_JAVA,
    );
    let apps = discover_apps(&[root.to_path_buf()]);
    assert_eq!(apps.len(), 1);
    let app = &apps[0];
    assert_eq!(app.id, "app");
    let spec = launch_spec(
        app,
        &Settings::default(),
        &["dev,local".to_owned()],
        &["--debug".to_owned()],
        CommandKind::Run,
        Platform::Unix,
    );
    assert_eq!(spec.cwd, root);
    assert_eq!(
        spec.display,
        "./mvnw -B -ntp -f app/pom.xml spring-boot:run -Dspring-boot.run.profiles=dev,local -Dspring-boot.run.arguments=--debug"
    );
    assert!(spec.argv.contains(&"app/pom.xml".to_owned()));
    assert!(
        spec.argv
            .contains(&"-Dspring-boot.run.profiles=dev,local".to_owned())
    );
}

#[test]
fn custom_commands_and_windows_powershell_plan() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(&root.join("pom.xml"), POM);
    write(
        &root.join("src/main/java/com/example/demo/DemoApplication.java"),
        MAIN_JAVA,
    );
    let apps = discover_apps(&[root.to_path_buf()]);
    let app = &apps[0];
    let settings = Settings {
        maven_command: "mvn -o".to_owned(),
        ..Default::default()
    };
    let spec = launch_spec(app, &settings, &[], &[], CommandKind::Run, Platform::Unix);
    assert_eq!(spec.display, "mvn -o spring-boot:run");
    assert_eq!(
        spec.argv[..6],
        ["sh", "-c", "exec \"$@\"", "sh", "mvn", "-o"]
    );
    let windows = launch_spec(
        app,
        &settings,
        &[],
        &[],
        CommandKind::Run,
        Platform::Windows,
    );
    assert_eq!(windows.argv[0], "powershell");
    assert_eq!(windows.env["SPRING_BOOT_TOOLS_PROGRAM"], "mvn");
    assert_eq!(
        windows.env["SPRING_BOOT_TOOLS_ARGS"],
        "[\"-o\",\"spring-boot:run\"]"
    );
}

#[test]
fn validates_profiles_and_arguments() {
    assert_eq!(
        parse_args_text("--server.port=8081 --debug true").unwrap_err(),
        OptionError::ArgumentPrefix("true".to_owned())
    );
    assert_eq!(
        parse_args_text("--spring.profiles.active=dev").unwrap_err(),
        OptionError::ProfilesViaField
    );
    assert_eq!(
        parse_args_text("--server.port=$(id)").unwrap_err(),
        OptionError::ArgumentValue("--server.port=$(id)".to_owned())
    );
    assert!(matches!(
        parse_args_text("--debug=\"unterminated").unwrap_err(),
        OptionError::InvalidQuoting(_)
    ));
    assert_eq!(
        parse_args_text("\"--debug=true\"").unwrap(),
        vec!["--debug=true"]
    );
    assert_eq!(
        parse_profile_names(["dev", "bad name"]).unwrap_err(),
        OptionError::InvalidProfile("bad name".to_owned())
    );
    assert_eq!(
        parse_profile_names(["dev,local", "dev"]).unwrap(),
        vec!["dev", "local"]
    );
    let settings = Settings {
        default_profiles: "base".to_owned(),
        default_args: "--debug".to_owned(),
        ..Default::default()
    };
    let (profiles, args) = prepare_run_options(&settings, &[], "", "").unwrap();
    assert_eq!(profiles, vec!["base"]);
    assert_eq!(args, vec!["--debug"]);
}

#[test]
fn parses_properties_and_yaml_edge_cases() {
    let props = parse_properties("a.b=1\\\n  2\nc: hello\\:world\n# comment\nd = \"x\"\n");
    assert_eq!(props["a.b"], "12");
    assert_eq!(props["c"], "hello:world");
    assert_eq!(props["d"], "\"x\"");
    let yaml = parse_yaml_flat(
        "server:\n  port: 8080 # default\n  servlet:\n    context-path: /api\nlogging:\n  level:\n    root: INFO\n",
    );
    assert_eq!(yaml["server.port"], "8080");
    assert_eq!(yaml["server.servlet.context-path"], "/api");
    assert_eq!(yaml["logging.level.root"], "INFO");
}

#[test]
fn analyses_spring_boot_logs() {
    let output = "2026-01-01 INFO Starting DemoApplication\nTomcat started on port 8080 (http) with context path '/api'\nStarted DemoApplication in 2.345 seconds\n";
    let analysis = analyze_output(output);
    assert!(analysis.started);
    assert_eq!(analysis.port, Some(8080));
    assert!(analysis.failure.is_none());

    let failed = "APPLICATION FAILED TO START\n\nDescription:\n\nWeb server failed to start. Port 8080 was already in use.\n";
    let analysis = analyze_output(failed);
    assert!(!analysis.started);
    assert_eq!(
        analysis.failure.as_deref(),
        Some("Web server failed to start. Port 8080 was already in use.")
    );

    assert_eq!(tail("line 1\nline 2\nline 3\n", 15), "line 2\nline 3\n");
    assert_eq!(tail("head\ntail\n", 20), "head\ntail\n");
}

#[test]
fn detects_delegating_main_and_prefers_explicit_start_class() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        &root.join("pom.xml"),
        r#"<project><modelVersion>4.0.0</modelVersion><groupId>org.example</groupId><artifactId>gateway</artifactId><properties><start-class>org.example.Entrypoint</start-class></properties></project>"#,
    );
    write(
        &root.join("src/main/java/org/example/Entrypoint.java"),
        "package org.example;\npublic class Entrypoint {\n  public static void main(String[] args) { Bootstrap.run(Entrypoint.class, args); }\n}\n",
    );
    write(
        &root.join("src/main/java/org/example/Runner.java"),
        "package org.example;\npublic class Runner {\n  public void tick() { scheduler.run(); }\n}\n",
    );

    let apps = discover_apps(&[root.to_path_buf()]);
    assert_eq!(apps.len(), 1);
    assert_eq!(
        apps[0].main_class.as_ref().unwrap().class,
        "org.example.Entrypoint"
    );

    // Without start-class the delegating main method is still found, not ordinary `*.run(` calls.
    write(
        &root.join("pom.xml"),
        r#"<project><modelVersion>4.0.0</modelVersion><groupId>org.example</groupId><artifactId>gateway</artifactId></project>"#,
    );
    let apps = discover_apps(&[root.to_path_buf()]);
    assert_eq!(
        apps[0].main_class.as_ref().unwrap().class,
        "org.example.Entrypoint"
    );
}
