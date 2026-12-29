//! Test support: a small fake Winc host speaking the plugin protocol, plus a local HTTP server.

#![allow(dead_code)]

use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

fn write_frame(writer: &mut impl Write, value: &Value) -> std::io::Result<()> {
    let body = serde_json::to_vec(value).unwrap();
    write!(writer, "Content-Length: {}\r\n\r\n", body.len())?;
    writer.write_all(&body)?;
    writer.flush()
}

fn read_frame(reader: &mut impl BufRead) -> Option<Value> {
    let mut length = None;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).ok()? == 0 {
            return None;
        }
        if line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((name, value)) = line.trim().split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            length = Some(value.trim().parse::<usize>().ok()?);
        }
    }
    let mut body = vec![0u8; length?];
    reader.read_exact(&mut body).ok()?;
    serde_json::from_slice(&body).ok()
}

#[derive(Clone, Default)]
pub struct TerminalReply {
    pub output: String,
    pub exit: Option<Value>,
}

struct Inner {
    scripted_inputs: std::collections::VecDeque<Option<String>>,
    scripted_picks: std::collections::VecDeque<usize>,
    terminal_outputs: HashMap<u64, TerminalReply>,
    default_terminal_output: Option<TerminalReply>,
    secret: Option<String>,
    pick_index: usize,
    open_folder_error: Option<String>,
    next_terminal: u64,
    requests: Vec<(String, Value)>,
    messages: Vec<Value>,
    message_cursor: usize,
    request_cursor: usize,
    watch_files: Vec<String>,
}

struct Shared {
    inner: Mutex<Inner>,
    cv: Condvar,
}

