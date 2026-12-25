//! The link under the pointer or the cursor, and the first lines of a note drawn alone, for its preview.

use super::*;

/// A link of the text and where it is in the window.
#[derive(Clone, PartialEq, Debug)]
pub struct Aimed {
    /// The file it names, with its `#Heading` or `#^block`.
    pub target: String,
    pub at: Bounds<Pixels>,
}

impl Editor {
    /// Tells the shell when the pointer comes onto a link that a note can answer, or leaves it.
    pub(super) fn aim_link(&mut self, pointer: Option<Point<Pixels>>, cx: &mut Context<Self>) {
        let found = pointer.and_then(|at| {
            if self.stale() || self.rows.is_empty() || !self.viewport.contains(&at) {
                return None;
            }
            self.link_at(self.index_at(at)).filter(|(_, aimed)| aimed.at.contains(&at))
        });
        let start = found.as_ref().map(|(start, _)| *start);
        if start != self.aimed {
            self.aimed = start;
            cx.emit(EditorEvent::Aim(found.map(|(_, aimed)| aimed)));
        }
    }

    /// The link the cursor is on.
    pub fn link_here(&self) -> Option<Aimed> {
        self.link_at(self.cursor()).map(|(_, aimed)| aimed)
    }

    /// The link to a file that holds byte `i`, with where it starts.
    fn link_at(&self, i: usize) -> Option<(usize, Aimed)> {
        let lr = self.line_range(self.clamp(i));
        if self.in_code(lr.start) {
            return None;
        }
        let col = i - lr.start;
        let mut links = md::links(&self.content[lr.clone()]).into_iter();
        let (range, link) = links.find(|(range, _)| (range.start..=range.end).contains(&col))?;
        let target = match link {
            Link::Wiki(_) => {
                let inner = self.content[lr.start + range.start + 2..lr.start + range.end - 2].split('|').next();
                inner.unwrap_or_default().trim_end_matches('\\').to_string()
            }
            Link::File(path) => path,
            Link::Url(_) | Link::Tag(_) => return None,
        };
        let row = &self.rows[self.row_at(lr.start)?];
        let (from, to) = (row.pos(range.start), row.pos(range.end));
        let corner = self.origin + point(px(0.), row.y + row.pad);
        // A link over several lines takes the width of the text on all of them.
        let at = match from.y == to.y {
            true => Bounds::new(corner + from, size(to.x - from.x, row.lh)),
            false => Bounds::new(corner + point(px(0.), from.y), size(self.width, to.y - from.y + row.lh)),
        };
        Some((lr.start + range.start, Aimed { target, at }))
    }

    /// An editor that only shows `text`, whose pictures are looked for in `dirs`.
    pub fn glimpse(&self, text: String, dirs: Vec<PathBuf>, cx: &mut Context<Self>) -> Entity<Editor> {
        // A little smaller than the note it comes over.
        let theme = Theme { size: self.theme.size * 0.875, ..self.theme };
        let (trail, vault) = (self.embeds.trail.clone(), self.vault.clone());
        cx.new(|cx| {
            let mut shown = Editor::new(theme, cx);
            shown.readonly = true;
            shown.embeds.trail = trail;
            (shown.vault, shown.dirs) = (vault, dirs);
            shown.load(text, 0, cx);
            shown
        })
    }
}

/// The text of a `glimpse` at `width`, cut at `height`.
pub struct Glimpse {
    pub editor: Entity<Editor>,
    pub width: Pixels,
    pub height: Pixels,
}

impl Element for Glimpse {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let height = self.editor.update(cx, |editor, cx| editor.fit(self.width, window, cx)).min(self.height);
        let mut style = Style::default();
        style.size = size(self.width.into(), height.into());
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut Window,
        _: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
            self.editor.update(cx, |editor, cx| {
                editor.place_embedded(bounds.origin, bounds, window);
                editor.paint(false, window, cx);
            });
        });
    }
}
