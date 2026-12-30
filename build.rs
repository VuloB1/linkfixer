fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/app.ico");
        res.set("ProductName", "LinkFixer");
        res.set(
            "FileDescription",
            "Convierte enlaces de redes sociales para Discord (100% local)",
        );
        res.set("CompanyName", "LinkFixer");
        res.set("FileVersion", "1.3.0.0");
        res.set("ProductVersion", "1.3.0.0");
        res.compile().expect("winresource");
    }
    println!("cargo:rerun-if-changed=assets/app.ico");
}