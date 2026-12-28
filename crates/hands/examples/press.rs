//! Prints the window in front, presses things in it by their names, one after another, and prints it after each:
//! `cargo run -p raya-hands --example press -- 7 8 =`. `type:hello` writes into the first field, `key:enter` presses a key.
//! To see whether it arrives.

use raya_core::{screen::Role, steps::Click};

fn main() -> anyhow::Result<()> {
    let mut hands = raya_hands::Hands::new()?;
    let start = std::time::Instant::now();
    let screen = raya_hands::front()?;
    println!("{}read in {:.1?}", screen.describe(), start.elapsed());
    for name in std::env::args().skip(1) {
        let screen = raya_hands::front()?;
        let find = |is_it: &dyn Fn(&raya_core::screen::Item) -> bool| {
            screen.items.iter().position(is_it).ok_or_else(|| anyhow::anyhow!("no “{name}” in {}", screen.app))
        };
        if let Some(text) = name.strip_prefix("type:") {
            let at = find(&|i| i.role == Role::Field)?;
            hands.fill(at + 1, &screen.items[at], text, false)?;
        } else if let Some(keys) = name.strip_prefix("key:") {
            hands.press(keys)?;
        } else {
            let at = find(&|i| i.name == name)?;
            hands.click_item(at + 1, &screen.items[at], Click::Once)?;
        }
        std::thread::sleep(std::time::Duration::from_millis(400));
        println!("after {name}:\n{}", raya_hands::front()?.describe());
    }
    Ok(())
}
