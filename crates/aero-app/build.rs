use embed_manifest::manifest::{ActiveCodePage, DpiAwareness, Setting, SupportedOS::Windows10};
use embed_manifest::{embed_manifest, new_manifest};

fn main() {
    // Chromium refuses to run without a Windows 10 compatibility manifest.
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        embed_manifest(
            new_manifest("Aero.Browser")
                .supported_os(Windows10..=Windows10)
                .dpi_awareness(DpiAwareness::PerMonitorV2)
                .active_code_page(ActiveCodePage::Utf8)
                .long_path_aware(Setting::Enabled),
        )
        .expect("unable to embed manifest");
        // Explorer / taskbar icon of aero.exe (the window icon is set at run time).
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/logo/aero.ico");
        res.set("ProductName", "Aero").set("FileDescription", "Aero");
        res.compile().expect("unable to embed icon");
    }
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/logo/aero.ico");
}
