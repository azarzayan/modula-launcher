fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("icons/icon.ico");

        let version = env!("CARGO_PKG_VERSION");
        res.set("CompanyName", "Modula");
        res.set("ProductName", "Modula Launcher");
        res.set("FileDescription", "Modula Launcher");
        res.set("LegalCopyright", "Modula Launcher (GPL-3.0)");
        res.set("OriginalFilename", "modula_app.exe");
        res.set("InternalName", "modula_launcher");
        res.set("FileVersion", version);
        res.set("ProductVersion", version);

        res.compile()
            .expect("failed to embed Windows icon resource");
    }
}
