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
    }
    println!("cargo:rerun-if-changed=build.rs");
}
