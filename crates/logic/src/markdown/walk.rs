//! The one walk over the lines of a note that knows where the code blocks are, and what else is not text.

use std::ops::Range;

use super::{
    fences::{Block, blocks, is_mark},
    scan::{Found, What, scan_around},
};

/// A line of a note, and where it stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line<'a> {
    /// Byte where the line starts.
    pub at: usize,
    /// Byte after the line, its `\n` included.
    pub end: usize,
    /// The line without its `\n`.
    pub text: &'a str,
    /// A line of ``` or `~~~`: the one that opens a block, the one that closes it or a stray one.
    pub fence: bool,
    /// Inside a code block, fences excluded.
    pub code: bool,
    /// Wholly inside a comment (`%%`, `<!--`) or a formula (`$$`) of several lines.
    pub hidden: bool,
}

impl Line<'_> {
    /// Neither code, comment nor formula: the lines whose links, tags and headings count.
    pub fn outside(&self) -> bool {
        !self.fence && !self.code && !self.hidden
    }
}

/// Every line of `text` with its place. A fence opens a block only if its closing line follows, so a stray
/// fence opens nothing and what follows stays text.
pub fn lines(text: &str) -> impl Iterator<Item = Line<'_>> {
    let blocks = blocks(text);
    let hidden = hidden_blocks(text, &blocks);
    let (mut at, mut block, mut hide) = (0, 0, 0);
    text.split_inclusive('\n').map(move |whole| {
        let (text, line_at) = (whole.strip_suffix('\n').unwrap_or(whole), at);
        at += whole.len();
        while blocks.get(block).is_some_and(|b| b.close.end <= line_at) {
            block += 1;
        }
        let inside = blocks.get(block).filter(|b| b.open.start <= line_at);
        let fence = match inside {
            Some(b) => b.open.start == line_at || b.close.start == line_at,
            None => is_mark(text),
        };
        while hidden.get(hide).is_some_and(|h| h.end <= line_at) {
            hide += 1;
        }
        let covered = hidden.get(hide).is_some_and(|h| h.start <= line_at && h.end >= line_at + text.trim_end().len());
        Line { at: line_at, end: at, text, fence, code: inside.is_some() && !fence, hidden: covered }
    })
}

/// The comments and formulas that run over several lines.
fn hidden_blocks(text: &str, blocks: &[Block]) -> Vec<Range<usize>> {
    if !["%%", "<!--", "$$"].iter().any(|mark| text.contains(mark)) {
        return Vec::new();
    }
    let hides = |f: &Found| matches!(f.what, What::Comment | What::Math) && text[f.at.clone()].contains('\n');
    scan_around(text, blocks).into_iter().filter(hides).map(|f| f.at).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outside(text: &str) -> Vec<&str> {
        lines(text).filter(|l| l.outside()).map(|l| l.text).collect()
    }

    #[test]
    fn walks_the_lines_outside_code() {
        assert_eq!(outside("a\n```\nb\n```\nc"), ["a", "c"]);
        assert_eq!(outside("a\n```\nb\n```\nc\n"), ["a", "c"]);
        assert_eq!(outside(""), Vec::<&str>::new());
        assert_eq!(outside("```\n```"), Vec::<&str>::new());
        assert_eq!(outside("a\n\n```\n\n```\n\nb"), ["a", "", "", "b"]);
        let l: Vec<_> = lines("é\n```\nx\n```").collect();
        assert_eq!((l[1].at, l[1].end, l[2].at, l[2].end), (3, 7, 7, 9));
        assert!(l[1].fence && l[2].code && l[3].fence);
    }

    /// A stray fence opens nothing, as on screen: what follows it is text for links, headings and embeds.
    #[test]
    fn an_unclosed_fence_opens_no_block() {
        assert_eq!(outside("a\n```\nb"), ["a", "b"]);
        assert_eq!(outside("```\nb\n```\n```\nc"), ["c"]);
        assert_eq!(outside("```\na\n```\n```\nb\n```\n```\nc"), ["c"]);
        assert!(lines("a\n```\nb").all(|l| !l.code));
    }

    #[test]
    fn walks_past_comments_and_formulas() {
        assert_eq!(outside("a\n%%\n# b\n\nc\n%%\nd"), ["a", "d"]);
        assert_eq!(outside("a\n<!--\n# b\n-->\r\nd"), ["a", "d"]);
        assert_eq!(outside("$$\n# b\n$$\nd"), ["d"]);
        // What shares its line with the comment is text.
        assert_eq!(outside("%%\nb\nc %% d"), ["c %% d"]);
        // Never closed, or closed in a code block only: nothing is hidden.
        assert_eq!(outside("%%\nb"), ["%%", "b"]);
        assert_eq!(outside("%%\n```\n%% x\n```"), ["%%"]);
    }
}
