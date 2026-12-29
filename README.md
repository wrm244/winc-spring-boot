# Winc Spring Boot Tools

A native [Winc](https://winc.si) code plugin that brings Spring Boot workflows to the editor:

- discover Spring Boot applications in the workspace and start, stop or restart them with profiles and arguments;
- inspect a running application through Spring Boot Actuator (overview, beans, mappings, configuration, health, loggers);
- generate new projects from Spring Initializr;
- complete Spring Boot configuration keys and values in `application*.properties`, `application*.yml` and `application*.yaml`;
- provide Spring Boot snippets and file icons.

The plugin is written in Rust as a code plugin for Winc 0.4.0 and later. It follows the [Winc plugin specification](https://github.com/DEEIX-AI/winc-registry/blob/main/docs/plugins/README.md).

## Repository layout

```text
plugins/spring-boot/   # the plugin: manifest, Rust sources, locales, icons, snippets, data
.github/workflows/     # CI and cross-platform release builds
```

See [`plugins/spring-boot/README.md`](plugins/spring-boot/README.md) for features, requirements, settings, permissions and data handling.

## Development

```sh
cd plugins/spring-boot
cargo test
cargo build --release
```

Run `cargo fmt --all --check` and `cargo clippy --all-targets -- -D warnings` before sending a change.

To try the development build in Winc, copy the built binary to `.winc-bin/winc-spring-boot` inside `plugins/spring-boot/` and load that folder with **Settings → Plugins → Add Plugin → Load Development Plugin**.

## Release

1. Update the version in `plugins/spring-boot/Cargo.toml`, `plugin.json` and `CHANGELOG.md`.
2. Tag a commit `vX.Y.Z` and push the tag. The **Release** workflow builds the six platform binaries and publishes them as GitHub release assets.
3. Update `main.binaries` in `plugins/spring-boot/plugin.json` with the release asset URLs, sizes and SHA-256 digests, then commit.
4. Register or update the plugin in [Winc Registry](https://github.com/DEEIX-AI/winc-registry).

## License

MIT. See [`LICENSE`](LICENSE) and [`plugins/spring-boot/THIRD_PARTY_NOTICES.md`](plugins/spring-boot/THIRD_PARTY_NOTICES.md).