impl Shared {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

pub struct MockWinc {
    child: Child,
    stdin: Arc<Mutex<ChildStdin>>,
    shared: Arc<Shared>,
    reader: Option<JoinHandle<()>>,
}

impl MockWinc {
    pub fn spawn() -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_winc-spring-boot"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("spawn plugin binary");
        let stdin = Arc::new(Mutex::new(child.stdin.take().expect("stdin")));
        let stdout = child.stdout.take().expect("stdout");
        let shared = Arc::new(Shared {
            inner: Mutex::new(Inner {
                scripted_inputs: std::collections::VecDeque::new(),
                scripted_picks: std::collections::VecDeque::new(),
                terminal_outputs: HashMap::new(),
                default_terminal_output: None,
                secret: None,
                pick_index: 0,
                open_folder_error: None,
                next_terminal: 0,
                requests: Vec::new(),
                messages: Vec::new(),
                message_cursor: 0,
                request_cursor: 0,
                watch_files: Vec::new(),
            }),
            cv: Condvar::new(),
        });
        let thread_shared = shared.clone();
        let thread_stdin = stdin.clone();
        let reader = thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            while let Some(message) = read_frame(&mut reader) {
                if message.get("method").is_some() && message.get("id").is_some() {
                    let method = message["method"].as_str().unwrap_or_default().to_owned();
                    let params = message.get("params").cloned().unwrap_or(Value::Null);
                    let id = message["id"].clone();
                    let response = {
                        let mut inner = thread_shared.lock();
                        inner.requests.push((method.clone(), params.clone()));
                        if method == "winc/watchFiles"
                            && let Some(patterns) = params.get("patterns").and_then(Value::as_array)
                        {
                            inner.watch_files = patterns
                                .iter()
                                .filter_map(Value::as_str)
                                .map(str::to_owned)
                                .collect();
                        }
                        match method.as_str() {
                            "winc/openTerminal" => {
                                inner.next_terminal += 1;
                                let terminal = inner.next_terminal;
                                Ok(json!({"id": terminal}))
                            }
                            "winc/terminalOutput" => {
                                let terminal =
                                    params.get("id").and_then(Value::as_u64).unwrap_or(0);
                                let reply = inner
                                    .terminal_outputs
                                    .get(&terminal)
                                    .or(inner.default_terminal_output.as_ref())
                                    .cloned()
                                    .unwrap_or_default();
                                let mut value = json!({"output": reply.output, "truncated": false});
                                if let Some(exit) = reply.exit {
                                    value["exitStatus"] = exit;
                                }
                                Ok(value)
                            }
                            "winc/getSecret" => Ok(json!({"value": inner.secret})),
                            "winc/watchFiles" => Ok(json!({})),
                            "winc/openFolder" => match &inner.open_folder_error {
                                Some(error) => Err(error.clone()),
                                None => Ok(Value::Null),
                            },
                            "winc/showPick" => {
                                let index =
                                    inner.scripted_picks.pop_front().unwrap_or(inner.pick_index);
                                Ok(json!({"index": index}))
                            }
                            "winc/showInput" => {
                                let reply = inner.scripted_inputs.pop_front();
                                Ok(match reply {
                                    Some(value) => json!({"value": value}),
                                    None => json!({"value": Value::Null}),
                                })
                            }
                            "winc/killTerminal" => Ok(json!({})),
                            "winc/showPage" | "winc/showTerminal" | "winc/runCommand" => {
                                Ok(Value::Null)
                            }
                            _ => Err(format!("unexpected host request: {method}")),
                        }
                    };
                    let frame = match response {
                        Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
                        Err(detail) => json!({
                          "jsonrpc": "2.0",
                          "id": id,
                          "error": {"code": -32007, "message": detail}
                        }),
                    };
                    let mut writer = thread_stdin.lock().unwrap();
                    if write_frame(&mut *writer, &frame).is_err() {
                        break;
                    }
                    thread_shared.cv.notify_all();
                } else {
                    let mut inner = thread_shared.lock();
                    inner.messages.push(message);
                    thread_shared.cv.notify_all();
                }
            }
        });
        Self {
            child,
            stdin,
            shared,
            reader: Some(reader),
        }
    }

    pub fn send(&self, message: Value) {
        let mut writer = self.stdin.lock().unwrap();
        write_frame(&mut *writer, &message).expect("write frame to plugin");
    }

    pub fn initialize(&self, workspace: &std::path::Path, settings: Value) {
        self.send(json!({
          "jsonrpc": "2.0",
          "method": "winc/initialize",
          "params": {
            "protocol": 1,
            "version": "0.4.0",
            "capabilities": {},
            "plugin": "spring.boot",
            "locale": "en-US",
            "settings": settings,
            "workspace": {"path": workspace.to_string_lossy(), "remote": null},
            "folders": [],
            "window": 1,
            "appearance": {}
          }
        }));
    }

    pub fn notify(&self, method: &str, params: Value) {
        self.send(json!({"jsonrpc": "2.0", "method": method, "params": params}));
    }

    pub fn page_opened(&self, page: &str, tab: u64) {
        self.notify("winc/pageOpened", json!({"page": page, "tab": tab}));
    }

    pub fn click(&self, page: &str, id: &str) {
        self.click_on(page, 1, id);
    }

    pub fn click_on(&self, page: &str, tab: u64, id: &str) {
        self.notify("winc/click", json!({"page": page, "tab": tab, "id": id}));
    }

    pub fn click_item(&self, page: &str, id: &str, item: &str) {
        self.notify(
            "winc/click",
            json!({"page": page, "tab": 1, "id": id, "item": item}),
        );
    }

    pub fn change(&self, page: &str, id: &str, value: Value) {
        self.change_on(page, 1, id, value);
    }

    pub fn change_on(&self, page: &str, tab: u64, id: &str, value: Value) {
        self.notify(
            "winc/change",
            json!({"page": page, "tab": tab, "id": id, "property": "value", "value": value}),
        );
    }

    pub fn input_on(&self, page: &str, tab: u64, id: &str, value: &str) {
        self.notify(
            "winc/input",
            json!({"page": page, "tab": tab, "id": id, "value": value}),
        );
    }

    pub fn input(&self, page: &str, id: &str, value: &str) {
        self.notify(
            "winc/input",
            json!({"page": page, "tab": 1, "id": id, "value": value}),
        );
    }

    pub fn action(&self, action: &str, context: Value) {
        self.notify("winc/action", json!({"action": action, "context": context}));
    }

    pub fn set_terminal_output(&self, terminal: u64, output: &str, exit: Option<Value>) {
        self.shared.lock().terminal_outputs.insert(
            terminal,
            TerminalReply {
                output: output.to_owned(),
                exit,
            },
        );
    }

    pub fn set_default_terminal_output(&self, output: &str) {
        self.shared.lock().default_terminal_output = Some(TerminalReply {
            output: output.to_owned(),
            exit: None,
        });
    }

    pub fn set_secret(&self, secret: Option<&str>) {
        self.shared.lock().secret = secret.map(str::to_owned);
    }

    pub fn set_pick_index(&self, index: usize) {
        self.shared.lock().pick_index = index;
    }

    pub fn set_open_folder_error(&self, error: Option<&str>) {
        self.shared.lock().open_folder_error = error.map(str::to_owned);
    }

    pub fn wait_request(&self, method: &str, timeout: Duration) -> Value {
        let deadline = Instant::now() + timeout;
        let mut inner = self.shared.lock();
        loop {
            for index in inner.request_cursor..inner.requests.len() {
                if inner.requests[index].0 == method {
                    let params = inner.requests[index].1.clone();
                    inner.request_cursor = index + 1;
                    return params;
                }
            }
            let now = Instant::now();
            if now >= deadline {
                let methods: Vec<String> = inner
                    .requests
                    .iter()
                    .map(|(method, _)| method.clone())
                    .collect();
                panic!("timed out waiting for request {method}; requests so far: {methods:?}");
            }
            let (guard, _) = self
                .shared
                .cv
                .wait_timeout(inner, deadline - now)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            inner = guard;
        }
    }

    pub fn wait_message(
        &self,
        what: &str,
        predicate: impl Fn(&Value) -> bool,
        timeout: Duration,
    ) -> Value {
        let deadline = Instant::now() + timeout;
        let mut inner = self.shared.lock();
        loop {
            for index in inner.message_cursor..inner.messages.len() {
                if predicate(&inner.messages[index]) {
                    let message = inner.messages[index].clone();
                    inner.message_cursor = index + 1;
                    return message;
                }
            }
            let now = Instant::now();
            if now >= deadline {
                let dump = inner
                    .messages
                    .iter()
                    .rev()
                    .take(12)
                    .cloned()
                    .collect::<Vec<_>>();
                panic!(
                    "timed out waiting for {what}; recent messages: {}",
                    serde_json::to_string(&dump).unwrap_or_default()
                );
            }
            let (guard, _) = self
                .shared
                .cv
                .wait_timeout(inner, deadline - now)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            inner = guard;
        }
    }

    pub fn wait_render(&self, page: &str) -> Value {
        self.wait_message(
            &format!("render of {page}"),
            |message| {
                message.get("method").and_then(Value::as_str) == Some("winc/render")
                    && message.pointer("/params/page").and_then(Value::as_str) == Some(page)
            },
            Duration::from_secs(5),
        )
    }

    pub fn wait_update(&self, page: &str, id: &str) -> Value {
        self.wait_message(
            &format!("update of {page}/{id}"),
            |message| {
                message.get("method").and_then(Value::as_str) == Some("winc/update")
                    && message.pointer("/params/page").and_then(Value::as_str) == Some(page)
                    && message.pointer("/params/id").and_then(Value::as_str) == Some(id)
            },
            Duration::from_secs(5),
        )
    }

    pub fn wait_notify(&self, contains: &str) -> Value {
        self.wait_message(
            &format!("notification containing {contains}"),
            |message| {
                message.get("method").and_then(Value::as_str) == Some("winc/notify")
                    && message
                        .pointer("/params/message")
                        .and_then(Value::as_str)
                        .is_some_and(|text| text.contains(contains))
            },
            Duration::from_secs(5),
        )
    }

    pub fn completion(&self, id: u64, params: Value) -> Value {
        self.send(
            json!({"jsonrpc": "2.0", "id": id, "method": "winc/completion", "params": params}),
        );
        let reply = self.wait_message(
            "completion reply",
            |message| message.get("method").is_none() && message.get("id") == Some(&json!(id)),
            Duration::from_secs(5),
        );
        reply.get("result").cloned().unwrap_or(Value::Null)
    }

    pub fn push_input(&self, value: Option<&str>) {
        self.shared
            .lock()
            .scripted_inputs
            .push_back(value.map(str::to_owned));
    }

    pub fn push_pick(&self, index: usize) {
        self.shared.lock().scripted_picks.push_back(index);
    }

    pub fn clear_inputs(&self) {
        let mut inner = self.shared.lock();
        inner.scripted_inputs.clear();
        inner.scripted_picks.clear();
    }

    pub fn messages_snapshot(&self) -> Vec<Value> {
        self.shared.lock().messages.clone()
    }

    pub fn requests(&self) -> Vec<(String, Value)> {
        self.shared.lock().requests.clone()
    }

    pub fn watch_patterns(&self) -> Vec<String> {
        self.shared.lock().watch_files.clone()
    }
}

