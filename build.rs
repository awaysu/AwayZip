// Windows：把程式圖示與版本資訊嵌進 AwayZip.exe。
fn main() {
    println!("cargo:rerun-if-changed=assets/awayzip.ico");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/awayzip.ico")
            .set("ProductName", "AwayZip")
            .set("FileDescription", "AwayZip")
            .set("CompanyName", "Awaysu")
            .set("LegalCopyright", "Copyright (c) 2026 Chih-Wei Su (Awaysu)");
        if let Err(e) = res.compile() {
            println!("cargo:warning=無法嵌入圖示：{e}");
        }
    }
}
