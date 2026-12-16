fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=assets/wakeguard.ico");
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/wakeguard.ico");
        res.set("ProductName", "WakeGuard");
        res.set(
            "FileDescription",
            "Windows Wake Device Manager & Live Hardware Input Radar",
        );
        res.set("OriginalFilename", "wakeguard.exe");
        res.set("InternalName", "wakeguard");
        if let Err(err) = res.compile() {
            panic!("failed to compile Windows icon/version resources: {err}");
        }
    }
}
