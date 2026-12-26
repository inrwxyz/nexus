fn main() {
    if cfg!(target_os = "windows") && std::path::Path::new("icons/icon.ico").is_file() {
        let mut res = winres::WindowsResource::new();
        res.set_icon("icons/icon.ico");
        res.set("ProductName", "Inex Link");
        res.set("FileDescription", "Inex Link - Ambient Voice Automation");
        res.set("CompanyName", "inrwxyz");
        let _ = res.compile();
    }
}
