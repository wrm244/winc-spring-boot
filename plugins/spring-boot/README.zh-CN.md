# Spring Boot Tools

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](https://github.com/wrm244/winc-spring-boot/blob/main/LICENSE)
![Winc](https://img.shields.io/badge/Winc-%3E%3D0.4.0-blue)
![Platforms](https://img.shields.io/badge/platforms-macOS%20%7C%20Linux%20%7C%20Windows-lightgrey)

[English](README.md) · **简体中文**

Spring Boot Tools 是一款用 Rust 编写的原生 [Winc](https://winc.si) 代码插件，覆盖 Spring Boot
应用的本地开发全流程：工程发现、运行配置（Profile、JVM 参数与程序实参）、Actuator 运行时监控、
Spring Initializr 项目生成以及配置文件智能补全。

- **插件 ID**：`spring.boot`
- **源码与问题反馈**：https://github.com/wrm244/winc-spring-boot
- **开源许可**：MIT

## 功能特性

### 服务列表与运行配置

- **自动发现** Maven（含多模块聚合工程）与 Gradle（Groovy / Kotlin DSL）项目中的 Spring Boot 应用。
- **精简服务列表**（位于 `panel` 面板视图，也可通过侧边栏和顶部工具栏按钮打开）：
  - 支持运行、停止、重启、构建（`package` / `build -x test`）和测试。
  - **双击服务**即可按当前保存的配置直接启动。
  - 一键在浏览器打开应用地址、定位主类源码、切换到对应的运行终端标签页。
- **独立运行配置编辑页**（每个配置通过 `.springrun` 文件页在编辑器区拥有独立标签页）：
  - 左侧为默认配置与自定义配置列表，支持点击切换与高亮。
  - 右侧表单包含：名称、存储为项目文件、主类、VM 选项、程序实参、活动 Profiles、JRE 及运行选项。
  - 实时命令预览与带颜色的进程状态提示。
  - 草稿语义：**取消** 放弃未保存修改；**应用** 保存并继续编辑；**确定** 保存并刷新服务列表。
  - **新建**、**删除**、**恢复默认** 均在当前页原地完成，不额外弹出新标签页。
- **配置持久化**：已保存参数与自定义配置写入 `<工作区>/.winc/spring-boot/run-configurations.json`，
  即使 Winc 回收并重启插件进程也不会丢失。
- **生命周期跟踪**：监控插件创建的终端，识别 Spring Boot 启动横幅、监听端口与致命启动错误，
  并根据终端退出事件同步运行/停止状态。

### Actuator 运行时监控

并发读取 **10 个 Actuator 端点**，聚合展示在 **6 个支持筛选的标签页**中：

| 标签页 | 对应端点 | 展示内容 |
| --- | --- | --- |
| 概览（Overview） | `info`、`health`、`conditions`、`scheduledtasks`、`caches` | 应用信息、运行状态、自动配置条件统计与缓存 |
| Beans | `beans` | Spring Bean 名称、类型与作用域 |
| 映射（Mappings） | `mappings` | HTTP 请求映射与处理方法 |
| 配置（Configuration） | `env`、`configprops`、`conditions` | 属性源、配置属性与自动配置报告 |
| 健康（Health） | `health` | 总体与组件健康指标 |
| 日志（Loggers） | `loggers` | 日志记录器的配置级别与生效级别 |

- 根据 `server.port`、`management.server.port`、`server.servlet.context-path`、
  `management.server.servlet.context-path` 和 `management.endpoints.web.base-path`（结合生效 Profile）
  自动推导 Actuator 地址。
- 支持 `actuatorUrl` 手动覆盖地址，并通过 `actuatorToken` 从 Winc 凭据库读取 Bearer Token。
- **敏感信息脱敏**：在展示或缓存前对密码、密钥、Token、凭据、URL 用户信息及命令行参数进行脱敏。
- **只读访问**：仅发送 HTTP `GET` 请求，不修改远端应用状态。

### Spring Initializr 项目生成

- 从 `https://start.spring.io`（或自定义 Initializr 服务）的 `/metadata/client` 拉取可用版本与依赖元数据。
- 支持选择 Maven 或 Gradle 构建类型（含 Initializr 服务提供的 Groovy DSL / Kotlin DSL 选项）、
  打包方式、Java 版本、Spring Boot 版本、坐标与包名，并可按分类或 ID 挑选 Starter 依赖。
  生成的项目源码语言为 Java。
- 下载 `starter.zip` 并安全解压至 `<父目录>/<artifact>`：
  - 目标目录已存在时拒绝覆盖。
  - 拒绝压缩包路径穿越（`..`）、绝对路径与符号链接条目，限制解压总大小。
  - 保留包装脚本（`mvnw`、`gradlew`）的可执行权限。
- 生成完成后可直接在 Winc 中打开新项目目录。

### 配置补全与代码片段

- 在 `application.properties`、`application.yml`、`application.yaml`（以及 `application-*` /
  `bootstrap*` 变体）中提供键与值补全，支持手动触发或输入 `.` 触发：
  - Properties：键名补全与值补全（枚举值、布尔值等提示）。
  - YAML：层级嵌套路径补全、点分隔前缀补全与值补全。
  - 元数据来源优先级：项目内 `META-INF/spring-configuration-metadata.json`、
    `META-INF/additional-spring-configuration-metadata.json`，其次为内置元数据目录
    （Spring Boot `3.5.16` 与 Spring Cloud `2025.0.3`，约 3,800 项配置，含类型、说明与弃用信息）。
  - 已弃用的配置项会提示弃用说明及可用的替代键。
- 为 `properties`、`yaml`、`java` 和 `kotlin` 提供常用代码片段（Snippets）。
- 为 `application.properties`、`application.yml`、`application.yaml` 及对应的 `bootstrap.*` 配置文件提供专用图标。
- **多语言界面**：内置英语（`en-US`）与简体中文（`zh-CN`）。

## 环境要求

- **Winc** `0.4.0` 或更高版本。
- 与项目 Spring Boot 版本匹配的 **JDK**（Spring Boot 3 需要 JDK 17+，Spring Boot 4 需要 JDK 21+）。
- `PATH` 中可用的 **Maven** 或 **Gradle**，或在项目中提交的 Wrapper 脚本。插件会从模块目录向上
  查找到工作区根目录，优先使用 `mvnw` / `mvnw.cmd` 或 `gradlew` / `gradlew.bat`。
- 使用运行时页面需要在项目中引入 **Spring Boot Actuator** 并暴露相应 Web 端点，例如：

  ```properties
  management.endpoints.web.exposure.include=health,info,beans,mappings,env,configprops,conditions,loggers,scheduledtasks,caches
  ```

## 安装方式

1. **通过 Winc 插件市场安装**（上架后）：打开 **设置 → 插件**，搜索 **Spring Boot Tools** 点击安装。
2. **通过 Release ZIP 安装**：从 [GitHub Releases](https://github.com/wrm244/winc-spring-boot/releases)
   下载对应平台的 `spring-boot-<platform>.zip`，在 **设置 → 插件 → 添加插件** 中导入。Winc 会依据
   `main.binaries` 自动下载并校验对应平台的二进制文件。
3. **本地开发构建**：
   ```sh
   cargo build --release
   mkdir -p .winc-bin
   cp target/release/winc-spring-boot .winc-bin/winc-spring-boot   # Windows 下为 .exe
   ```
   然后在 **设置 → 插件 → 添加插件 → 加载开发插件** 中选择本插件目录。

## 使用指南

### 工程发现规则

服务列表仅展示可独立启动的 Spring Boot 模块：

- **Maven**：跳过 `<packaging>pom</packaging>` 聚合 POM；没有主类的模块（公共库、工具模块）不会
  出现在列表中。显示名称会解析 `${project.artifactId}` 等 `${project.*}` 与 `<properties>`
  属性（含父 POM 继承）。
- **主类识别顺序**：
  1. `pom.xml` 中的 `<start-class>` 属性或 `spring-boot-maven-plugin` 的 `<configuration><mainClass>`。
  2. 标注 `@SpringBootApplication`、`@SpringBootConfiguration` 或 `@EnableAutoConfiguration` 的类。
  3. 委托调用 `*.run(...)` 启动器的 Java/Kotlin `main` 方法（兼容自定义启动封装，不绑定特定框架名称）。
- **Gradle**：根据模块相对 Gradle 根工程的路径推导 `:module:bootRun` 任务路径。

Wrapper 查找从模块目录向上最多搜索 8 层目录（到达用户主目录即停止）；未找到 Wrapper 时在模块目录
下使用系统构建工具运行。

### 运行命令拼装规则

当运行配置未填写活动 Profile 或程序实参时，会回退使用全局设置中的 `defaultProfiles` 与 `defaultArgs`。
输入校验规则：

- **Profiles**：逗号分隔的每个名称须匹配 `^[A-Za-z0-9][A-Za-z0-9._-]*$`，最多 32 个。
- **程序实参**：按 POSIX Shell 引号规则分词（shlex），最多 64 个参数项，每项长度不超过 512 字符且
  以 `--` 开头；参数键须匹配 `^[A-Za-z][A-Za-z0-9._-]*$`，值须匹配 `^[A-Za-z0-9._:/,@+\-]*$`。
  程序实参中不允许传递 `--spring.profiles.active`，请统一在「活动 profiles」字段中指定。

| 操作 | Maven | Gradle |
| --- | --- | --- |
| 启动命令前缀 | `./mvnw -B -ntp`（子模块相对 Wrapper 根目录附加 `-f <module>/pom.xml`），无 Wrapper 时为模块目录下的 `mvn -B -ntp` | 根目录 `./gradlew` 或模块目录 `gradle` |
| 运行任务 | `spring-boot:run` | `--console=plain :<module>:bootRun` |
| Profiles | `-Dspring-boot.run.profiles=a,b` | 通过 `--args` 传递 `--spring.profiles.active=a,b` |
| VM 选项 | `-Dspring-boot.run.jvmArguments=...` | 注入子 JVM 环境变量 `JAVA_TOOL_OPTIONS` |
| 程序实参 | `-Dspring-boot.run.arguments=...` | `--args="..."` |
| 构建 | `package -DskipTests` | `--console=plain :<module>:build -x test` |
| 测试 | `test` | `--console=plain :<module>:test` |

如果在运行配置中指定了 **JRE** 路径，插件会为该子进程设置 `JAVA_HOME` 并把 `$JAVA_HOME/bin`
前置到 `PATH`。

为防止命令注入，用户输入不会拼接到 Shell 字符串中：macOS/Linux 通过
`sh -c 'exec "$@"' sh <program> <args...>` 启动；Windows 使用 PowerShell 包装脚本，从环境变量
读取 JSON 编码的参数列表后执行。

## 插件设置

| 配置键 | 类型 | 默认值 | 说明 |
| --- | --- | --- | --- |
| `mavenCommand` | string | `""` | 自定义 Maven 命令（如 `mvn -o`），设置后替代 Wrapper 自动检测。 |
| `gradleCommand` | string | `""` | 自定义 Gradle 命令（如 `gradle --offline`），设置后替代 Wrapper 自动检测。 |
| `defaultProfiles` | string | `""` | 逗号分隔的默认 Profile；当运行配置未填写活动 Profile 时使用。 |
| `defaultArgs` | string | `""` | 默认程序参数（`--key=value` 或 `--flag`）；当运行配置未填写程序实参时附加。 |
| `actuatorUrl` | string | `""` | Actuator 基础地址覆盖（如 `http://127.0.0.1:8080/actuator`）；留空时根据项目配置推导。 |
| `actuatorToken` | secret | 未设置 | 请求 Actuator 时发送的 Bearer Token（以 `Bearer ` 或 `Basic ` 开头时原样发送）。保存在 Winc 凭据库中。 |
| `initializrUrl` | string | `https://start.spring.io` | 项目生成页面使用的 Spring Initializr 服务地址。 |

## 文件写入与隐私说明

| 位置 | 内容 | 生命周期 |
| --- | --- | --- |
| `<工作区>/.winc/spring-boot/run-configurations.json` | 当前工作区已保存的运行配置与自定义配置定义 | 持久保存（删除此文件可重置全部运行配置） |
| `<工作区>/.winc/run-configurations/<名称>.json` | 勾选「存储为项目文件」时导出的配置文件 | 持久保存 |
| 系统临时目录（`$TMPDIR/winc-spring-boot/` 或 `%TEMP%\winc-spring-boot\`） | 用于打开编辑器标签页的 `.springrun` 描述文件（以及未打开工作区时的临时状态） | 临时文件 |
| `<父目录>/<artifact>/` | Spring Initializr 生成的工程文件 | 持久保存；绝不覆盖已有目录 |

- **无遥测上传**：项目源码与构建文件仅在本地读取，不会上传。
- **Spring Initializr**：仅向你配置的 `initializrUrl` 发起元数据与 `starter.zip` 下载请求；
  「在浏览器中打开」仅在本地浏览器打开链接。
- **Actuator**：仅向配置或推导出的基础地址（默认 `127.0.0.1`）发送 HTTP `GET` 请求；响应只驻留
  在内存中，且展示前已脱敏。
- 如果不希望将本地运行配置提交到版本库，可将 `.winc/` 加入 `.gitignore`。

## 权限说明

| 权限 | 用途 |
| --- | --- |
| `${plugin:dir}/.winc-bin/winc-spring-boot`（及 `.exe`）的 `process` | 运行插件自身二进制。 |
| `sh`、`powershell` 的 `process` | 在 Winc 终端启动 Maven/Gradle，避免将用户输入插入 Shell 脚本。 |
| `file`（`scope: "all"`） | 读取 `pom.xml`、Gradle 脚本、Java/Kotlin 源码、`application*` / `bootstrap*` 配置及元数据文件；写入 `.winc/` 运行配置、临时 `.springrun` 描述文件，以及在用户指定目录生成 Initializr 工程。 |

## 已知限制

- 仅支持**本地工作区**；Winc `0.4.0` 代码插件 API 不支持 SSH 远程工作区。
- 运行配置编辑器以**编辑器标签页**（`.springrun` 文件页）形式打开，而非模态弹窗。Winc 暂未提供
  关闭编辑器标签页的插件 API，因此点击「取消」仅放弃未保存修改，不会自动关闭标签页。
- 「执行“更新”操作时」与「窗口失去焦点时」选项会保存为配置元数据，插件目前不会执行热替换或窗口
  失焦自动重启。
- YAML 补全面向常规映射结构与点分隔键；复杂锚点、别名与流式集合超出轻量解析器的处理范围。
- 除 `Authorization: Bearer` / `Basic` 之外的 Actuator 鉴权方式（如会话登录、自定义 OAuth2 流程）
  暂不支持。

## 开发与架构

源码按领域分层组织（Rust Cargo 包位于本目录）：

```text
src/
  main.rs            # 进程入口、JSON-RPC 消息循环与多语言资源
  lib.rs             # 模块导出
  host.rs            # Winc 宿主 JSON-RPC 接口封装
  springboot/        # 工程发现、POM/Gradle 解析、配置优先级与启动命令规划
  runtime/           # Actuator HTTP 客户端、JSON 归一化与敏感信息脱敏
  initializr/        # Initializr 元数据、表单校验与安全解压
  properties/        # 配置元数据目录、Properties/YAML 解析与补全引擎
  plugin/            # Winc Handler 实现、进程状态管理与页面控制器
  ui/                # 声明式页面节点构建器
data/                # 内置配置元数据目录
locales/             # en-US 与 zh-CN 语言包
icons/, snippets/    # 图标与代码片段资源
tests/               # 基于模拟宿主的 JSON-RPC 端到端集成测试
```

常用命令：

```sh
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
winc plugin check .
```

## 许可与致谢

本项目基于 [MIT License](LICENSE) 开源。

- 内置 Spring Boot 配置元数据整理改编自
  [arnaud-ritti/openidea-plugins](https://github.com/arnaud-ritti/openidea-plugins)（MIT），
  详见 [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md)。
- JSON-RPC 协议通信使用官方 `winc-plugin` crate（
  [DEEIX-AI/winc-plugins](https://github.com/DEEIX-AI/winc-plugins)）。
- Spring Boot 与 Spring Initializr 为 Broadcom Inc. 或其关联公司的商标。本项目为独立社区插件，
  与 Broadcom 无隶属或官方背书关系。
