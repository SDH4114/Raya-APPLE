//! Opens an app, prints its window as a model would see it, and closes it if it wasn't open before:
//! `cargo run -p raya-hands --example look -- Calculator`.

fn main() -> anyhow::Result<()> {
    println!("{:?}", raya_hands::means());
    println!("volume {:?}, may drive: {}, {} apps", raya_hands::volume(), raya_hands::can_drive(), raya_hands::installed().len());
    let Some(app) = std::env::args().nth(1) else { return Ok(()) };
    let was_open = raya_hands::is_open(&app);
    raya_hands::open(&app)?;
    std::thread::sleep(std::time::Duration::from_secs(2));
    let start = std::time::Instant::now();
    let screen = raya_hands::front();
    let took = start.elapsed();
    if let Ok(screen) = &screen {
        // Another window may have come to the front: not ours to print.
        if screen.app == app {
            println!("{}", screen.describe());
            // Where clicks would go, to compare with what is seen.
            for item in screen.items.iter().take(5) {
                println!("{:?} is at {:?}", item.name, item.rect.middle());
            }
        } else {
            println!("{} is in front instead", screen.app)
        }
        println!("{} items in {took:?}", screen.items.len());
    }
    if !was_open {
        raya_hands::close(&app)?;
    }
    screen.map(|_| ())
}
