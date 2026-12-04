fn main() {
    #[cfg(windows)]
    {
        let mut resource = winres::WindowsResource::new();
        resource.set_icon("../../assets/RustProjector.ico");
        resource.set("ProductName", "RustProjector");
        resource.set("FileDescription", "RustProjector");
        resource.set("LegalCopyright", "GPL-3.0-or-later");
        resource.set("OriginalFilename", "rustprojector.exe");
        resource
            .compile()
            .expect("failed to compile Windows resources");
    }
}
