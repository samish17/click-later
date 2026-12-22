fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    // Give the Windows .exe its icon. Not fatal if the resource tool is missing.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "Click Later");
        res.set("FileDescription", "Click Later");
        if let Err(e) = res.compile() {
            println!("cargo:warning=could not add the icon: {e}");
        }
    }
}
