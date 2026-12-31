# lacodda-toast

> Desktop notifications under the program's own name and icon: with a picture, buttons that work after it has exited, and quiet hours.

[![crates.io](https://img.shields.io/crates/v/lacodda-toast?style=flat-square)](https://crates.io/crates/lacodda-toast)
[![docs.rs](https://img.shields.io/docsrs/lacodda-toast?style=flat-square&label=docs.rs)](https://docs.rs/lacodda-toast)

A program in the background has only the desktop to speak on. The usual ways
to do that from a command line on Windows start a PowerShell for every toast
and sign it "Windows PowerShell", or lose the click once the program is gone.
This crate calls WinRT itself: the toast carries the program's name and icon,
has an entry of its own in the Windows settings, and its buttons are the
shell's to carry out - they work an hour later, from the notification centre,
with nothing of yours running.

```rust
use lacodda_toast::{Button, Sender, Toast};

let sender = Sender::new("example.myapp", "myapp").icon("C:/data/myapp/icon.png");
let toast = Toast::new("Build finished", "in 34s")
    .open("https://example.com/builds/7")
    .button(Button::new("Show log").open("file:///C:/data/myapp/build.log"));
sender.show(&toast, |_press| {})?;
```

A program that is still there when its toast is pressed - an application, not a
command that ends - hears the press itself, and can put a picture and a way out
beside it:

```rust
let sender = Sender::new("example.myapp", "myapp").listens();
let toast = Toast::new("Ready to publish", "The harbour at dawn")
    .picture(Picture::wide("C:/data/myapp/frames/harbour.jpg").alt("Boats at a pier"))
    .button(Button::new("Publish"))
    .button(Button::closing("Not now"));
sender.show(&toast, |press| match press {
    Press::Button(0) => publish(),
    _ => show_window(),
})?;
```

How far a click goes depends on the system:

| | Name and icon | A click on the toast | Buttons | Picture |
| --- | --- | --- | --- | --- |
| Windows 10, 11 | yes, registered for the user on the first toast | the shell opens the address, the program may be gone; with `listens`, one without an address comes back to the program | the same | across the toast, or a square beside the words |
| Linux (XDG) | yes | comes back to the program, which has to be running | the same | yes, in the one place its desktop has |
| macOS | no | nothing | not shown | beside the words |

## Quiet hours

Whether a toast should appear at this moment is the program's to decide. The
`quiet-hours` feature reads the words people write quiet hours in:

```rust
use lacodda_toast::quiet::QuietHours;

let (quiet, problems) = QuietHours::read(&["mon-fri 18:00-09:00".into(), "sat-sun".into()]);
if !quiet.cover(chrono::Local::now().naive_local()) {
    sender.show(&toast, |_press| {})?;
}
```

`problems` names the entries that do not read, with a sentence for whoever wrote
them.

## Testing

Tests send their toasts to a file: `Sender::record_to(Some(path))` writes one
JSON object per line and leaves the desktop alone.

## Where it comes from

It is the notification crate of the [lacodda line](https://github.com/lacodda),
and lives in the repository of [kasl](https://github.com/lacodda/kasl), the
work tracker it was written for.

## License

MIT (c) [Kirill Lakhtachev](https://lacodda.com)
