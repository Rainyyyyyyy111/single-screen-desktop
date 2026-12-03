fn main() {
    println!("cargo:rerun-if-changed=assets/app.ico");
    winresource::WindowsResource::new()
        .set_icon("assets/app.ico")
        .set("ProductName", "一屏归桌")
        .compile()
        .expect("could not embed the Windows application icon");
}
