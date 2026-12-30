# Winc Spring Boot Tools

[![CI](https://github.com/wrm244/winc-spring-boot/actions/workflows/ci.yml/badge.svg)](https://github.com/wrm244/winc-spring-boot/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

[English](README.md) · **简体中文**

本仓库托管 **Spring Boot Tools**（插件 ID：`spring.boot`）——一款使用 Rust 编写的原生
[Winc](https://winc.si) 代码插件，为 Spring Boot 开发与运维提供一体化支持。

## 插件功能概览

- **服务发现与生命周期管理**：自动发现 Maven 和 Gradle 的 Spring Boot 应用（单模块与多模块），
  在精简服务面板中提供运行、停止、重启、构建、测试以及双击启动。
- **运行配置**：每个配置拥有独立编辑器页面，支持左侧配置列表、Profiles、VM 选项、程序实参、
  JRE 选择、实时命令预览、「取消 / 应用 / 确定」草稿操作以及工作区级持久化保存。
- **Actuator 运行时监控**：读取 10 个 Actuator 端点并归入 6 个可筛选标签页，支持自动推导 URL、
  通过 Winc 凭据库读取 Token 以及敏感信息脱敏。
- **Spring Initializr 集成**：按元数据和 Starter 依赖生成项目，具备安全解压与防覆盖保护。
- **配置补全**：在 `application*.properties` 与 YAML 文件中补全配置键值，结合内置 Spring
  Boot/Spring Cloud 元数据与项目元数据。
- **其他增强**：提供 properties、YAML、Java、Kotlin 代码片段，配置文件图标，以及英语与简体中文界面。

详细安装说明、使用指南、设置项与权限说明请参阅：

- [English documentation](plugins/spring-boot/README.md)
- [简体中文文档](plugins/spring-boot/README.zh-CN.md)
- [更新日志](plugins/spring-boot/CHANGELOG.md)

## 发布产物

[Releases](https://github.com/wrm244/winc-spring-boot/releases) 页面为六个目标平台提供预编译二进制：

`macos-arm64` · `macos-x64` · `linux-arm64` · `linux-x64` · `windows-arm64` · `windows-x64`

每个平台压缩包根目录仅包含对应的可执行文件，并通过 `SHA256SUMS` 以及
`plugins/spring-boot/plugin.json` 中 `main.binaries` 的 `url` / `size` / `sha256` 进行校验。

## 仓库目录结构

```text
plugins/spring-boot/   # 插件目录：plugin.json、Cargo.toml、Rust 源码、locales、icons、snippets、data
.github/workflows/     # ci.yml（格式、Clippy、测试）与 release.yml（六平台交叉构建与发布）
LICENSE                # MIT 开源许可证
```

## 本地开发

```sh
cd plugins/spring-boot
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
winc plugin check .
```

在 Winc 中调试本地构建：将 `target/release/winc-spring-boot`（Windows 下为 `.exe`）复制到
`plugins/spring-boot/.winc-bin/` 下，然后在 **设置 → 插件 → 添加插件 → 加载开发插件** 中选择
`plugins/spring-boot` 目录。

## 发布流程

1. 更新 `plugins/spring-boot/Cargo.toml` 与 `plugins/spring-boot/plugin.json` 中的 `version`，
   并补充 `plugins/spring-boot/CHANGELOG.md`。
2. 推送提交到 `main`，并推送形如 `v0.2.1` 的 `v*` 标签以触发 **Release** 工作流。
3. 待六个平台 ZIP 与 `SHA256SUMS` 发布完成后，下载核对，将精确的 URL、字节大小和 SHA-256 写入
   `plugins/spring-boot/plugin.json` 的 `main.binaries`。
4. 提交并推送 `main`，确认 `winc plugin check plugins/spring-boot` 输出零错误零警告，然后向
   [DEEIX-AI/winc-registry](https://github.com/DEEIX-AI/winc-registry) 提交或更新插件注册表，
   指向新的提交 SHA。

## 开源许可

MIT — 详见 [LICENSE](LICENSE) 与
[THIRD_PARTY_NOTICES.md](plugins/spring-boot/THIRD_PARTY_NOTICES.md)。
