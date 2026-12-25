fn main() {
    println!("cargo::rerun-if-changed=bundle/icon.ico");
    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set_icon("bundle/icon.ico")
        .compile()
        .expect("the icon has to be readable");
}
