fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/app.ico");
        res.set("ProductName", "LinkFixer");
        res.set(
            "FileDescription",
            "Convierte enlaces de X e Instagram para embebidos en Discord (100% local, sin red)",
        );
        res.set("CompanyName", "LinkFixer");
        res.set("FileVersion", "1.2.0.0");
        res.set("ProductVersion", "1.2.0.0");
        res.compile().expect("winresource");
    }
    println!("cargo:rerun-if-changed=assets/app.ico");
}