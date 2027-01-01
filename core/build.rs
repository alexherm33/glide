//! `rust-embed` needs the folder to exist, also before the mobile interface has been built.
fn main() {
    let dist = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../mobile/dist");
    if !dist.join("index.html").exists() {
        let _ = std::fs::create_dir_all(&dist);
        println!("cargo:warning=mobile/dist is missing; run `npm run build:mobile` first");
    }
    println!("cargo:rerun-if-changed=../mobile/dist");
}
