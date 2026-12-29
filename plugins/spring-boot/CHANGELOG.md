# Changelog

## 0.2.0

- Improve project discovery for multi-module Maven builds and Blade (`BladeApplication`) projects:
  resolve `${project.artifactId}` names and skip non-executable modules and aggregate POMs.
- Add a compact Spring Boot services list with double-click to run, inline run/stop/restart controls,
  and in-place creation of custom configurations without opening extra tabs.
- Add an IntelliJ IDEA–style Run Configuration form with a left configuration list, main class,
  VM options, program arguments, active profiles, and Cancel / Apply / OK drafts; each service opens
  its own editor tab backed by a `.springrun` descriptor.
- Persist run configurations per project under `.winc/spring-boot/run-configurations.json` so edits
  and custom configurations survive plugin process restarts.
- Pass VM options to Maven (`spring-boot.run.jvmArguments`) and Gradle (`JAVA_TOOL_OPTIONS`), and
  support selecting a JDK via `JAVA_HOME`.
- Render the Spring Boot icon using transparent monochrome strokes for Winc's icon mask pipeline.

## 0.1.0

- Discover Spring Boot applications (Maven and Gradle, including multi-module builds).
- Run, stop, restart, build and test applications with profiles and validated `--key=value` arguments.
- Inspect running applications through Spring Boot Actuator (overview, beans, mappings, properties,
  health, loggers, scheduled tasks and caches) with sensitive values masked.
- Generate Spring Boot projects from Spring Initializr with safe archive extraction.
- Complete configuration keys and values in `application*.properties` and YAML files, including
  project configuration metadata overlays.
- Provide Spring Boot snippets for properties, YAML, Java and Kotlin.