impl Drop for MockWinc {
    fn drop(&mut self) {
        if let Ok(mut writer) = self.stdin.lock() {
            let _ = write_frame(
                &mut *writer,
                &json!({"jsonrpc": "2.0", "method": "winc/exit", "params": {}}),
            );
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            match self.child.try_wait() {
                Ok(Some(_)) => break,
                _ if Instant::now() >= deadline => {
                    let _ = self.child.kill();
                    break;
                }
                _ => thread::sleep(Duration::from_millis(20)),
            }
        }
        let _ = self.child.wait();
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

pub const POM: &str = r#"<project xmlns="http://maven.apache.org/POM/4.0.0">
  <modelVersion>4.0.0</modelVersion>
  <parent>
    <groupId>org.springframework.boot</groupId>
    <artifactId>spring-boot-starter-parent</artifactId>
    <version>3.3.2</version>
    <relativePath/>
  </parent>
  <groupId>com.example</groupId>
  <artifactId>demo</artifactId>
  <name>demo</name>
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

pub const MAIN_JAVA: &str = r#"package com.example.demo;

import org.springframework.boot.SpringApplication;
import org.springframework.boot.autoconfigure.SpringBootApplication;

@SpringBootApplication
public class DemoApplication {
    public static void main(String[] args) {
        SpringApplication.run(DemoApplication.class, args);
    }
}
"#;

pub fn write_file(path: &std::path::Path, text: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, text).unwrap();
}

pub fn write_maven_project(root: &std::path::Path, properties: &str) {
    write_file(&root.join("pom.xml"), POM);
    write_file(
        &root.join("src/main/java/com/example/demo/DemoApplication.java"),
        MAIN_JAVA,
    );
    write_file(
        &root.join("src/main/resources/application.properties"),
        properties,
    );
}

pub fn find_node<'a>(nodes: &'a Value, id: &str) -> Option<&'a Value> {
    match nodes.as_array() {
        Some(array) => array.iter().find_map(|node| find_in_node(node, id)),
        None => find_in_node(nodes, id),
    }
}

