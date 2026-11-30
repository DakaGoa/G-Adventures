//! Builds the website's hike list with the app's own code (see .github/workflows/site.yml):
//! `cargo run --example site_data -- previous.json > data.json`. The previous file may be missing.
fn main() {
    let previous = std::env::args().nth(1).and_then(|p| std::fs::read(p).ok()).unwrap_or_default();
    println!("{}", tauri::async_runtime::block_on(g_adventures_lib::site_data(&previous)));
}
