fn main() {
    let messages = winc_plugin::Messages::new(
        &[
            ("en-US", include_str!("../locales/en-US.json")),
            ("zh-CN", include_str!("../locales/zh-CN.json")),
        ],
        |_| "error.failed",
    );
    winc_plugin::serve(messages, winc_spring_boot::plugin::Plugin::default());
}