fn find_in_node<'a>(node: &'a Value, id: &str) -> Option<&'a Value> {
    if node.get("id").and_then(Value::as_str) == Some(id) {
        return Some(node);
    }
    if let Some(children) = node.get("children").and_then(Value::as_array) {
        for child in children {
            if let Some(found) = find_in_node(child, id) {
                return Some(found);
            }
        }
    }
    None
}

pub fn collect_text(node: &Value, out: &mut String) {
    if let Some(array) = node.as_array() {
        for item in array {
            collect_text(item, out);
        }
        return;
    }
    if let Some(text) = node.get("text").and_then(Value::as_str) {
        out.push_str(text);
        out.push('\n');
    }
    if let Some(items) = node.get("items").and_then(Value::as_array) {
        for item in items {
            collect_text(item, out);
        }
    }
    if let Some(options) = node.get("options").and_then(Value::as_array) {
        for option in options {
            if let Some(text) = option.as_str() {
                out.push_str(text);
                out.push('\n');
            }
        }
    }
    if let Some(children) = node.get("children").and_then(Value::as_array) {
        for child in children {
            collect_text(child, out);
        }
    }
    if let Some(body) = node.get("body").and_then(Value::as_array) {
        for row in body {
            if let Some(cells) = row.as_array() {
                for cell in cells {
                    if let Some(text) = cell.as_str() {
                        out.push_str(text);
                        out.push('\n');
                    }
                }
            }
        }
    }
}

