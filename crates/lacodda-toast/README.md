# lacodda-toast

> Desktop notifications for command-line programs: under the program's own name and icon, with buttons that work after it has exited.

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

How far a click goes depends on the system:

| | Name and icon | A click on the toast | Buttons |
| --- | --- | --- | --- |
| Windows 10, 11 | yes, registered for the user on the first toast | the shell opens the address, the program may be gone | the same |
| Linux (XDG) | yes | comes back to the program, which has to be running | the same |
| macOS | no | nothing | not shown |

Tests send their toasts to a file: `Sender::record_to(Some(path))` writes one
JSON object per line and leaves the desktop alone.

It is the notification crate of the [lacodda line](https://github.com/lacodda),
and lives in the repository of [kasl](https://github.com/lacodda/kasl), the
work tracker it was written for.

## License

MIT (c) [Kirill Lakhtachev](https://lacodda.com)
