//! The toast as Windows reads it: `ToastGeneric` XML with protocol activation.
//!
//! Built as text rather than through the DOM because it is small and fixed,
//! and so it can be checked on every system the tests run on.

use crate::{Stay, Toast};

pub fn toast(toast: &Toast) -> String {
    let mut xml = String::from("<toast");
    if let Some(open) = &toast.open {
        xml.push_str(&format!(r#" activationType="protocol" launch="{}""#, escape(open)));
    }
    // Buttons Windows can carry out; see `Button::open`.
    let buttons: Vec<(&str, &str)> = toast
        .buttons
        .iter()
        .filter_map(|button| button.open.as_deref().map(|open| (button.label.as_str(), open)))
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
    xml.push_str("</binding></visual>");
    if !buttons.is_empty() {
        xml.push_str("<actions>");
        for (label, open) in buttons {
            xml.push_str(&format!(
                r#"<action content="{}" activationType="protocol" arguments="{}"/>"#,
                escape(label),
                escape(open)
            ));
        }
        xml.push_str("</actions>");
    }
    xml.push_str("</toast>");
    xml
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
    use super::toast as xml_of;
    use crate::{Button, Stay, Toast};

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

    #[test]
    fn a_toast_stays_until_answered_only_when_there_is_an_answer() {
        let waits = Toast::new("a", "b").stay(Stay::UntilAnswered);
        assert!(xml_of(&waits).starts_with(r#"<toast duration="long">"#), "{}", xml_of(&waits));
        let waits = waits.button(Button::new("Take").open("file:///x.lnk"));
        assert!(xml_of(&waits).starts_with(r#"<toast scenario="reminder">"#), "{}", xml_of(&waits));
    }
}
