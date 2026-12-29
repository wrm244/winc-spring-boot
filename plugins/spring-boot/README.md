# Spring Boot Tools for Winc

Spring Boot Tools brings a Spring Boot workflow to [Winc](https://winc.si): find the applications in
your workspace, run them with profiles and arguments, inspect running services through Spring Boot
Actuator, generate projects from Spring Initializr, and complete configuration keys in
`application*.properties` and `application*.yml`/`yaml`.

## Features

- **Dashboard** (sidebar view and toolbar button): lists Maven and Gradle Spring Boot applications,
  including modules of multi-module builds. Start, stop, restart, build and test them, open the main
  class or application URL, choose discovered profiles, enter extra profiles and `--key=value`
  arguments, and preview the exact Maven/Gradle command.
- **Run status and output**: the plugin tracks its terminals, detects Spring Boot startup, the
  listening port and fatal startup errors, and shows the latest log lines in the dashboard.
- **Runtime insight** (tab page): reads Actuator endpoints from `localhost` (or a configured URL):
  overview, beans, request mappings, configuration/property sources, health components, loggers,
  scheduled tasks and caches. Tables can be filtered. Passwords, tokens, keys and URL credentials
  are masked before display.
- **New Spring Boot Project** (tab page): loads metadata from Spring Initializr, edits project
  fields, picks starters by category or by id, generates the project into a folder, and opens the
  generated folder in Winc.
- **Configuration completion**: completes property keys and values in `application*.properties`,
  `application*.yml` and `application*.yaml` from the bundled Spring Boot/Spring Cloud metadata
  catalog and from the project's `spring-configuration-metadata.json` and
  `additional-spring-configuration-metadata.json`. Deprecated keys document their replacements.
- **Snippets and icons**: Spring Boot snippets for properties, YAML, Java and Kotlin, plus a file
  icon for common `application`/`bootstrap` configuration files.

## Requirements

- Winc 0.4.0 or later.
- A JDK and Maven or Gradle on the `PATH` for the tool used by your project. Projects with
  `mvnw`/`mvnw.cmd` or `gradlew`/`gradlew.bat` use the wrapper automatically.
- Spring Boot Actuator on the application classpath for the Runtime page. Expose the endpoints you
  want to read, for example:

  ```properties
  management.endpoints.web.exposure.include=health,info,beans,mappings,env,configprops,conditions,loggers,scheduledtasks,caches
  ```

## Getting started

1. Open a Spring Boot project folder in Winc. The Spring Boot button appears in the sidebar and
   the plugin toolbar; the pages are also available from the command palette:
   **Spring Boot**, **Spring Boot Runtime**, **New Spring Boot Project**.
2. Open the **Spring Boot** sidebar page, select an application and click **Run** (or use the
   toolbar **Spring Boot: Run** button). Output opens in a terminal tab.
3. Click **Open** to open the application URL, or open **Spring Boot Runtime** and click
   **Refresh** to read Actuator data.
4. Open `application.properties` or `application.yml` and start typing, for example `server.` or
   `spring.datasource.`.

## Settings

| Setting | Default | Purpose |
| --- | --- | --- |
| `mavenCommand` | empty | Command used instead of the Maven wrapper or `mvn`, for example `mvn -o`. |
| `gradleCommand` | empty | Command used instead of the Gradle wrapper or `gradle`, for example `gradle --offline`. |
| `defaultProfiles` | empty | Comma-separated profiles used when the run form selects none. |
| `defaultArgs` | empty | `--key=value` arguments appended when the run form leaves arguments empty. |
| `actuatorUrl` | empty | Actuator base URL override. When empty it is derived from `server.port`, `management.server.port`, context paths and the management base path. |
| `actuatorToken` | unset | Secret bearer token sent in the `Authorization` header to Actuator. Stored by Winc's credential store. |
| `initializrUrl` | `https://start.spring.io` | Spring Initializr server used by the New Spring Boot Project page. |

Run profiles and arguments are validated before use: profiles must be simple names, arguments must
be `--key=value` (or `--flag`) using letters, digits and `. _ - : / , @ + -`. Profiles are passed
through the official Spring Boot Maven/Gradle properties rather than shell interpolation.

## Permissions

| Permission | Why it is needed |
| --- | --- |
| `process` for `${plugin:dir}/.winc-bin/winc-spring-boot` and `.exe` | Runs the plugin binary itself. |
| `process` for `sh` and `powershell` | Starts Maven/Gradle in a Winc terminal. On macOS/Linux the command is passed as an argv array to `sh -c 'exec "$@"'`; on Windows to PowerShell with arguments encoded as JSON in an environment variable, so user input is never interpolated into a script. |
| `file` with scope `all` | Reads workspace build/configuration files, follows changed project files, and writes the folder chosen in the New Spring Boot Project page (the folder may be outside the open workspace). |

## Data handling

- The plugin reads project files on the local machine (`pom.xml`, Gradle build files, sources for
  `@SpringBootApplication`, and `application*.properties`/`.yml`/`.yaml`). Nothing is uploaded.
- **Spring Initializr**: loading metadata, generating a project, **Explore in Browser** and
  **Download ZIP** contact the configured Initializr server (by default `https://start.spring.io`).
  The form fields and selected dependencies are sent as query parameters. No telemetry is sent.
- **Actuator**: **Refresh** sends HTTP GET requests to the configured Actuator base URL. The default
  is derived from the project and points at `127.0.0.1`; a custom URL or token is only used when
  you configure it. The token is read from Winc's credential store and sent as an `Authorization`
  header. Response data is kept in memory only; sensitive keys are masked before display.
- Generated project files are written only under the parent folder shown on the page, and existing
  target folders are never overwritten.
- The plugin stores no data on disk.

## Limitations

- Local workspaces only; SSH-remote workspaces are not supported by this release.
- Actuator endpoints protected by mechanisms other than a bearer/basic `Authorization` header need
  the URL to be reachable with that token, or manual inspection with your own tools.
- YAML configuration completion supports maps and nested keys; anchors, aliases, flow collections
  and multi-document profile activation are read only as far as the flat-key resolver needs.
- Spring Boot configuration metadata comes from Spring Boot 3.5.16 and Spring Cloud 2025.0.3;
  project metadata files extend it per workspace.

## Development

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release
```

To try a local build in Winc, copy `target/release/winc-spring-boot` (`.exe` on Windows) to
`.winc-bin/winc-spring-boot` in this folder and load the folder with **Settings → Plugins → Add
Plugin → Load Development Plugin**.

Release builds are produced by the repository's **Release** workflow for macOS, Linux and Windows
on arm64 and x64. After the release assets exist, `main.binaries` in `plugin.json` carries their
URLs, byte sizes and SHA-256 digests.

## Credits and license

MIT. Configuration metadata is adapted from
[arnaud-ritti/openidea-plugins](https://github.com/arnaud-ritti/openidea-plugins); see
`THIRD_PARTY_NOTICES.md`. The Winc protocol is used through the official `winc-plugin` crate.
