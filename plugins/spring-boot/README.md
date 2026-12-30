# Spring Boot Tools

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](https://github.com/wrm244/winc-spring-boot/blob/main/LICENSE)
![Winc](https://img.shields.io/badge/Winc-%3E%3D0.4.0-blue)
![Platforms](https://img.shields.io/badge/platforms-macOS%20%7C%20Linux%20%7C%20Windows-lightgrey)

**English** · [简体中文](README.zh-CN.md)

Spring Boot Tools is a native Rust [Winc](https://winc.si) code plugin for building, running and
operating Spring Boot applications. It covers the full local workflow: project discovery,
run configurations with profiles and JVM options, live Actuator inspection, project generation
from Spring Initializr, and configuration completion.

- **ID**: `spring.boot`
- **Source & issues**: https://github.com/wrm244/winc-spring-boot
- **License**: MIT

## Features

### Services and Run Configurations

- **Automatic discovery** of Spring Boot applications in Maven (including multi-module reactors)
  and Gradle (`Groovy` and `Kotlin DSL`) builds.
- **Compact services list** in the `panel` view (also accessible from the sidebar and toolbar):
  - Run, Stop, Restart, Build (`package` / `build -x test`) and Test actions.
  - **Double-click** a service to start it immediately with its saved configuration.
  - Open the application URL in the browser, reveal the main class, or bring its terminal tab to the front.
- **Dedicated run configuration editor pages** (one editor tab per configuration via `.springrun`
  file pages):
  - Left-hand list of default and custom configurations with highlight selection.
  - Form fields: **Name**, **Store as project file**, **Main class**, **VM options**,
    **Program arguments**, **Active profiles**, **JRE**, and **Run options**.
  - Live command preview and color-coded process status.
  - Draft semantics: **Cancel** discards unsaved edits, **Apply** saves and keeps editing,
    **OK** saves and refreshes the service list.
  - **New**, **Delete** and **Reset to default** work in place on the current page.
- **Persistent configurations**: saved settings and custom configurations are written to
  `<workspace>/.winc/spring-boot/run-configurations.json` and restored after plugin restarts.
- **Lifecycle tracking**: monitors owned terminals for Spring Boot startup banners, listening
  ports and fatal startup errors, and keeps run/stop states in sync with `terminalExited` events.

### Actuator Runtime Inspection

Reads **10 Actuator endpoints** concurrently and presents them in **6 filterable tabs**:

| Tab | Endpoints used | What it shows |
| --- | --- | --- |
| Overview | `info`, `health`, `conditions`, `scheduledtasks`, `caches` | Application info, status, auto-configuration condition counts and caches |
| Beans | `beans` | Spring beans with type and scope |
| Mappings | `mappings` | HTTP request mappings and handler methods |
| Configuration | `env`, `configprops`, `conditions` | Property sources, configuration properties and auto-configuration report |
| Health | `health` | Overall and component health indicators |
| Loggers | `loggers` | Configured and effective logger levels |

- Automatic Actuator URL derivation from `server.port`, `management.server.port`,
  `server.servlet.context-path`, `management.server.servlet.context-path` and
  `management.endpoints.web.base-path` (honouring active profiles).
- Optional `actuatorUrl` override and `actuatorToken` bearer token from Winc's credential store.
- **Secret masking** before rendering or caching: passwords, secrets, tokens, keys and credentials,
  URL user-info and command-line arguments are redacted. Read-only: the plugin only issues `GET` requests.

### Spring Initializr Generator

- Fetches metadata (`/metadata/client`) from `https://start.spring.io` or a custom Initializr instance.
- Supports Maven or Gradle build types (including Groovy or Kotlin DSL options offered by the
  Initializr server), packaging, Java version, Spring Boot version, group/artifact/package names
  and dependency selection by category or id. Generated project sources use Java.
- Generates `starter.zip` and extracts safely into `<parent>/<artifact>`:
  - Refuses to overwrite an existing target directory.
  - Rejects archive path traversal (`..`), absolute paths and symlink entries, enforces size limits
    and preserves executable permissions on wrapper scripts (`mvnw`, `gradlew`).
- Opens the generated folder directly in Winc.

### Configuration Completion and Snippets

- **Completion** in `application.properties`, `application.yml`, `application.yaml` (and profile-specific
  `application-*` / `bootstrap*` variants) triggered manually or by `.`:
  - Properties: key and value completion, value hints (`server.port` number hints, enum values, booleans).
  - YAML: nested-path completion, dotted-key prefixes and value completion.
  - Metadata sources, in order of precedence: project `META-INF/spring-configuration-metadata.json`,
    `META-INF/additional-spring-configuration-metadata.json`, then the bundled catalog
    (Spring Boot `3.5.16` and Spring Cloud `2025.0.3`, ~3,800 keys with types, descriptions and deprecations).
  - Deprecated properties display deprecation notices and replacement keys where available.
- **Snippets** for `properties`, `yaml`, `java` and `kotlin`.
- **File icons** for `application.properties`, `application.yml`, `application.yaml` and their `bootstrap.*` counterparts.
- **Localization**: English (`en-US`) and Simplified Chinese (`zh-CN`).

## Requirements

- **Winc** `0.4.0` or newer.
- **JDK** compatible with your Spring Boot version (JDK 17+ for Spring Boot 3, JDK 21+ for Spring Boot 4).
- **Maven** or **Gradle** on `PATH`, or a Maven/Gradle wrapper committed in the project.
  The plugin locates `mvnw` / `mvnw.cmd` and `gradlew` / `gradlew.bat` from the module directory
  upward to the workspace root and prefers the wrapper automatically.
- **Actuator** on the classpath for the Runtime page. Enable web exposure for the endpoints you
  want to inspect, for example:

  ```properties
  management.endpoints.web.exposure.include=health,info,beans,mappings,env,configprops,conditions,loggers,scheduledtasks,caches
  ```

## Installation

1. **From Winc Registry** (once listed): open **Settings → Plugins**, search for
   **Spring Boot Tools** and click **Install**.
2. **From a release archive**: download `spring-boot-<platform>.zip` from the
   [GitHub Releases](https://github.com/wrm244/winc-spring-boot/releases) page and install it with
   **Settings → Plugins → Add Plugin**. Winc verifies `main.binaries` and downloads the matching
   binary for your platform.
3. **Development build**:
   ```sh
   cargo build --release
   mkdir -p .winc-bin
   cp target/release/winc-spring-boot .winc-bin/winc-spring-boot   # .exe on Windows
   ```
   Then use **Settings → Plugins → Add Plugin → Load Development Plugin** and select this folder.

## Usage

### Discovery rules

The plugin lists only runnable Spring Boot modules:

- **Maven**: `<packaging>pom</packaging>` aggregator POMs are skipped. Modules without a main
  class are excluded, so shared libraries and utility modules do not appear in the service list.
  Display names resolve `${project.artifactId}` and other `${project.*}` / `<properties>` values
  (including parent inheritance).
- **Main-class resolution order**:
  1. `<start-class>` property or `spring-boot-maven-plugin` `<configuration><mainClass>` from `pom.xml`.
  2. Classes annotated with `@SpringBootApplication`, `@SpringBootConfiguration` or `@EnableAutoConfiguration`.
  3. Java/Kotlin `main` methods that delegate to a `*.run(...)` bootstrap call (supports custom
     launch wrappers without hard-coding framework names).
  - **Gradle**: `:module:bootRun` task paths are derived from module paths relative to the Gradle
    root project.

Wrapper lookup searches from the module directory upward at most 8 directory levels (stopping at
the user's home directory); without a wrapper, builds run in the module directory.

### Run commands and arguments

Run configurations fall back to the `defaultProfiles` and `defaultArgs` settings when profiles or
program arguments are left empty. Input validation:

- **Profiles**: each comma-separated name must match `^[A-Za-z0-9][A-Za-z0-9._-]*$`; at most 32
  profiles are allowed.
- **Program arguments**: tokenized with POSIX shell quoting rules (shlex); at most 64 tokens,
  each at most 512 characters and starting with `--`. Argument keys must match
  `^[A-Za-z][A-Za-z0-9._-]*$` and values `^[A-Za-z0-9._:/,@+\-]*$`. `--spring.profiles.active` is
  rejected in program arguments so profiles are controlled in one place (the Profiles field).

| Action | Maven | Gradle |
| --- | --- | --- |
| Program & prefix | `./mvnw -B -ntp` (`-f <module>/pom.xml` for submodules relative to wrapper root), or `mvn -B -ntp` in module dir | `./gradlew` (root dir) or `gradle` (module dir) |
| Run task | `spring-boot:run` | `--console=plain :<module>:bootRun` |
| Profiles | `-Dspring-boot.run.profiles=a,b` | `--spring.profiles.active=a,b` (via `--args`) |
| VM options | `-Dspring-boot.run.jvmArguments=...` | `JAVA_TOOL_OPTIONS` environment variable for the forked app JVM |
| Program arguments | `-Dspring-boot.run.arguments=...` | `--args="..."` |
| Build | `package -DskipTests` | `--console=plain :<module>:build -x test` |
| Test | `test` | `--console=plain :<module>:test` |

If a **JRE** path is selected in a run configuration, `JAVA_HOME` is set and `$JAVA_HOME/bin` is
prepended to `PATH` for the launched process.

To prevent command injection, user-supplied values are never concatenated into a shell command
line: on macOS/Linux the process is started via `sh -c 'exec "$@"' sh <program> <args...>`; on Windows
arguments are passed as JSON in environment variables read by a small PowerShell wrapper.

## Settings

| Key | Type | Default | Description |
| --- | --- | --- | --- |
| `mavenCommand` | string | `""` | Maven command override (e.g. `mvn -o`), replacing wrapper auto-detection. |
| `gradleCommand` | string | `""` | Gradle command override (e.g. `gradle --offline`), replacing wrapper auto-detection. |
| `defaultProfiles` | string | `""` | Comma-separated profiles used when a run configuration leaves active profiles empty. |
| `defaultArgs` | string | `""` | Default program arguments (`--key=value` or `--flag`) used when program arguments are empty. |
| `actuatorUrl` | string | `""` | Actuator base URL override (e.g. `http://127.0.0.1:8080/actuator`). Derived from project config when empty. |
| `actuatorToken` | secret | unset | Bearer token sent in the `Authorization` header (values starting with `Bearer ` or `Basic ` are sent verbatim). Stored in Winc's credential store. |
| `initializrUrl` | string | `https://start.spring.io` | Base URL of the Spring Initializr instance used by the generator. |

## Files written and data privacy

| Location | Contents | Lifetime |
| --- | --- | --- |
| `<workspace>/.winc/spring-boot/run-configurations.json` | Saved run configurations and custom configuration definitions for the workspace | Persistent (delete to reset saved configurations) |
| `<workspace>/.winc/run-configurations/<Name>.json` | Exported configuration written when **Store as project file** is enabled | Persistent |
| System temp directory (`$TMPDIR/winc-spring-boot/` or `%TEMP%\winc-spring-boot\`) | `.springrun` descriptor files used to open editor tabs (and state fallback when no workspace is open) | Temporary |
| `<parent>/<artifact>/` | Files extracted by the Spring Initializr generator | Persistent; never overwrites existing directories |

- **No telemetry.** Project source files and build files are read locally and never uploaded.
- **Spring Initializr** network requests go only to the configured `initializrUrl` (metadata and
  `starter.zip` downloads; **Explore** opens a URL in your browser).
- **Actuator** requests are HTTP `GET`s to the configured or derived base URL (defaults to
  `127.0.0.1`). Actuator responses are held in memory only and masked before display.
- Add `.winc/` to `.gitignore` if you prefer not to commit local run configurations.

## Permissions

| Permission | Reason |
| --- | --- |
| `process` on `${plugin:dir}/.winc-bin/winc-spring-boot` (and `.exe`) | Starts the plugin's own binary. |
| `process` on `sh` and `powershell` | Launches Maven/Gradle in Winc terminals without interpolating user input into shell scripts. |
| `file` (`scope: "all"`) | Reads `pom.xml`, Gradle scripts, Java/Kotlin sources, `application*`/`bootstrap*` configuration and configuration metadata files; writes `.winc/` run configuration state, temp `.springrun` descriptors and generated Initializr projects in a user-selected directory. |

## Known limitations

- Supports **local workspaces** only; remote SSH workspaces are not supported by Winc `0.4.0` code plugins.
- Run configuration editors open as **editor tabs** (via `.springrun` file pages), not modal dialogs.
  Winc provides no API for plugins to close editor tabs programmatically, so **Cancel** discards
  unsaved edits rather than closing the tab.
- The `执行“更新”操作时` (`on_update`) and `窗口失去焦点时` (`on_defocus`) fields are saved as
  configuration metadata only; the plugin does not trigger hot-swapping or restarts on focus loss.
- YAML completion targets standard mappings and dotted keys; complex anchors, aliases and flow
  mappings are outside the scope of the lightweight document parser.
- Actuator endpoints requiring authentication other than `Authorization: Bearer`/`Basic` headers
  (such as session-based login or custom OAuth2 flows) are not supported.

## Development

Source layout (Rust, `cargo` crate at the plugin root):

```text
src/
  main.rs            # Entry point, JSON-RPC framing and localization bundle
  lib.rs             # Module exports
  host.rs            # Typed wrappers around host JSON-RPC calls
  springboot/        # Build discovery, POM/Gradle parsing, config precedence, launch planning
  runtime/           # Actuator HTTP client, JSON normalization and secret masking
  initializr/        # Initializr metadata, form validation and safe ZIP extraction
  properties/        # Configuration metadata catalog, Properties/YAML parsers and completion
  plugin/            # Winc Handler implementation, process tracking and page controllers
  ui/                # Declarative node builders for Winc pages
data/                # Bundled configuration metadata catalog
locales/             # en-US and zh-CN string tables
icons/, snippets/    # Icon and snippet contributions
tests/               # End-to-end JSON-RPC protocol integration tests against a mock Winc host
```

Commands:

```sh
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
winc plugin check .
```

## License and acknowledgements

Licensed under the [MIT License](LICENSE).

- Bundled Spring Boot configuration metadata is adapted from
  [arnaud-ritti/openidea-plugins](https://github.com/arnaud-ritti/openidea-plugins) (MIT). See
  [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).
- Protocol framing uses the official `winc-plugin` crate from
  [DEEIX-AI/winc-plugins](https://github.com/DEEIX-AI/winc-plugins).
- Spring Boot and Spring Initializr are trademarks of Broadcom Inc. or its affiliates. This plugin
  is an independent community project and is not affiliated with or endorsed by Broadcom.