pub fn node_text(node: &Value) -> String {
    let mut out = String::new();
    collect_text(node, &mut out);
    out
}

// ---------------------------------------------------------------------------
// Tiny local HTTP server for Actuator and Initializr tests
// ---------------------------------------------------------------------------

pub struct TestRequest {
    pub method: String,
    pub path: String,
    pub headers: HashMap<String, String>,
}

pub struct TestResponse {
    pub status: u16,
    pub content_type: String,
    pub body: Vec<u8>,
}

impl TestResponse {
    pub fn json(value: Value) -> Self {
        Self {
            status: 200,
            content_type: "application/json".to_owned(),
            body: serde_json::to_vec(&value).unwrap(),
        }
    }

    pub fn bytes(body: Vec<u8>, content_type: &str) -> Self {
        Self {
            status: 200,
            content_type: content_type.to_owned(),
            body,
        }
    }

    pub fn status(status: u16) -> Self {
        Self {
            status,
            content_type: "text/plain".to_owned(),
            body: Vec::new(),
        }
    }
}

pub struct TestServer {
    pub address: SocketAddr,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl TestServer {
    pub fn start(handler: impl Fn(&TestRequest) -> TestResponse + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind test server");
        let address = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = stop.clone();
        let thread = thread::spawn(move || {
            while !thread_stop.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                        if let Some(response) = handle_connection(&mut stream, &handler) {
                            let reason = match response.status {
                                200 => "OK",
                                401 => "Unauthorized",
                                404 => "Not Found",
                                500 => "Internal Server Error",
                                _ => "Status",
                            };
                            let head = format!(
                                "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                response.status,
                                reason,
                                response.content_type,
                                response.body.len()
                            );
                            let _ = stream.write_all(head.as_bytes());
                            let _ = stream.write_all(&response.body);
                            let _ = stream.flush();
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            address,
            stop,
            thread: Some(thread),
        }
    }

    pub fn base_url(&self) -> String {
        format!("http://{}", self.address)
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn handle_connection(
    stream: &mut TcpStream,
    handler: &impl Fn(&TestRequest) -> TestResponse,
) -> Option<TestResponse> {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 2048];
    loop {
        let read = stream.read(&mut chunk).ok()?;
        if read == 0 {
            break;
        }
        buffer.extend_from_slice(&chunk[..read]);
        if buffer.windows(4).any(|window| window == b"\r\n\r\n") {
            break;
        }
        if buffer.len() > 64 * 1024 {
            return None;
        }
    }
    let text = String::from_utf8_lossy(&buffer);
    let mut lines = text.lines();
    let first = lines.next()?;
    let mut parts = first.split_whitespace();
    let method = parts.next()?.to_owned();
    let path = parts.next()?.to_owned();
    let mut headers = HashMap::new();
    for line in lines {
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            headers.insert(name.trim().to_lowercase(), value.trim().to_owned());
        }
    }
    Some(handler(&TestRequest {
        method,
        path,
        headers,
    }))
}
