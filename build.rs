use std::env;

use winresource::WindowsResource;

fn main() {
    println!("cargo:rerun-if-changed=assets/fenlune.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        WindowsResource::new()
            .set("FileDescription", "Fenlune")
            .set("ProductName", "Fenlune")
            .set_icon("assets/fenlune.ico")
            .compile()
            .expect("无法将应用图标嵌入 Fenlune，请检查 Windows SDK 和图标文件");
    }
}
