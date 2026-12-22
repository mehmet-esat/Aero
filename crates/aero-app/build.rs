fn main() {
    // The icon and manifest belong to aero.exe, which scripts/build.ps1 makes.
    println!("cargo:rerun-if-changed=build.rs");
}
