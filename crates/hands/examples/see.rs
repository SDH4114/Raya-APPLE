//! Saves what Raya sees of the front window: `cargo run -p raya-hands --example see -- window.jpg`.

use std::time::Instant;

fn main() -> anyhow::Result<()> {
    if !raya_hands::can_see() {
        raya_hands::ask_to_see();
    }
    let start = Instant::now();
    let picture = raya_hands::picture()?;
    println!("{:?} in {:?}: {} KB, {:?}", raya_hands::front_app(), start.elapsed(), picture.jpeg.len() / 1024, picture.area);
    if let Some(file) = std::env::args().nth(1) {
        std::fs::write(file, &picture.jpeg)?;
    }
    Ok(())
}
