//! Pops one real toast, to look at, with a picture if you name one:
//! `cargo run -p lacodda-toast --example show -- frame.png`.

use lacodda_toast::{Button, Picture, Sender, Toast};

fn main() -> Result<(), lacodda_toast::Error> {
    let mut toast = Toast::new("A toast from lacodda-toast", "A click opens docs.rs, and one button opens crates.io.")
        .note("cargo run -p lacodda-toast --example show")
        .open("https://docs.rs/lacodda-toast")
        .button(Button::new("crates.io").open("https://crates.io/crates/lacodda-toast"))
        .button(Button::new("Tell the example"))
        .button(Button::closing("Not now"))
        .silent();
    if let Some(path) = std::env::args_os().nth(1) {
        toast = toast.picture(Picture::wide(path).alt("The picture you named"));
    }
    // It waits below, so it is there to be told.
    let sender = Sender::new("lacodda.toast-example", "lacodda-toast").listens();
    let shown = sender.show(&toast, |press| println!("{press:?}"))?;
    if let Some(reason) = &shown.unsigned {
        println!("it went out without its name: {reason}");
    }
    while shown.waiting() {
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    Ok(())
}
