//! What of a soldier goes through what else of him, weapon by weapon, and when:
//! cargo run --release -p crusader-cues --example clear -- [Sword]
#[path = "../tests/clear/watch.rs"]
mod watch;

fn main() {
    let only = std::env::args().nth(1).unwrap_or_default();
    let wrong = watch::all(&only);
    println!(
        "{} things wrong{}",
        wrong.len(),
        wrong.iter().map(|w| format!("\n  {w}")).collect::<String>()
    );
}
