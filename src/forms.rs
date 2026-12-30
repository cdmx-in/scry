//! What a page's form fields are, to read only: "[email, required]", "[select: Red | *Blue*]".
//!
//! The value of a password or a hidden field is never in what these return.

use crate::attribute;

/// The types of <input> that a browser knows, but for "text", which any other one counts as.
const TYPES: [&str; 21] = [
    "button", "checkbox", "color", "date", "datetime-local", "email", "file", "hidden", "image", "month", "number",
    "password", "radio", "range", "reset", "search", "submit", "tel", "time", "url", "week",
];

/// The start of a field's description, without the closing bracket: its kind, and what is set on it.
fn start(kind: &str, tag: &str) -> String {
    let mut out = format!("[{kind}");
    for state in ["required", "checked", "disabled", "multiple", "hidden"] {
        if attribute(tag, state).is_some() {
            out.push_str(&format!(", {state}"));
        }
    }
    out
}

/// An <input>, or a <textarea> that holds `content`. `None` for one that a browser does not show.
pub fn field(tag: &str, content: Option<&str>) -> Option<String> {
    let given = attribute(tag, "type").unwrap_or_default().to_ascii_lowercase();
    let kind = match content {
        Some(_) => "textarea",
        None => TYPES.into_iter().find(|kind| *kind == given).unwrap_or("text"),
    };
    let says = |name: &str, value: &str| attribute(tag, name).is_some_and(|given| given.eq_ignore_ascii_case(value));
    // A box may be there only so that a style sheet can open a menu with it.
    let is_switch = matches!(kind, "checkbox" | "radio") && (says("role", "button") || says("aria-hidden", "true"));
    if kind == "hidden" || is_switch || attribute(tag, "hidden").is_some() {
        return None;
    }
    let mut out = start(kind, tag);
    // A password that the page shows as text says so here, for password managers.
    let purpose = attribute(tag, "autocomplete").unwrap_or_default().to_ascii_lowercase();
    let secret = kind == "password" || ["password", "one-time-code", "cc-"].iter().any(|word| purpose.contains(word));
    let value = match kind {
        _ if secret => String::new(),
        // The value of a box is for the server. What it is for stands beside it.
        "checkbox" | "radio" | "file" => String::new(),
        "image" => attribute(tag, "alt").unwrap_or_default(),
        _ => content.map(str::to_string).or_else(|| attribute(tag, "value")).unwrap_or_default(),
    };
    if !value.trim().is_empty() {
        out.push_str(&format!(": {}", value.trim()));
    } else if let Some(hint) = attribute(tag, "placeholder").filter(|hint| !hint.trim().is_empty()) {
        out.push_str(&format!(", placeholder: {}", hint.trim()));
    }
    out.push(']');
    Some(out)
}

/// A <select> that is open.
#[derive(Default)]
pub struct Select {
    options: usize,
    /// The option that is open is selected, and its first text is still to come.
    star_due: bool,
    star_open: bool,
    /// What is selected is this field's value, so for a hidden one it is not said.
    hidden: bool,
}

/// Adds `end` right after the text, in place of the space there, if there is one. So the text never gets
/// shorter, which `render` relies on.
fn attach(out: &mut String, end: char) {
    if out.ends_with(' ') {
        out.pop();
    }
    out.push(end);
}

impl Select {
    pub fn open(tag: &str, out: &mut String) -> Self {
        out.push_str(&start("select", tag));
        Select { hidden: attribute(tag, "hidden").is_some(), ..Select::default() }
    }

    fn end_option(&mut self, out: &mut String) {
        self.star_due = false;
        if self.star_open {
            self.star_open = false;
            attach(out, '*');
        }
    }

    /// An <option>, or the end of one.
    pub fn option(&mut self, tag: &str, closing: bool, out: &mut String) {
        self.end_option(out);
        if !closing {
            if self.options == 0 {
                attach(out, ':');
                out.push(' ');
            } else {
                out.push_str(if out.ends_with(' ') { "| " } else { " | " });
            }
            self.options += 1;
            self.star_due = !self.hidden && attribute(tag, "selected").is_some();
        }
    }

    /// `text` as it is to be added: the star goes right in front of the first word.
    pub fn text<'a>(&mut self, text: &'a str, out: &mut String) -> &'a str {
        if !self.star_due || text.trim().is_empty() {
            return text;
        }
        self.star_due = false;
        self.star_open = true;
        out.push('*');
        text.trim_start()
    }

    pub fn close(mut self, out: &mut String) {
        self.end_option(out);
        attach(out, ']');
    }
}
