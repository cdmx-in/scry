//! Inline elements that touch in the HTML, though a style sheet keeps them apart on the screen, such as
//! `<span>Head Baker</span><span>Kitchen</span>`. Without the style sheet that looks just like a word whose
//! letters have elements of their own. So a space goes in only where no word goes on: before a capital, if
//! one of the pieces is several words, or between a number and a word.

/// What stands between the last text and the next.
#[derive(Default, PartialEq)]
enum Gap {
    /// Nothing that says that one element ended and another began.
    #[default]
    None,
    /// This element ended.
    Ended(String),
    /// One ended and another began. True if they are of the same kind, with nothing between them.
    Touch(bool),
    /// The edge of a button or a label, which are never part of a word.
    Edge,
    /// Code, or a raised or lowered letter.
    Keep,
}

#[derive(Default)]
pub struct Seams {
    gap: Gap,
    /// Whether the last text has more than one word.
    phrase: bool,
    /// In a row of elements that touch: whether they are known to be separate items, and where two of them
    /// touch that may as well be one name, such as "JavaScript".
    apart: bool,
    doubtful: Vec<usize>,
    /// How many elements with code are open.
    code: usize,
}

impl Seams {
    pub fn tag(&mut self, name: &str, closing: bool) {
        self.gap = match name {
            "code" | "pre" | "kbd" | "samp" | "var" | "tt" | "sup" | "sub" => {
                self.code = if closing { self.code.saturating_sub(1) } else { self.code + 1 };
                Gap::Keep
            }
            "button" | "label" => Gap::Edge,
            _ => match std::mem::take(&mut self.gap) {
                Gap::None if closing => Gap::Ended(name.to_string()),
                Gap::Ended(ended) if !closing => Gap::Touch(ended == name),
                Gap::Ended(ended) => Gap::Ended(if ended == name { ended } else { String::new() }),
                Gap::Touch(_) => Gap::Touch(false),
                gap => gap,
            },
        };
    }

    /// Where spaces belong in `out`, in rising order, before `text` is added to it.
    pub fn text(&mut self, out: &str, text: &str) -> Vec<usize> {
        let gap = std::mem::take(&mut self.gap);
        let phrase = text.trim().contains(char::is_whitespace);
        let after_phrase = std::mem::replace(&mut self.phrase, phrase);
        let mut coming = text.chars();
        let (Some(last), Some(first)) = (out.chars().next_back(), coming.next()) else {
            return Vec::new();
        };
        let same_row = gap == Gap::Touch(true);
        if !same_row {
            self.apart = false;
            self.doubtful.clear();
        }
        let is_word = first.is_uppercase() && coming.next().is_some_and(char::is_lowercase);
        // A word, such as "November" or "May", and not a unit, such as "km".
        let ends_word = || {
            let small = out.chars().rev().take(4).take_while(|c| c.is_lowercase()).count();
            small == 4 || (small >= 2 && out.chars().rev().nth(small).is_some_and(char::is_uppercase))
        };
        match gap {
            Gap::Edge if last.is_alphanumeric() && first.is_alphanumeric() => vec![out.len()],
            Gap::Touch(_) if self.code > 0 => Vec::new(),
            Gap::Touch(_) if last.is_ascii_digit() && is_word || first.is_ascii_digit() && ends_word() => vec![out.len()],
            Gap::Touch(_) if last.is_lowercase() && first.is_uppercase() || last.is_uppercase() && is_word => {
                self.doubtful.push(out.len());
                self.apart |= phrase || after_phrase;
                if self.apart { std::mem::take(&mut self.doubtful) } else { Vec::new() }
            }
            _ => Vec::new(),
        }
    }
}
