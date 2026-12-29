# Spring Boot Tools for Winc

为 [Winc](https://winc.si) 提供 Spring Boot 工作流：发现工作区中的 Spring Boot 应用，按指定
Profile 和参数启动服务，通过 Actuator 查看运行中应用的状态，使用 Spring Initializr 生成项目，
并为 `application*.properties` 与 `application*.yml`/`yaml` 提供配置补全。

## 功能

- **Spring Boot 面板**（侧栏页面与工具栏按钮）：列出 Maven 和 Gradle 的 Spring Boot 应用
  （包括多模块工程中的模块）。支持启动、停止、重启、构建、测试，打开主类或应用地址，选择
  配置文件发现的 Profile、填写额外 Profile 和 `--key=value` 参数，并预览实际执行的
  Maven/Gradle 命令。
- **运行状态与输出**：跟踪插件打开的终端，识别启动成功、监听端口和启动失败原因，并在面板中
  显示最新日志。
- **Runtime 页面**：从本机 Actuator（或配置的地址）读取概览、Beans、请求映射、配置属性源、
  健康组件、日志级别、计划任务和缓存。表格支持筛选；密码、令牌、密钥和 URL 凭据在显示前
  会被遮盖。
- **新建 Spring Boot 项目**：从 Spring Initializr 加载元数据，填写项目信息，按分类或 ID 选择
  依赖，生成项目到指定父目录，并在 Winc 中打开生成结果。
- **配置补全**：基于内置 Spring Boot/Spring Cloud 配置元数据以及项目内的
  `spring-configuration-metadata.json`、`additional-spring-configuration-metadata.json`，
  补全配置键和值，已弃用的键会说明替代项。
- **代码片段与图标**：为 properties、YAML、Java、Kotlin 提供 Spring Boot 片段，并为常见
  `application`/`bootstrap` 配置文件提供图标。

## 环境要求

- Winc 0.4.0 或更高版本。
- 项目使用的构建工具需要 JDK 与 Maven 或 Gradle。存在 `mvnw`/`mvnw.cmd` 或
  `gradlew`/`gradlew.bat` 时优先使用 Wrapper。
- Runtime 页面需要应用引入 Spring Boot Actuator，并暴露需要读取的端点，例如：

  ```properties
  management.endpoints.web.exposure.include=health,info,beans,mappings,env,configprops,conditions,loggers,scheduledtasks,caches
  ```

## 快速开始

1. 在 Winc 中打开 Spring Boot 项目目录。侧栏和插件工具栏会出现 Spring Boot 按钮；也可以在
   命令面板搜索 **Spring Boot**、**Spring Boot Runtime**、**新建 Spring Boot 项目**。
2. 打开 **Spring Boot** 侧栏页面，选择应用后点击 **运行**（或工具栏的 **Spring Boot：运行**），
   输出会在终端标签中打开。
3. 点击 **打开** 打开应用地址；或打开 **Spring Boot Runtime** 页面点击 **刷新** 读取 Actuator。
4. 打开 `application.properties` 或 `application.yml`，输入 `server.`、`spring.datasource.` 等
   即可获得补全。

## 设置

| 设置 | 默认值 | 作用 |
| --- | --- | --- |
| `mavenCommand` | 空 | 替代 Maven Wrapper 或 `mvn` 的命令，例如 `mvn -o`。 |
| `gradleCommand` | 空 | 替代 Gradle Wrapper 或 `gradle` 的命令，例如 `gradle --offline`。 |
| `defaultProfiles` | 空 | 运行表单未选择 Profile 时使用的默认 Profile，逗号分隔。 |
| `defaultArgs` | 空 | 运行表单未填写参数时附加的 `--key=value` 参数。 |
| `actuatorUrl` | 空 | Actuator 基础地址。留空时根据 `server.port`、`management.server.port`、上下文路径和管理基础路径推导。 |
| `actuatorToken` | 未设置 | 可选的 Bearer Token，通过 `Authorization` 请求头发送给 Actuator；保存在 Winc 凭据库中。 |
| `initializrUrl` | `https://start.spring.io` | 新建项目页面使用的 Spring Initializr 服务器。 |

Profile 仅允许简单名称；应用参数必须为 `--key=value`（或 `--flag`），字符范围限定为字母、数字和
`. _ - : / , @ + -`。Profile 通过 Spring Boot Maven/Gradle 官方属性传递，不经过 shell 拼接。

## 权限

| 权限 | 用途 |
| --- | --- |
| `${plugin:dir}/.winc-bin/winc-spring-boot`（及 `.exe`）的 `process` | 运行插件自身二进制。 |
| `sh`、`powershell` 的 `process` | 在 Winc 终端中启动 Maven/Gradle。macOS/Linux 以 argv 传给 `sh -c 'exec "$@"'`；Windows 使用 PowerShell，并把参数以 JSON 放入环境变量，用户输入不会拼接到脚本中。 |
| 范围为 `all` 的 `file` | 读取工作区构建/配置文件、监听项目文件变化，以及在新建项目页面写入所选父目录（可能位于工作区之外）。 |

## 数据处理

- 插件只读取本机项目文件（`pom.xml`、Gradle 构建文件、包含 `@SpringBootApplication` 的源码、
  `application*.properties`/`.yml`/`.yaml`），不上传任何项目内容。
- **Spring Initializr**：加载元数据、生成项目、**在浏览器中打开** 和 **下载 ZIP** 会访问配置的
  Initializr 服务器（默认 `https://start.spring.io`），并发送表单字段和所选依赖作为查询参数；
  不发送遥测。
- **Actuator**：**刷新** 会向配置的 Actuator 地址发送 HTTP GET 请求，默认根据项目配置推导并
  指向 `127.0.0.1`；只有手动配置时才会使用自定义地址或 Token。Token 从 Winc 凭据库读取并作为
  `Authorization` 请求头发送。响应只保存在内存中，敏感键在显示前会被遮盖。
- 生成的项目文件只写入页面显示的父目录，且不会覆盖已存在的目标目录。
- 插件不向磁盘写入自身状态。

## 已知限制

- 仅支持本地工作区，暂不支持 SSH 远程工作区。
- 除 Bearer/Basic `Authorization` 头之外的鉴权方式需要自行保证 Actuator 可达。
- YAML 补全面向普通映射与嵌套键；锚点、别名、流式集合和多文档 Profile 激活仅按扁平键解析所需
  的范围处理。
- 内置配置元数据来自 Spring Boot 3.5.16 与 Spring Cloud 2025.0.3；项目内的元数据文件可扩展。

## 开发

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release
```

本地调试时，将 `target/release/winc-spring-boot`（Windows 为 `.exe`）复制到本目录的
`.winc-bin/winc-spring-boot`，然后在 **设置 → 插件 → 添加插件 → 加载开发插件** 中选择本目录。

发布由仓库的 **Release** 工作流为 macOS、Linux、Windows 的 arm64 与 x64 构建产物，并把地址、
大小与 SHA-256 写入 `plugin.json` 的 `main.binaries`。

## 致谢与许可

MIT 许可。配置元数据改编自
[arnaud-ritti/openidea-plugins](https://github.com/arnaud-ritti/openidea-plugins)，详见
`THIRD_PARTY_NOTICES.md`。Winc 协议通过官方 `winc-plugin` crate 接入。
