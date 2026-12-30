# Changelog

All notable changes to Spring Boot Tools are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## 0.2.1

### Fixed

- Align manifest toolbar button declarations with the Winc Registry manifest schema.

### Changed

- Generalize main-class detection to standard Spring Boot annotations and delegating `main`
  methods so discovery does not depend on any specific launch framework.
- Refine plugin, settings and localization descriptions and expand the documentation.

## 0.2.0

### Added

- Compact services list in the `panel` view, sidebar and toolbar: run, stop, restart, build and
  test from inline actions, open the main class or application URL, or double-click a service to
  run it.
- Run configuration editor pages (`.springrun` file pages) with a configuration list on the left
  and an IDE-style form on the right: name, main class, VM options, program arguments, active
  profiles, JRE selection, and live command preview.
- Draft workflow with **Cancel / Apply / OK** actions, custom configuration creation and deletion
  in place, and an optional **Store as project file** export.
- Persistent run configurations per workspace in `.winc/spring-boot/run-configurations.json`, so
  saved options and custom configurations survive plugin process restarts.
- JVM options support for both build tools (Maven `-Dspring-boot.run.jvmArguments`, Gradle
  `JAVA_TOOL_OPTIONS`) and per-configuration JRE selection passed through `JAVA_HOME`.

### Changed

- Multi-module Maven discovery now resolves `${project.*}` properties and parent-inherited POM
  names, honors `<start-class>` and `spring-boot-maven-plugin` `<mainClass>`, and excludes
  aggregator POMs and library modules without entry points.
- Main-class scanning recognises `@SpringBootApplication`, `@SpringBootConfiguration`,
  `@EnableAutoConfiguration` and delegating `main` methods that call `*.run(...)`.
- Spring Boot icon updated to transparent monochrome strokes for Winc's icon mask pipeline.

## 0.1.0

### Added

- Initial release: Spring Boot Maven and Gradle project discovery (including multi-module builds).
- Run, stop, restart, build and test services with profiles and validated `--key=value` arguments.
- Actuator runtime inspection across 10 endpoints grouped into six tabs, with credential masking
  and optional bearer-token authentication.
- Spring Initializr project generator with safe archive extraction and overwrite protection.
- Configuration key and value completion for `application*.properties` and `application*.yml` /
  `.yaml`, with project metadata overlays and deprecation hints.
- Snippets for properties, YAML, Java and Kotlin, and configuration file icons.
