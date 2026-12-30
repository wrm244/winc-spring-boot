# Winc Spring Boot Tools

[![CI](https://github.com/wrm244/winc-spring-boot/actions/workflows/ci.yml/badge.svg)](https://github.com/wrm244/winc-spring-boot/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

**English** · [简体中文](README.zh-CN.md)

This repository hosts **Spring Boot Tools** (`spring.boot`), a native Rust code plugin for
[Winc](https://winc.si) that brings Spring Boot development and operations workflows into the editor.

## Plugin overview

- **Service discovery and lifecycle management**: discovers Maven and Gradle Spring Boot
  applications (single-module and multi-module) and provides run, stop, restart, build and test
  actions from a compact services panel with double-click to run.
- **Run configurations**: per-configuration editor pages with a configuration list, profiles,
  VM options, program arguments, JRE selection, live command preview, draft Cancel/Apply/OK actions
  and per-workspace persistence.
- **Actuator runtime inspection**: reads 10 Actuator endpoints into 6 filterable tabs with automatic
  URL derivation, bearer-token support from Winc's credential store and secret masking.
- **Spring Initializr integration**: generates projects with configurable metadata and starters,
  with safe ZIP extraction and overwrite protection.
- **Configuration completion**: completes keys and values in `application*.properties` and YAML
  files using bundled Spring Boot/Spring Cloud metadata plus project metadata overlays.
- **Extras**: snippets for properties, YAML, Java and Kotlin; file icons; English and Simplified
  Chinese localization.

For installation, usage details, settings and permissions, see:

- [English documentation](plugins/spring-boot/README.md)
- [简体中文文档](plugins/spring-boot/README.zh-CN.md)
- [Changelog](plugins/spring-boot/CHANGELOG.md)

## Releases

Prebuilt binaries for six targets are published on the
[Releases](https://github.com/wrm244/winc-spring-boot/releases) page:

`macos-arm64` · `macos-x64` · `linux-arm64` · `linux-x64` · `windows-arm64` · `windows-x64`

Each release archive contains only the platform binary at its root, verified by `SHA256SUMS` and
by the `url` / `size` / `sha256` entries in `plugins/spring-boot/plugin.json` under `main.binaries`.

## Repository layout

```text
plugins/spring-boot/   # Plugin package: plugin.json, Cargo.toml, Rust sources, locales, icons, snippets, data
.github/workflows/     # ci.yml (fmt/clippy/tests) and release.yml (six-target cross-builds and release)
LICENSE                # MIT license
```

## Development

```sh
cd plugins/spring-boot
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
winc plugin check .
```

To load a local build in Winc, copy `target/release/winc-spring-boot` (`.exe` on Windows) into
`.winc-bin/` inside `plugins/spring-boot/`, then load the folder through
**Settings → Plugins → Add Plugin → Load Development Plugin**.

## Publishing a release

1. Bump `version` in `plugins/spring-boot/Cargo.toml` and `plugins/spring-boot/plugin.json`, and
   update `plugins/spring-boot/CHANGELOG.md`.
2. Push the commit to `main` and push a tag matching `v*` (for example `v0.2.1`) to trigger the
   **Release** workflow.
3. Once all six platform ZIPs and `SHA256SUMS` are published, download and verify them, then update
   `main.binaries` in `plugins/spring-boot/plugin.json` with exact URLs, byte sizes and SHA-256 digests.
4. Commit and push `main`, verify `winc plugin check plugins/spring-boot` reports zero errors and
   zero warnings, then submit or update the registration entry in
   [DEEIX-AI/winc-registry](https://github.com/DEEIX-AI/winc-registry) referencing the new commit SHA.

## License

MIT — see [LICENSE](LICENSE) and
[THIRD_PARTY_NOTICES.md](plugins/spring-boot/THIRD_PARTY_NOTICES.md).
