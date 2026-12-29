//! The part of a note that leaves for a note of its own: what is selected, or all that follows the cursor.

use super::*;

impl Editor {
    /// The bytes that would leave, blanks aside; `None` if there is no text there. The properties of the note stay.
    pub fn part_to_split(&self) -> Option<Range<usize>> {
        let body = md::front_matter(&self.content);
        let (from, to) =
            if self.sel.is_empty() { (self.position(), self.content.len()) } else { (self.sel.start, self.sel.end) };
        self.trimmed(from.max(body), to.max(body))
    }

    /// `text` takes the place of these bytes, as one undo step, the cursor after it.
    pub fn replace_part(&mut self, part: Range<usize>, text: &str, cx: &mut Context<Self>) {
        self.sel = part;
        self.insert_filled(text, text.len(), cx);
    }

    #[cfg(test)]
    pub fn select_part(&mut self, part: Range<usize>, cx: &mut Context<Self>) {
        self.sel = part;
        cx.notify();
    }
}
