fn main() {
    #[cfg(windows)]
    {
        let ico = std::path::Path::new("assets/wbex.ico");
        if ico.exists() {
            println!("cargo:rerun-if-changed=assets/wbex.ico");
            let mut res = winres::WindowsResource::new();
            res.set_icon("assets/wbex.ico");
            let _ = res.compile();
        }
    }
}
