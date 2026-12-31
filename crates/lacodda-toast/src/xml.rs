//! The toast as Windows reads it: `ToastGeneric` XML with protocol activation,
//! or with a word for the program itself where it listens.
//!
//! Built as text rather than through the DOM because it is small and fixed,
//! and so it can be checked on every system the tests run on.

use crate::{Press, Shape, Stay, Toast};
use std::path::Path;

/// What a press on the toast itself says to a program that listens; a button
/// says its place.
const BODY: &str = "toast";

pub fn toast(toast: &Toast, listens: bool) -> String {
    let mut xml = String::from("<toast");
    if let Some(open) = &toast.open {
        xml.push_str(&format!(r#" activationType="protocol" launch="{}""#, escape(open)));
    } else if listens {
        xml.push_str(&format!(r#" launch="{BODY}""#));
    }
    // Buttons there is somebody to carry out; see `Button::open`.
    let buttons: Vec<String> = toast
        .buttons
        .iter()
        .enumerate()
        .filter_map(|(index, button)| {
            let (kind, arguments) = match &button.open {
                _ if button.closes => ("system", "dismiss".to_string()),
                Some(open) => ("protocol", escape(open)),
                None if listens => ("foreground", index.to_string()),
                None => return None,
            };
            let label = escape(&button.label);
            Some(format!(r#"<action content="{label}" activationType="{kind}" arguments="{arguments}"/>"#))
        })
        .collect();
    match toast.stay {
        Stay::Short => {}
        Stay::Long => xml.push_str(r#" duration="long""#),
        // The reminder scenario keeps a toast on screen until it is acted on,
        // and is ignored on one with no button. Not the "urgent" scenario:
        // that one is Windows 11 only and needs a per-app permission an
        // unpackaged program does not get.
        Stay::UntilAnswered if buttons.is_empty() => xml.push_str(r#" duration="long""#),
        Stay::UntilAnswered => xml.push_str(r#" scenario="reminder""#),
    }
    xml.push_str(r#"><visual><binding template="ToastGeneric">"#);
    xml.push_str(&format!("<text>{}</text>", escape(&toast.title)));
    if !toast.body.is_empty() {
        xml.push_str(&format!("<text>{}</text>", escape(&toast.body)));
    }
    if let Some(note) = &toast.note {
        xml.push_str(&format!(r#"<text placement="attribution">{}</text>"#, escape(note)));
    }
    if let Some(picture) = toast.seen() {
        let place = match picture.shape {
            Shape::Wide => "hero",
            Shape::Square => "appLogoOverride",
        };
        xml.push_str(&format!(
            r#"<image placement="{place}" src="{}" alt="{}"/>"#,
            escape(&address(&picture.path)),
            escape(&picture.alt)
        ));
    }
    xml.push_str("</binding></visual>");
    // In this order: Windows takes no audio before the actions.
    if !buttons.is_empty() {
        xml.push_str(&format!("<actions>{}</actions>", buttons.concat()));
    }
    if toast.silent {
        xml.push_str(r#"<audio silent="true"/>"#);
    }
    xml.push_str("</toast>");
    xml
}

/// What was pressed, from what Windows hands back.
pub fn press(arguments: &str) -> Option<Press> {
    match arguments {
        // A toast with no `launch` at all says nothing.
        BODY | "" => Some(Press::Body),
        index => index.parse().ok().map(Press::Button),
    }
}

/// A file as the address Windows reads a picture from.
fn address(path: &Path) -> String {
    let path = path.to_string_lossy().replace('\\', "/");
    let mut address = String::from("file:///");
    for c in path.trim_start_matches('/').chars() {
        match c {
            // What an address gives a meaning of its own.
            '%' | '#' | '?' => address.push_str(&format!("%{:02X}", c as u32)),
            c => address.push(c),
        }
    }
    address
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            // XML 1.0 has no way to carry most control characters at all,
            // escaped or not, nor the two non-characters at the end of the
            // plane; a stray one must not cost the whole toast.
            c if (c as u32) < 0x20 && !matches!(c, '\t' | '\n' | '\r') => {}
            '\u{FFFE}' | '\u{FFFF}' => {}
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::{address, press};
    use crate::{Button, Picture, Press, Stay, Toast};
    use std::path::Path;

    /// As a program that shows a toast and ends has it.
    fn xml_of(toast: &Toast) -> String {
        super::toast(toast, false)
    }

    /// A toast with everything on it, and everything in it that XML minds.
    pub(crate) fn hostile() -> Toast {
        Toast::new("it's <failed>", "error: <T> & \"x\"\u{1b}[0m\u{FFFF}")
            .note("exit 2")
            .open("file:///C:/logs/a%253Ab.log?a=1&b=2")
            .button(Button::new("Show \"folder\"").open("file:///C:/work/myapp"))
            .button(Button::new("Nowhere"))
            .stay(Stay::Long)
    }

    #[test]
    fn a_click_is_the_shells_to_carry_out_and_no_text_breaks_out() {
        let xml = xml_of(&hostile());
        assert!(
            xml.starts_with(r#"<toast activationType="protocol" launch="file:///C:/logs/a%253Ab.log?a=1&amp;b=2" duration="long">"#),
            "{xml}"
        );
        assert!(xml.contains("<text>it&apos;s &lt;failed&gt;</text>"), "{xml}");
        assert!(xml.contains("<text>error: &lt;T&gt; &amp; &quot;x&quot;[0m</text>"), "{xml}");
        assert!(xml.contains(r#"<text placement="attribution">exit 2</text>"#), "{xml}");
        assert!(
            xml.contains(r#"<action content="Show &quot;folder&quot;" activationType="protocol" arguments="file:///C:/work/myapp"/>"#),
            "{xml}"
        );
    }

    #[test]
    fn a_button_that_leads_nowhere_is_not_shown() {
        assert!(!xml_of(&hostile()).contains("Nowhere"));
        let only = Toast::new("a", "b").button(Button::new("Nowhere"));
        assert!(!xml_of(&only).contains("<actions>"));
    }

    #[test]
    fn a_plain_toast_carries_nothing_it_was_not_given() {
        assert_eq!(
            xml_of(&Toast::new("a", "b")),
            r#"<toast><visual><binding template="ToastGeneric"><text>a</text><text>b</text></binding></visual></toast>"#
        );
    }

    /// A program that is there hears what has no address of its own.
    #[test]
    fn a_press_comes_back_to_a_program_that_listens() {
        let toast = Toast::new("a", "b")
            .button(Button::new("Page").open("https://example.com"))
            .button(Button::new("Publish"))
            .button(Button::closing("Not now"));
        let xml = super::toast(&toast, true);
        assert!(xml.starts_with(r#"<toast launch="toast">"#), "{xml}");
        assert!(
            xml.contains(concat!(
                r#"<action content="Page" activationType="protocol" arguments="https://example.com"/>"#,
                r#"<action content="Publish" activationType="foreground" arguments="1"/>"#,
                r#"<action content="Not now" activationType="system" arguments="dismiss"/>"#
            )),
            "{xml}"
        );
        assert_eq!(
            (press("toast"), press("1"), press("dismissed")),
            (Some(Press::Body), Some(Press::Button(1)), None)
        );

        // With nobody there, what closes it is still worth showing.
        let xml = xml_of(&toast);
        assert!(!xml.contains("Publish") && xml.contains("Not now") && xml.starts_with("<toast>"), "{xml}");
        assert!(xml_of(&Toast::new("a", "b").button(Button::closing("OK")).stay(Stay::UntilAnswered)).contains("reminder"));
    }

    #[test]
    fn a_picture_is_shown_when_it_is_there() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("frame #1 & 100%.png");
        std::fs::write(&file, b"png").unwrap();

        let xml = xml_of(&Toast::new("a", "b").picture(Picture::wide(&file).alt("\"A\" frame")).silent());
        assert!(xml.contains(r#"<image placement="hero" src="file:///"#), "{xml}");
        assert!(xml.contains(r#"/frame %231 &amp; 100%25.png" alt="&quot;A&quot; frame"/>"#), "{xml}");
        assert!(xml.ends_with(r#"<audio silent="true"/></toast>"#), "{xml}");
        assert!(xml_of(&Toast::new("a", "b").picture(Picture::square(&file))).contains("appLogoOverride"));

        let gone = Toast::new("a", "b").picture(Picture::wide(dir.path().join("gone.png")));
        assert_eq!(xml_of(&gone), xml_of(&Toast::new("a", "b")));
    }

    #[test]
    fn a_file_is_an_address_of_its_own() {
        assert_eq!(address(Path::new(r"C:\My files\a.png")), "file:///C:/My files/a.png");
        assert_eq!(address(Path::new("/home/me/a.png")), "file:///home/me/a.png");
    }

    #[test]
    fn a_toast_stays_until_answered_only_when_there_is_an_answer() {
        let waits = Toast::new("a", "b").stay(Stay::UntilAnswered);
        assert!(xml_of(&waits).starts_with(r#"<toast duration="long">"#), "{}", xml_of(&waits));
        let waits = waits.button(Button::new("Take").open("file:///x.lnk"));
        assert!(xml_of(&waits).starts_with(r#"<toast scenario="reminder">"#), "{}", xml_of(&waits));
    }
}
