use super::*;
pub(super) use logic::layout::read_panes;

pub(super) const MIN_PANE: Pixels = px(300.);

pub(super) const MIN_PANE_H: Pixels = px(200.);

fn tool_of(path: &Path) -> Option<Mode> {
    path.to_str()?.strip_prefix('@').and_then(Mode::named).filter(|m| m.tabs())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Place {
    Bar(usize, usize),
    Split(usize, Side),
}

pub(super) fn crowded(many: bool, rects: &[layout::Rect], area: Size<Pixels>) -> bool {
    many && area.width > px(0.)
        && rects.iter().any(|r| area.width * r.w < MIN_PANE / 2. || area.height * r.h < MIN_PANE_H / 2.)
}

pub(super) struct Pane {
    pub(super) shown: Shown,
    pub(super) zone: FocusHandle,
    pub(super) editor: Entity<Editor>,
    pub(super) path: Option<PathBuf>,
    pub(super) synced: bool,
    pub(super) followed: String,
    pub(super) unsettled: bool,
    pub(super) preview: bool,
    pub(super) new_dir: Option<PathBuf>,
    pub(super) fresh: bool,
    pub(super) dirty: bool,
    pub(super) stuck: bool,
    pub(super) canvas_dirty: bool,
    pub(super) base: String,
    pub(super) board: kanban::Board,
    pub(super) peek: bool,
    pub(super) said: Vec<(String, String, usize, usize, usize, String)>,
    pub(super) here: Option<usize>,
    _focus: gpui::Subscription,
}

#[allow(clippy::large_enum_variant)]
pub(super) enum Shown {
    Page { base: Base, cover: Option<Cover> },
    Tool(Mode),
    Settings,
}

pub(super) enum Base {
    Note,
    File(FileView),
}

pub(super) enum Cover {
    Listing(nav::Listing),
    Figure(Entity<viewer::Viewer>),
    Health(super::health::HealthPage),
}

pub(super) struct Group {
    pub(super) tabs: Vec<usize>,
    pub(super) shown: usize,
    pub(super) scroll: gpui::ScrollHandle,
    pub(super) seen: Option<usize>,
}

impl Group {
    pub(super) fn of(tab: usize) -> Self {
        Group { tabs: vec![tab], shown: tab, scroll: Default::default(), seen: None }
    }
}

pub(super) const CLOSED_KEPT: usize = 20;

pub(super) struct FileView {
    pub(super) path: PathBuf,
    pub(super) kind: FileKind,
}

#[derive(Clone)]
pub(super) enum FileKind {
    Image,
    Drawing(Entity<Canvas>),
    Svg(Entity<viewer::Viewer>),
    Sheet(Entity<Sheet>),
    List(Entity<base::ListView>),
}

impl Pane {
    pub(super) fn tool(&self) -> Option<Mode> {
        match self.shown {
            Shown::Tool(mode) => Some(mode),
            Shown::Page { .. } | Shown::Settings => None,
        }
    }

    pub(super) fn page(&self) -> bool {
        matches!(self.shown, Shown::Page { .. })
    }

    pub(super) fn settings(&self) -> bool {
        matches!(self.shown, Shown::Settings)
    }

    pub(super) fn set_settings(&mut self) {
        self.shown = Shown::Settings;
    }

    pub(super) fn file(&self) -> Option<&FileView> {
        match &self.shown {
            Shown::Page { base: Base::File(file), .. } => Some(file),
            _ => None,
        }
    }

    pub(super) fn file_mut(&mut self) -> Option<&mut FileView> {
        match &mut self.shown {
            Shown::Page { base: Base::File(file), .. } => Some(file),
            _ => None,
        }
    }

    pub(super) fn listing(&self) -> Option<&nav::Listing> {
        match &self.shown {
            Shown::Page { cover: Some(Cover::Listing(listing)), .. } => Some(listing),
            _ => None,
        }
    }

    pub(super) fn listing_mut(&mut self) -> Option<&mut nav::Listing> {
        match &mut self.shown {
            Shown::Page { cover: Some(Cover::Listing(listing)), .. } => Some(listing),
            _ => None,
        }
    }

    pub(super) fn health(&self) -> Option<&super::health::HealthPage> {
        match &self.shown {
            Shown::Page { cover: Some(Cover::Health(page)), .. } => Some(page),
            _ => None,
        }
    }

    pub(super) fn health_mut(&mut self) -> Option<&mut super::health::HealthPage> {
        match &mut self.shown {
            Shown::Page { cover: Some(Cover::Health(page)), .. } => Some(page),
            _ => None,
        }
    }

    pub(super) fn listed(&self) -> bool {
        matches!(self.shown, Shown::Page { cover: Some(Cover::Listing(_) | Cover::Health(_)), .. })
    }

    pub(super) fn drop_pages(&mut self) {
        self.take_page();
    }

    pub(super) fn take_page(&mut self) -> Option<Cover> {
        match &mut self.shown {
            Shown::Page { cover, .. } if matches!(cover, Some(Cover::Listing(_) | Cover::Health(_))) => cover.take(),
            _ => None,
        }
    }

    pub(super) fn figure(&self) -> Option<&Entity<viewer::Viewer>> {
        match &self.shown {
            Shown::Page { cover: Some(Cover::Figure(figure)), .. } => Some(figure),
            _ => None,
        }
    }

    pub(super) fn set_tool(&mut self, mode: Mode) {
        self.shown = Shown::Tool(mode);
    }

    pub(super) fn put_file(&mut self, file: Option<FileView>) {
        if let Shown::Page { base, .. } = &mut self.shown {
            *base = file.map_or(Base::Note, Base::File);
        }
    }

    pub(super) fn set_cover(&mut self, new: Cover) {
        if let Shown::Page { cover, .. } = &mut self.shown {
            *cover = Some(new);
        }
    }

    pub(super) fn clear_cover(&mut self) {
        if let Shown::Page { cover, .. } = &mut self.shown {
            *cover = None;
        }
    }

    pub(super) fn clear_figure(&mut self) {
        if self.figure().is_some() {
            self.clear_cover();
        }
    }

    pub(super) fn displayed_path(&self) -> Option<&PathBuf> {
        self.file_path().or(self.path.as_ref())
    }

    pub(super) fn shows_note(&self) -> bool {
        match &self.shown {
            Shown::Page { base, cover } => {
                matches!(base, Base::Note) && !matches!(cover, Some(Cover::Listing(_) | Cover::Health(_)))
            }
            Shown::Tool(_) | Shown::Settings => false,
        }
    }

    pub(super) fn file_path(&self) -> Option<&PathBuf> {
        self.file().map(|file| &file.path)
    }

    pub(super) fn drawing(&self) -> Option<&Entity<Canvas>> {
        match self.file() {
            Some(FileView { kind: FileKind::Drawing(canvas), .. }) => Some(canvas),
            _ => None,
        }
    }

    pub(super) fn viewer(&self) -> Option<&Entity<viewer::Viewer>> {
        match self.file() {
            Some(FileView { kind: FileKind::Svg(viewer), .. }) => Some(viewer),
            _ => None,
        }
    }

    pub(super) fn list_view(&self) -> Option<&Entity<base::ListView>> {
        match self.file() {
            Some(FileView { kind: FileKind::List(list), .. }) => Some(list),
            _ => None,
        }
    }

    pub(super) fn sheet(&self) -> Option<&Entity<Sheet>> {
        match self.file() {
            Some(FileView { kind: FileKind::Sheet(sheet), .. }) => Some(sheet),
            _ => None,
        }
    }
}

impl Shell {
    pub(super) fn new_pane(theme: Theme, window: &mut Window, cx: &mut Context<Self>) -> Pane {
        let editor = cx.new(|cx| Editor::new(theme, cx));
        cx.subscribe_in(&editor, window, Self::on_editor_event).detach();
        cx.observe_in(&editor, window, |this, _, window, cx| this.sync_after_change(window, cx)).detach();
        let zone = cx.focus_handle();
        let _focus = cx.on_focus_in(&zone, window, |this, window, cx| this.focus_moved(window, cx));
        Pane {
            zone,
            _focus,
            editor,
            shown: Shown::Page { base: Base::Note, cover: None },
            path: None,
            synced: true,
            followed: String::new(),
            unsettled: false,
            preview: false,
            new_dir: None,
            fresh: false,
            dirty: false,
            stuck: false,
            canvas_dirty: false,
            base: String::new(),
            board: kanban::Board::new(cx),
            peek: false,
            said: Vec::new(),
            here: None,
        }
    }

    pub(super) fn pane_showing(&self, path: &Path) -> Option<usize> {
        self.panes
            .iter()
            .position(|pane| pane.path.as_deref() == Some(path) || pane.file_path().map(PathBuf::as_path) == Some(path))
    }

    pub(super) fn focus_pane(&mut self, pane: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.active = pane.min(self.panes.len() - 1);
        self.show_active(cx);
        if self.pane().settings() {
            window.focus(&self.settings.focus, cx);
            return cx.notify();
        }
        if let Some(figure) = self.pane().figure() {
            window.focus(&figure.focus_handle(cx), cx);
            return cx.notify();
        }
        match (self.pane().listing(), self.pane().file().map(|file| &file.kind)) {
            (_, Some(FileKind::Sheet(sheet))) => window.focus(&sheet.focus_handle(cx), cx),
            (_, Some(FileKind::List(list))) => window.focus(&list.focus_handle(cx), cx),
            (Some(listing), _) => window.focus(&listing.filter().focus_handle(cx), cx),
            (None, _) if let Some(health) = self.pane().health() => window.focus(&health.focus, cx),
            (None, Some(FileKind::Drawing(canvas))) => window.focus(&canvas.focus_handle(cx), cx),
            (None, Some(FileKind::Svg(viewer))) => window.focus(&viewer.focus_handle(cx), cx),
            (None, Some(FileKind::Image)) => window.focus(&self.pane().zone, cx),
            (None, None) => window.focus(&self.pane().editor.focus_handle(cx), cx),
        }
        cx.notify();
    }

    pub(super) fn has_note(&self, cx: &App) -> bool {
        self.pane().path.is_some() || !self.pane().editor.read(cx).text().is_empty()
    }

    pub(super) fn tab_has_focus(&self, tab: usize, window: &Window, cx: &App) -> bool {
        let pane = &self.panes[tab];
        let file = match pane.file().map(|file| &file.kind) {
            Some(FileKind::Sheet(sheet)) => sheet.focus_handle(cx).is_focused(window),
            Some(FileKind::List(list)) => list.read(cx).has_keys(window, cx),
            Some(FileKind::Drawing(canvas)) => canvas.focus_handle(cx).is_focused(window),
            Some(FileKind::Svg(viewer)) => viewer.focus_handle(cx).is_focused(window),
            _ => false,
        };
        file || pane.zone.is_focused(window)
            || pane.editor.read(cx).has_keys(window, cx)
            || pane.figure().is_some_and(|figure| figure.focus_handle(cx).is_focused(window))
            || pane.listing().is_some_and(|listing| listing.filter().focus_handle(cx).is_focused(window))
            || pane.health().is_some_and(|health| health.focus.is_focused(window))
    }

    pub(super) fn show_active(&mut self, cx: &mut Context<Self>) {
        let group = self.group();
        self.show_tab(group, self.active, cx);
    }

    pub(super) fn show_tab(&mut self, group: usize, tab: usize, cx: &mut Context<Self>) {
        let was = std::mem::replace(&mut self.groups[group].shown, tab);
        if was != tab && was < self.panes.len() {
            self.panes[was].editor.update(cx, |editor, _| editor.rest());
            self.in_pane(was, |this| this.settle_title(false, cx));
        }
    }

    pub(super) fn group_of(&self, tab: usize) -> usize {
        self.groups.iter().position(|group| group.tabs.contains(&tab)).unwrap_or(0)
    }

    pub(super) fn group(&self) -> usize {
        self.group_of(self.active)
    }

    pub(super) fn focus_group(&mut self, group: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(shown) = self.groups.get(group).map(|group| group.shown) {
            self.focus_pane(shown, window, cx);
        }
    }

    pub(super) fn add_pane(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.room_beside(self.group(), side, cx) {
            return false;
        }
        self.nav.give_note_room();
        let (group, pane) = (self.group(), Self::new_pane(self.theme, window, cx));
        self.panes.push(pane);
        let tab = self.panes.len() - 1;
        self.split_off(group, side, tab);
        self.push_names_to(tab..tab + 1, cx);
        self.push_dirs(cx);
        window.focus(&self.pane().editor.focus_handle(cx), cx);
        cx.notify();
        true
    }

    fn split_off(&mut self, group: usize, side: Side, tab: usize) {
        self.layout.split(group, side, self.groups.len());
        self.groups.push(Group::of(tab));
        self.zoomed = None;
        self.active = tab;
    }

    fn fits(&self, group: usize, side: Side) -> bool {
        let area = self.pane_box.get().size;
        if area.width <= px(0.) {
            return true;
        }
        let rect = self.layout.rects().into_iter().find(|(g, _)| *g == group).map_or_else(Default::default, |(_, r)| r);
        match side.axis() {
            layout::Axis::Row => area.width * rect.w / 2. >= MIN_PANE,
            layout::Axis::Column => area.height * rect.h / 2. >= MIN_PANE_H,
        }
    }

    fn may_fold(&self, side: Side) -> bool {
        side.axis() == layout::Axis::Row && self.groups.len() == 1 && self.nav.panel() == Panel::Split
    }

    fn room_beside(&mut self, group: usize, side: Side, cx: &mut Context<Self>) -> bool {
        let fits = self.fits(group, side);
        if !fits && self.may_fold(side) {
            self.nav.set_panel(Panel::Rail);
            self.nav.save();
            return true;
        }
        if !fits {
            self.say(
                Tone::Info,
                tr(
                    "No room for another pane there: make the window bigger, or close a pane",
                    "Pas de place pour un volet de plus ici : agrandissez la fenêtre, ou fermez un volet",
                ),
                cx,
            );
        }
        fits
    }

    pub(super) fn focus_side(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        if self.zoomed.is_none()
            && let Some(group) = self.layout.neighbour(self.group(), side)
        {
            self.focus_group(group, window, cx);
        }
    }

    pub(super) fn tab_to_side(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        let (from, tab) = (self.group(), self.active);
        let to = match self.layout.neighbour(from, side).filter(|_| self.zoomed.is_none()) {
            Some(to) => Place::Bar(
                to,
                self.groups[to].tabs.iter().position(|t| *t == self.groups[to].shown).map_or(0, |at| at + 1),
            ),
            None => Place::Split(from, side),
        };
        self.place_tab(tab, to, window, cx);
    }

    pub(super) fn can_place(&mut self, tab: usize, to: Place, quiet: bool, cx: &mut Context<Self>) -> bool {
        match to {
            Place::Bar(group, _) => group < self.groups.len(),
            Place::Split(group, side) => {
                (group != self.group_of(tab) || self.groups[group].tabs.len() > 1)
                    && match quiet {
                        true => self.fits(group, side) || self.may_fold(side),
                        false => self.room_beside(group, side, cx),
                    }
            }
        }
    }

    pub(super) fn drop_tab_on_pane(
        &mut self,
        tab: usize,
        group: usize,
        zone: Zone,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let to = match zone {
            Zone::Center if self.group_of(tab) == group => return,
            Zone::Center => Place::Bar(
                group,
                self.groups[group].tabs.iter().position(|t| *t == self.groups[group].shown).map_or(0, |at| at + 1),
            ),
            Zone::Edge(side) => Place::Split(group, side),
        };
        self.place_tab(tab, to, window, cx);
    }

    pub(super) fn aim_pane(
        &mut self,
        group: usize,
        tab: Option<usize>,
        bounds: Bounds<Pixels>,
        at: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let inside = bounds.contains(&at);
        let zone = inside.then(|| {
            let p = at - bounds.origin;
            layout::zone(
                f32::from(p.x),
                f32::from(p.y),
                f32::from(bounds.size.width),
                f32::from(bounds.size.height),
                80.,
            )
        });
        let aim = zone
            .filter(|zone| match (*zone, tab) {
                (Zone::Center, Some(tab)) => self.group_of(tab) != group,
                (Zone::Center, None) => true,
                (Zone::Edge(side), Some(tab)) => self.can_place(tab, Place::Split(group, side), true, cx),
                (Zone::Edge(side), None) => self.fits(group, side) || self.may_fold(side),
            })
            .map(|zone| (group, zone));
        if (inside || self.pane_aim.is_some_and(|(over, _)| over == group)) && aim != self.pane_aim {
            self.pane_aim = aim;
            cx.notify();
        }
    }

    pub(super) fn place_tab(&mut self, tab: usize, to: Place, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_place(tab, to, false, cx) {
            return;
        }
        let from = self.group_of(tab);
        let group = &mut self.groups[from];
        let was = group.tabs.iter().position(|t| *t == tab).unwrap_or(0);
        group.tabs.remove(was);
        if let Some(&next) = group.tabs.get(was.min(group.tabs.len().saturating_sub(1))) {
            group.shown = next;
        }
        match to {
            Place::Bar(into, at) => {
                let at = if into == from && at > was { at - 1 } else { at };
                let tabs = &mut self.groups[into].tabs;
                tabs.insert(at.min(tabs.len()), tab);
                self.show_tab(into, tab, cx);
            }
            Place::Split(group, side) => self.split_off(group, side, tab),
        }
        if self.groups[from].tabs.is_empty() {
            self.groups.remove(from);
            self.layout.remove(from);
            self.zoomed = None;
        }
        self.focus_pane(tab, window, cx);
        cx.notify();
    }

    pub(super) fn toggle_zoom(&mut self, cx: &mut Context<Self>) {
        self.zoomed = match self.zoomed {
            None if self.groups.len() > 1 => Some(self.group()),
            _ => None,
        };
        cx.notify();
    }

    pub(super) fn alone(&self) -> Option<usize> {
        self.zoomed.or_else(|| self.crowded_in(self.pane_box.get().size).then(|| self.group()))
    }

    pub(super) fn crowded_in(&self, area: Size<Pixels>) -> bool {
        let rects: Vec<_> = self.layout.rects().into_iter().map(|(_, r)| r).collect();
        crowded(self.groups.len() > 1, &rects, area)
    }

    pub(super) fn corner_group(&self) -> usize {
        if self.right_open() && self.right_width() > px(0.) {
            return usize::MAX;
        }
        match self.alone() {
            Some(group) => group,
            None => self
                .layout
                .rects()
                .into_iter()
                .filter(|(_, r)| r.y < 1e-3)
                .max_by(|a, b| a.1.right().total_cmp(&b.1.right()))
                .map_or(0, |(g, _)| g),
        }
    }

    pub(super) fn add_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let group = self.group();
        let pane = Self::new_pane(self.theme, window, cx);
        self.panes.push(pane);
        let tab = self.panes.len() - 1;
        let at = self.groups[group].tabs.iter().position(|t| *t == self.active).map_or(0, |at| at + 1);
        self.groups[group].tabs.insert(at, tab);
        self.show_tab(group, tab, cx);
        self.active = tab;
        self.push_names_to(self.active..self.active + 1, cx);
        self.push_dirs(cx);
        cx.notify();
    }

    pub(super) fn spare_tab(&self, cx: &App) -> bool {
        let pane = self.pane();
        pane.page()
            && (pane.preview
                || (pane.path.is_none() || pane.fresh)
                    && pane.file().is_none()
                    && !pane.listed()
                    && pane.editor.read(cx).text().is_empty())
    }

    pub(super) fn fresh_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.spare_tab(cx) {
            self.add_tab(window, cx);
        }
    }

    pub(super) fn open(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        match self.pane_showing(path) {
            Some(tab) => {
                self.active = tab;
                if self.pane().path.as_deref() == Some(path) {
                    self.set_file(None, cx);
                    self.pane_mut().drop_pages();
                }
                (self.pane_mut().peek, self.pane_mut().preview) = (false, false);
                self.touch(path);
            }
            None => {
                let (from, spare) = (self.active, self.spare_tab(cx));
                if !spare {
                    self.add_tab(window, cx);
                }
                self.open_note(path, cx);
                if !spare && self.pane().path.is_none() && self.pane().file().is_none() {
                    self.close_tab(self.active, window, cx);
                    self.active = from;
                }
            }
        }
        self.focus_pane(self.active, window, cx);
    }

    pub(super) fn cycle_tab(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let tabs = &self.groups[self.group()].tabs;
        let Some(at) = tabs.iter().position(|t| *t == self.active) else { return };
        let next = if forward { (at + 1) % tabs.len() } else { (at + tabs.len() - 1) % tabs.len() };
        let tab = tabs[next];
        self.focus_pane(tab, window, cx);
    }

    pub(super) fn move_tab(&mut self, right: bool, cx: &mut Context<Self>) {
        let group = self.group();
        let tabs = &mut self.groups[group].tabs;
        let Some(at) = tabs.iter().position(|t| *t == self.active) else { return };
        let to = if right { at + 1 } else { at.wrapping_sub(1) };
        if to < tabs.len() {
            tabs.swap(at, to);
            cx.notify();
        }
    }

    pub(super) fn remove_tab(&mut self, tab: usize) {
        let (group, was_active) = (self.group_of(tab), self.active == tab);
        let mut group = group;
        if self.groups[group].tabs.len() == 1 && self.groups.len() > 1 {
            let heir = [Side::Left, Side::Right, Side::Up, Side::Down]
                .into_iter()
                .find_map(|side| self.layout.neighbour(group, side));
            self.layout.remove(group);
            self.zoomed = None;
            group = heir.map_or(0, |heir| if heir > group { heir - 1 } else { heir });
        }
        self.panes.remove(tab);
        let fix = |t: usize| if t > tab { t - 1 } else { t };
        for each in &mut self.groups {
            if let Some(at) = each.tabs.iter().position(|t| *t == tab) {
                each.tabs.remove(at);
                if each.shown == tab && !each.tabs.is_empty() {
                    each.shown = each.tabs[at.min(each.tabs.len() - 1)];
                }
            }
            each.tabs.iter_mut().for_each(|t| *t = fix(*t));
            each.shown = fix(each.shown);
            each.seen = None;
        }
        self.groups.retain(|each| !each.tabs.is_empty());
        self.active = match was_active {
            true => self.groups[group.min(self.groups.len() - 1)].shown,
            false => fix(self.active),
        };
    }

    pub(super) fn split(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        if self.vault.is_some() && self.add_pane(side, window, cx) {
            self.show_palette("", window, cx);
        }
    }

    pub(super) fn open_aside(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(pane) = self.pane_showing(path) {
            return self.focus_pane(pane, window, cx);
        }
        self.zoomed = None;
        let group = self.group();
        match self.layout.neighbour(group, Side::Right).or_else(|| self.layout.neighbour(group, Side::Left)) {
            Some(beside) => self.active = self.groups[beside].shown,
            None => _ = self.add_pane(Side::Right, window, cx),
        }
        self.open_from_nav(path, window, cx);
    }

    pub(super) fn drop_on_pane(
        &mut self,
        group: usize,
        zone: Zone,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(shown) = self.groups.get(group).map(|group| group.shown) else { return };
        if !path.is_dir()
            && let Some(tab) = self.pane_showing(path)
        {
            return self.focus_pane(tab, window, cx);
        }
        self.active = shown;
        if let Zone::Edge(side) = zone {
            self.add_pane(side, window, cx);
        }
        match path.is_dir() {
            true => self.open_listing(path.to_path_buf(), window, cx),
            false => self.open_from_nav(path, window, cx),
        }
    }

    pub(super) fn close_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.panes.len() < 2 {
            return false;
        }
        if !self.leave(cx) {
            self.focus_pane(self.active, window, cx);
            return false;
        }
        self.forget_active();
        self.focus_pane(self.active, window, cx);
        true
    }

    fn forget_active(&mut self) {
        if let Some(path) = self.pane().displayed_path().cloned() {
            self.closed.retain(|p| *p != path);
            self.closed.push(path);
            if self.closed.len() > CLOSED_KEPT {
                self.closed.remove(0);
            }
        }
        self.remove_tab(self.active);
    }

    pub(super) fn close_tabs(
        &mut self,
        tabs: &[usize],
        keep: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = |this: &Self, tab: usize| this.panes.get(tab).map(|pane| pane.editor.entity_id());
        let find = |this: &Self, id| this.panes.iter().position(|pane: &Pane| pane.editor.entity_id() == id);
        let targets: Vec<_> = tabs.iter().filter_map(|&tab| id(self, tab)).collect();
        let keep = keep.and_then(|tab| id(self, tab));
        let mut failed = None;
        for target in targets {
            let Some(tab) = find(self, target) else { continue };
            self.active = tab;
            if self.panes.len() == 1 && self.spare_tab(cx) {
                continue;
            }
            if !self.leave(cx) {
                failed.get_or_insert(target);
                continue;
            }
            if self.panes.len() == 1 {
                self.add_tab(window, cx);
                self.active = find(self, target).unwrap_or(tab);
            }
            self.forget_active();
        }
        let to = failed.or(keep).and_then(|id| find(self, id)).unwrap_or(self.active);
        self.focus_pane(to, window, cx);
    }

    pub(super) fn may_close_window(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        for tab in 0..self.panes.len() {
            let kept = self.in_pane(tab, |this| {
                this.keep_card(cx);
                this.flush_one(cx)
            });
            if !kept {
                self.focus_pane(tab, window, cx);
                return false;
            }
        }
        self.each_pane(|this| {
            this.settle_title(true, cx);
            this.drop_if_empty(cx);
        });
        true
    }

    pub(super) fn reopen_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        while let Some(path) = self.closed.pop() {
            if path.exists() {
                return self.open_from_nav(&path, window, cx);
            }
        }
    }

    pub(super) fn restore_panes(
        &mut self,
        tree: Option<Node>,
        saved: Vec<(Vec<PathBuf>, usize)>,
        current: bool,
        root: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut seen = std::collections::HashSet::new();
        let mut groups: Vec<(Vec<PathBuf>, usize)> = saved
            .into_iter()
            .map(|(tabs, shown)| {
                let want = tabs.get(shown).cloned();
                let tabs: Vec<PathBuf> = tabs
                    .into_iter()
                    .filter(|p| {
                        (p.is_file() && p.starts_with(root)
                            || tool_of(p).is_some()
                            || p.as_os_str() == settings_page::TAB)
                            && seen.insert(p.clone())
                    })
                    .collect();
                let shown = want.and_then(|want| tabs.iter().position(|p| *p == want)).unwrap_or(0);
                (tabs, shown)
            })
            .collect();
        if groups.is_empty() {
            groups.push((Vec::new(), 0));
        }
        if groups[0].0.is_empty() && !current {
            groups[0].0.extend(self.recent.iter().find(|p| !seen.contains(*p)).cloned());
        }
        let mut tree =
            tree.filter(|tree| tree.panes().len() == groups.len()).unwrap_or_else(|| Node::row(groups.len(), 0.5));
        let mut kept = 0;
        for (n, (tabs, shown)) in groups.into_iter().enumerate() {
            if n > 0 {
                if tabs.is_empty() {
                    tree.remove(kept);
                    continue;
                }
                let pane = Self::new_pane(self.theme, window, cx);
                self.panes.push(pane);
                self.active = self.panes.len() - 1;
                self.groups.push(Group::of(self.active));
                self.push_names_to(self.active..self.active + 1, cx);
            }
            kept += 1;
            let mut opened = Vec::new();
            for (i, path) in tabs.iter().enumerate() {
                if i > 0 {
                    self.add_tab(window, cx);
                }
                match tool_of(path) {
                    Some(tool) => self.pane_mut().set_tool(tool),
                    None if path.as_os_str() == settings_page::TAB => {
                        self.pane_mut().set_settings();
                        self.prepare_settings(window, cx);
                    }
                    None => self.open_note(path, cx),
                }
                opened.push(self.active);
            }
            if let Some(&tab) = opened.get(shown) {
                self.active = tab;
                self.show_active(cx);
            }
        }
        self.layout = tree;
        self.focus_group(0, window, cx);
    }

    pub(super) fn panes_state(&self) -> String {
        let mut state = format!("v3 {}\n", self.layout.write());
        for group in &self.groups {
            let tabs: Vec<String> = group
                .tabs
                .iter()
                .filter_map(|&tab| {
                    let pane = &self.panes[tab];
                    let path = match pane.tool() {
                        Some(tool) => format!("@{}", tool.name()),
                        None if pane.settings() => settings_page::TAB.to_string(),
                        None => pane.displayed_path()?.display().to_string(),
                    };
                    Some(format!("{}{path}", if tab == group.shown { "*" } else { "" }))
                })
                .collect();
            state.push_str(&tabs.join("\t"));
            state.push('\n');
        }
        state
    }

    pub(super) fn in_pane<R>(&mut self, pane: usize, act: impl FnOnce(&mut Self) -> R) -> R {
        let active = std::mem::replace(&mut self.active, pane);
        let done = act(self);
        self.active = active.min(self.panes.len() - 1);
        done
    }

    pub(super) fn each_pane(&mut self, mut act: impl FnMut(&mut Self)) {
        for pane in 0..self.panes.len() {
            self.in_pane(pane, &mut act);
        }
    }

    pub(super) fn shown_sheet(&self) -> Option<Entity<Sheet>> {
        self.pane().sheet().cloned()
    }

    pub(super) fn flush_sheet(&mut self, cx: &mut Context<Self>) -> bool {
        self.pane().sheet().is_none_or(|sheet| sheet.update(cx, |sheet, cx| sheet.flush(cx)))
    }

    pub(super) fn set_file(&mut self, file: Option<FileView>, cx: &mut Context<Self>) -> bool {
        let leaving = self.pane().file().is_some_and(|old| file.as_ref().is_none_or(|new| new.path != old.path));
        if leaving && self.pane().sheet().is_some() {
            if !self.pane().peek {
                self.mark_place(cx);
            }
            if !self.flush_sheet(cx) {
                return false;
            }
        }
        if leaving {
            self.keep_cell(cx);
        }
        if leaving && !self.flush_canvas(cx) {
            return false;
        }
        if file.as_ref().is_some_and(|new| self.pane().file_path() != Some(&new.path)) && !self.pane().peek {
            self.grab = true;
        }
        self.pane_mut().put_file(file);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_panes_read_in_every_format() {
        let read = |text: &str| {
            let (tree, groups) = read_panes(text);
            (tree.map(|tree| tree.write()), groups)
        };
        let one = |path: &str| (vec![PathBuf::from(path)], 0);
        assert_eq!(read(""), (Some("0".into()), vec![]));
        assert_eq!(read("0.4\n\n"), (Some("0".into()), vec![]));
        assert_eq!(read("0.4\n/v/B.md\n"), (Some("row(0.4 0, 0.6 1)".into()), vec![(vec![], 0), one("/v/B.md")]));
        assert_eq!(
            read("v2 7\n/v/A.md\t*/v/B c.md\n*/v/D.md\n"),
            (
                Some("row(0.5 0, 0.5 1)".into()),
                vec![(vec![PathBuf::from("/v/A.md"), PathBuf::from("/v/B c.md")], 1), one("/v/D.md")]
            )
        );
        assert_eq!(read("v2 0.5\n/v/A.md\n\n"), (Some("row(0.5 0, 0.5 1)".into()), vec![one("/v/A.md"), (vec![], 0)]));
        let three = "/v/A.md\n/v/B.md\n/v/C.md\n";
        assert_eq!(
            read(&format!("v3 row(0.5 0, 0.5 col(0.3 1, 0.7 2))\n{three}")).0,
            Some("row(0.5 0, 0.5 col(0.3 1, 0.7 2))".into())
        );
        assert_eq!(read(&format!("v3 row(0.5 0, 0.5 1)\n{three}")).0, None);
        assert_eq!(
            read(&format!("v3 grid(0.5 0, 0.5 1, 2)\n{three}")),
            (None, vec![one("/v/A.md"), one("/v/B.md"), one("/v/C.md")])
        );
        assert_eq!(read("v3 row(0.3 0, 0.1 1)\n/v/A.md\n/v/B.md\n").0, Some("row(0.75 0, 0.25 1)".into()));
    }
}
