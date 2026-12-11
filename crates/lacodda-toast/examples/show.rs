//! Pops one real toast, to look at: `cargo run -p lacodda-toast --example show`.

use lacodda_toast::{Button, Sender, Toast};

fn main() -> Result<(), lacodda_toast::Error> {
    let toast = Toast::new("A toast from lacodda-toast", "A click opens docs.rs, the button opens crates.io.")
        .note("cargo run -p lacodda-toast --example show")
        .open("https://docs.rs/lacodda-toast")
        .button(Button::new("crates.io").open("https://crates.io/crates/lacodda-toast"));
    let shown = Sender::new("lacodda.toast-example", "lacodda-toast").show(&toast, |press| println!("{press:?}"))?;
    if let Some(reason) = &shown.unsigned {
        println!("it went out without its name: {reason}");
    }
    // On Linux the press comes back here, so there has to be somebody to hear it.
    while shown.waiting() {
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    Ok(())
}
