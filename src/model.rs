//! The app's shared world, the same for every layout: spaces, each with
//! tabs (named pieces of work), each tab holding its terminals and
//! how they're split. Plus which pane has focus and agent attention (done vs
//! seen) with Herdr's rollup. Pure data; the window drives it.

use crate::layout::{Axis, Content, Node};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};

/// A named piece of work in a space: its terminals and how they're split.
#[derive(Clone, Debug)]
pub struct Tab {
    pub id: String,
    pub name: String,
    /// The arrangement: a row/column tree of terminal blocks. Its id is the tab's.
    pub root: Node,
    pub focused: Option<String>,
    /// Panes focused before, most recent last: closing the focused pane goes back.
    pub before: Vec<String>,
    pub zoomed: Option<String>,
    /// Put away (ms since the epoch): out of the lists, still running. Comes
    /// back when it's shown or one of its agents needs the person.
    pub settled: Option<u64>,
    /// Each nested-tab stack's shown member as the machine's document has it,
    /// by stack id: what a window with no choice of its own shows. A stack's
    /// `active` in `root` is this window's choice, which stays out of the
    /// document (ushineko spec 001, D4).
    pub doc_active: BTreeMap<String, String>,
    /// Fields of its document entry this build doesn't read (a newer build's),
    /// written back as they were.
    pub rest: serde_json::Map<String, serde_json::Value>,
}

/// A place to work, plus the folder its new terminals start in.
#[derive(Clone, Debug)]
pub struct Space {
    pub id: String,
    /// The name someone gave it; empty: named after where its first
    /// terminal is (Herdr's way, `Model::space_name`).
    pub name: String,
    pub folder: String,
    /// The machine its terminals run on (`hc machine ls`); None: this one.
    pub machine: Option<String>,
    pub tabs: Vec<Tab>,
    /// The selected tab.
    pub active: Option<String>,
    /// Fields of its document entry this build doesn't read (a newer build's),
    /// written back as they were.
    pub rest: serde_json::Map<String, serde_json::Value>,
}

/// A closed space, so opening it again doesn't ask for its name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Recent {
    pub name: String,
    pub folder: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Alert {
    /// Needs the person (blocked or error).
    Blocked,
    /// Finished while the person wasn't looking.
    Done,
}

/// What core and the user's attention say about one terminal.
#[derive(Clone, Debug, Default)]
pub struct Agent {
    /// The program's 7501 word (working, idle, done, blocked, error), if it reports.
    pub word: Option<String>,
    /// The agent's name from its 7501 report (`app`), e.g. "claude-code".
    pub app: Option<String>,
    /// Whether the person has seen it since it last stopped working.
    pub seen: bool,
    /// Core's turn counter: goes up each time it stops working.
    pub turn: u64,
    /// The last turn a person looked at on any client (`herdr.seen`, docs/labels.md).
    /// None: no client shares it yet, so `seen` decides.
    pub seen_turn: Option<u64>,
    /// Bumped on every state change (for "most recent" ordering).
    pub seq: u64,
    /// When the state last changed, ms since the epoch (0: not since the app started).
    pub since: u64,
}

#[derive(Default)]
pub struct Model {
    pub spaces: Vec<Space>,
    /// The selected space.
    pub active: Option<String>,
    pub recent: Vec<Recent>,
    /// Each pane's live folder, for its display name.
    pub pane_folders: BTreeMap<String, String>,
    pub agents: HashMap<String, Agent>,
    seq: u64,
    /// Where each terminal works now: its repo (worktrees included) and branch.
    pub folder_info: HashMap<String, FolderInfo>,
    /// Each terminal pane's own text size in this window, as px added to the app's
    /// (ushineko spec 002), by pane id: window-private, like focus.
    pub fonts: BTreeMap<String, f32>,
}

/// Herdr's attention priority: blocked > done > working > idle > nothing.
pub fn priority(status: Option<&str>) -> u8 {
    match status {
        Some("blocked") => 4,
        Some("done") => 3,
        Some("working") => 2,
        Some("idle") => 1,
        _ => 0,
    }
}

impl Tab {
    /// A tab with one terminal pane.
    pub fn new(id: &str, name: &str, pane_id: &str, address: &str) -> Tab {
        Tab::with_pane(id, name, pane(pane_id, address))
    }

    /// A tab with one pane (a terminal or a mod).
    pub fn with_pane(id: &str, name: &str, pane: Node) -> Tab {
        Tab {
            id: id.to_owned(),
            name: name.to_owned(),
            focused: Some(pane.id.clone()),
            before: Vec::new(),
            root: Node::container(id, Axis::Row, vec![pane]),
            zoomed: None,
            settled: None,
            doc_active: BTreeMap::new(),
            rest: Default::default(),
        }
    }

    /// Focuses a pane and remembers the one it leaves. A zoomed tab shows the
    /// pane it focuses, never a hidden one; a hidden member of a nested-tab
    /// stack is shown first (ushineko spec 001, R3).
    pub fn focus(&mut self, pane: &str) {
        self.root.reveal(pane);
        if self.zoomed.is_some() {
            self.zoomed = Some(self.root.slot_of(pane));
        }
        if let Some(old) = self.focused.take().filter(|o| o != pane) {
            self.before.retain(|p| *p != old && p != pane);
            self.before.push(old);
            if self.before.len() > 32 {
                self.before.remove(0);
            }
        }
        self.focused = Some(pane.to_owned());
    }

    /// The focused pane, else the first drawn one (a stack's hidden members are not).
    pub fn focused_pane(&self) -> Option<String> {
        self.focused.clone().filter(|p| self.root.find(p).is_some()).or_else(|| self.first_drawn())
    }

    /// The first pane drawn (stacks' hidden members skipped), else the first pane.
    pub fn first_drawn(&self) -> Option<String> {
        let drawn = self.root.visible_blocks();
        self.root.panes().into_iter().find(|p| drawn.iter().any(|d| d.id == p.id)).or_else(|| self.root.panes().first().copied()).map(|n| n.id.clone())
    }

    /// Whether pane `id` is drawn in this tab's tree (not a stack's hidden member).
    pub fn drawn(&self, id: &str) -> bool {
        self.root.visible_blocks().iter().any(|n| n.id == id)
    }

    /// What's drawn: only the zoomed pane when one is zoomed.
    pub fn shown(&self) -> &Node {
        self.zoomed.as_deref().and_then(|z| self.root.find(z)).unwrap_or(&self.root)
    }
}

impl Space {
    pub fn tab(&self, id: &str) -> Option<&Tab> {
        self.tabs.iter().find(|c| c.id == id)
    }

    /// The selected tab, else the first.
    pub fn active_tab(&self) -> Option<&Tab> {
        self.active.as_deref().and_then(|a| self.tab(a)).or(self.tabs.first())
    }

    fn select(&mut self, ctx: &str) {
        if self.tab(ctx).is_some() {
            self.active = Some(ctx.to_owned());
        }
    }
}

impl Model {
    pub fn fresh_id(&mut self, prefix: &str) -> String {
        use std::hash::{BuildHasher, Hasher};
        let random = || std::collections::hash_map::RandomState::new().build_hasher().finish();
        format!("{prefix}{:016x}{:016x}", random(), random())
    }

    pub fn fresh_id_on(&mut self, prefix: &str, machine: Option<&str>) -> String {
        crate::mirror::qualify(&self.fresh_id(prefix), machine)
    }

    /// Machine blocks have one order on every screen; order inside each stays shared.
    pub fn order_spaces(&mut self) {
        self.spaces.sort_by(|a, b| a.machine.cmp(&b.machine));
    }

    pub fn move_space(&mut self, id: &str, index: usize) -> bool {
        self.order_spaces();
        let Some(from) = self.spaces.iter().position(|s| s.id == id) else { return false };
        let machine = self.spaces[from].machine.clone();
        let first = self.spaces.iter().position(|s| s.machine == machine).unwrap();
        let last = self.spaces.iter().rposition(|s| s.machine == machine).unwrap();
        let to = index.saturating_sub(1).clamp(first, last);
        let space = self.spaces.remove(from);
        self.spaces.insert(to, space);
        true
    }

    /// Moves a tab within its space (1 = first). Only a tab id: not `space_of`, which also
    /// finds the space of a pane or container, and those have no place in `tabs`.
    pub fn move_tab(&mut self, id: &str, index: usize) -> bool {
        let Some((p, from)) = self.spaces.iter_mut().find_map(|p| p.tabs.iter().position(|c| c.id == id).map(|from| (p, from))) else { return false };
        let tab = p.tabs.remove(from);
        let to = index.saturating_sub(1).min(p.tabs.len());
        p.tabs.insert(to, tab);
        true
    }

    /// Moves a tab `by` places, skipping settled tabs as `tab.next` does, wrapping at
    /// either end.
    pub fn shift_tab(&mut self, id: &str, by: i64) -> bool {
        let Some(p) = self.spaces.iter().find(|p| p.tabs.iter().any(|c| c.id == id)) else { return false };
        let shown: Vec<_> = p.tabs.iter().enumerate().filter(|(_, c)| c.settled.is_none() || c.id == id).map(|(i, _)| i).collect();
        let from = shown.iter().position(|&i| p.tabs[i].id == id).unwrap();
        let n = shown.len() as i64;
        let to = shown[(from as i64 + by.rem_euclid(n)).rem_euclid(n) as usize];
        self.move_tab(id, to + 1)
    }

    pub fn active_index(&self) -> Option<usize> {
        let id = self.active.as_deref()?;
        self.spaces.iter().position(|p| p.id == id).or((!self.spaces.is_empty()).then_some(0))
    }

    pub fn active_space(&self) -> Option<&Space> {
        self.active_index().map(|i| &self.spaces[i])
    }

    pub fn active_tab(&self) -> Option<&Tab> {
        self.active_space()?.active_tab()
    }

    pub fn space(&self, id: &str) -> Option<&Space> {
        self.spaces.iter().find(|p| p.id == id)
    }

    pub fn space_mut(&mut self, id: &str) -> Option<&mut Space> {
        self.spaces.iter_mut().find(|p| p.id == id)
    }

    pub fn tabs(&self) -> impl Iterator<Item = &Tab> {
        self.spaces.iter().flat_map(|p| p.tabs.iter())
    }

    pub fn tab(&self, id: &str) -> Option<&Tab> {
        self.tabs().find(|c| c.id == id)
    }

    pub fn tab_mut(&mut self, id: &str) -> Option<&mut Tab> {
        self.spaces.iter_mut().flat_map(|p| p.tabs.iter_mut()).find(|c| c.id == id)
    }

    /// The space holding a tab or a node inside one.
    pub fn space_of(&self, node: &str) -> Option<&Space> {
        self.spaces.iter().find(|p| p.tabs.iter().any(|c| c.id == node || c.root.find(node).is_some()))
    }

    /// The tab holding a node (pane, container).
    pub fn tab_of(&self, node: &str) -> Option<&Tab> {
        self.tabs().find(|c| c.root.find(node).is_some())
    }

    fn tab_of_mut(&mut self, node: &str) -> Option<&mut Tab> {
        self.spaces.iter_mut().flat_map(|p| p.tabs.iter_mut()).find(|c| c.root.find(node).is_some())
    }

    /// Adds a space at the end and selects it.
    /// What a space is called: its name, else its first terminal's checkout
    /// (a worktree's own folder; outside git its folder), as Herdr names workspaces.
    pub fn space_name(&self, p: &Space, home: &str) -> String {
        if !p.name.is_empty() {
            return p.name.clone();
        }
        let first = p.tabs.iter().flat_map(|c| c.root.terminals()).next();
        let folder = first
            .and_then(|n| n.terminal().and_then(|a| self.folder_info.get(a)).map(|f| f.top.clone()).or_else(|| self.pane_folders.get(&n.id).cloned()))
            .unwrap_or_else(|| p.folder.clone());
        folder_name(&folder, home)
    }

    /// What a tab is called: its name, else its place in its space (1, 2, ...).
    pub fn tab_name(p: &Space, c: &Tab) -> String {
        if !c.name.is_empty() {
            return c.name.clone();
        }
        (p.tabs.iter().position(|x| x.id == c.id).unwrap_or(0) + 1).to_string()
    }

    pub fn add_space(&mut self, id: &str, name: &str, folder: &str, ctx: Tab) {
        self.insert_space(id, name, folder, ctx, true);
    }

    /// Adds a space without showing it; with no space shown yet, it is shown.
    pub fn add_space_unshown(&mut self, id: &str, name: &str, folder: &str, ctx: Tab) {
        self.insert_space(id, name, folder, ctx, false);
    }

    fn insert_space(&mut self, id: &str, name: &str, folder: &str, ctx: Tab, show: bool) {
        let show = show || self.active_index().is_none();
        let active = Some(ctx.id.clone());
        self.spaces.push(Space { id: id.to_owned(), name: name.to_owned(), folder: folder.to_owned(), machine: None, tabs: vec![ctx], active, rest: Default::default() });
        self.recent.retain(|r| r.name != name);
        if show {
            self.active = Some(id.to_owned());
        }
    }

    /// Adds a tab after the space's selected one and selects it (not the space).
    pub fn add_tab(&mut self, space: &str, ctx: Tab) -> bool {
        self.insert_tab(space, ctx, true)
    }

    /// Adds a tab at the end of the space, so several keep their order; its selected tab stays.
    pub fn add_tab_unselected(&mut self, space: &str, ctx: Tab) -> bool {
        self.insert_tab(space, ctx, false)
    }

    fn insert_tab(&mut self, space: &str, ctx: Tab, select: bool) -> bool {
        let Some(p) = self.space_mut(space) else { return false };
        if !select {
            p.tabs.push(ctx);
            return true;
        }
        let at = p.active.as_deref().and_then(|a| p.tabs.iter().position(|c| c.id == a)).map_or(p.tabs.len(), |i| i + 1);
        p.active = Some(ctx.id.clone());
        p.tabs.insert(at, ctx);
        true
    }

    /// Splits `target` (a pane) with a new terminal pane and focuses it.
    pub fn split(&mut self, target: &str, axis: Axis, new_pane: &str, address: &str) -> bool {
        self.split_with(target, axis, pane(new_pane, address))
    }

    pub fn split_terminal_unfocused(&mut self, target: &str, axis: Axis, new_pane: &str, address: &str) -> bool {
        self.insert_split(target, axis, pane(new_pane, address), false)
    }

    /// Splits a pane with any block: a terminal, or a mod (a viewer beside the shell).
    pub fn split_with(&mut self, target: &str, axis: Axis, block: Node) -> bool {
        self.insert_split(target, axis, block, true)
    }

    fn insert_split(&mut self, target: &str, axis: Axis, block: Node, focus: bool) -> bool {
        let machine = self.space_of(target).and_then(|s| s.machine.clone());
        let container = self.fresh_id_on("s", machine.as_deref());
        let new_pane = block.id.clone();
        let Some(c) = self.tab_of_mut(target) else { return false };
        // A stack's member splits the stack's place: the new pane goes beside it.
        let slot = c.root.slot_of(target);
        if !c.root.split(&slot, axis, block, container) {
            return false;
        }
        if focus {
            c.zoomed = None;
            c.focus(&new_pane);
        }
        true
    }

    /// Puts `block` into `target`'s nested-tab stack, after its shown member, making
    /// a stack of `target`'s place if it isn't in one (ushineko spec 001, R1).
    /// `show`: the new member is shown and focused.
    pub fn stack_with(&mut self, target: &str, block: Node, show: bool) -> bool {
        let machine = self.space_of(target).and_then(|s| s.machine.clone());
        let stack_id = self.fresh_id_on("st", machine.as_deref());
        let new_pane = block.id.clone();
        let Some(c) = self.tab_of_mut(target) else { return false };
        let new_stack = c.root.slot_of(target) == target;
        if !c.root.stack(target, block, stack_id.clone()) {
            return false;
        }
        if show {
            c.focus(&new_pane);
        }
        // A stack made here: the member it first shows is the document's; switching
        // in this window afterwards stays out of the document (D4).
        if new_stack {
            c.doc_active.insert(stack_id, if show { new_pane } else { target.to_owned() });
        }
        true
    }

    /// Where terminal `address`, asked into the stack of `target` as pane `pane`
    /// (terminal.keep, place "stack"), is now, and the move that puts it there
    /// (ushineko spec 008). Another window seeing its labels before this one's layout
    /// adopts it, split beside a pane of the tab; whichever layout is written last
    /// stays. An adopted pane goes into the stack, the stack showing what it showed
    /// (`show`: the new member).
    pub fn restack(&mut self, address: &str, target: &str, pane: &str, show: bool) -> Restack {
        if self.tab_of(target).is_none() { return Restack::Gone; }
        let Some(have) = self.pane_of(address) else { return Restack::Waiting };
        if self.member_with(&have, target) { return Restack::Done; }
        let local = have.split_once('/').map_or(have.as_str(), |(_, l)| l);
        if !local.starts_with("adopt:p:") { return Restack::Gone; }
        // The split adoption made may hold any pane of the tab, not only `target`: the
        // row it leaves gives way to the pane it still holds.
        let left = self.tab_of(&have).and_then(|c| c.root.parent_of(&have)).filter(|p| p.children().len() == 2)
            .and_then(|p| p.children().iter().find(|c| c.id != have).map(|c| c.id.clone()));
        self.remove_pane(&have);
        if let Some(left) = left
            && let Some(c) = self.tab_of_mut(&left)
            && let Some(old) = c.root.unwrap_member(&left)
        {
            for shown in c.doc_active.values_mut() {
                if *shown == old { *shown = left.clone(); }
            }
        }
        if self.stack_with(target, crate::model::pane(pane, address), show) { Restack::Moved } else { Restack::Gone }
    }

    /// Whether `pane` is a member of the stack `target` belongs to (not inside one).
    fn member_with(&self, pane: &str, target: &str) -> bool {
        let Some(c) = self.tab_of(pane) else { return false };
        let slot = c.root.slot_of(pane);
        slot != pane && c.root.find(target).is_some() && c.root.slot_of(target) == slot
            && c.root.parent_of(pane).is_some_and(|p| p.id == slot)
    }

    /// Shows a stack's member in this window without moving the keyboard to another
    /// place: if the keyboard is in that stack, it goes to the member shown now.
    pub fn show_pane(&mut self, pane: &str) -> bool {
        let Some(c) = self.tab_of_mut(pane) else { return false };
        let slot = c.root.slot_of(pane);
        let focused_here = c.focused.as_deref().is_some_and(|f| c.root.slot_of(f) == slot);
        c.root.reveal(pane);
        if focused_here {
            c.focus(pane);
        }
        true
    }

    /// Moves a stack's member to position `index` (from 0) among its members.
    pub fn move_in_stack(&mut self, pane: &str, index: usize) -> bool {
        self.tab_of_mut(pane).is_some_and(|c| c.root.move_in_stack(pane, index))
    }

    /// A stack's member and its stack's members, in order: (index, members); None outside a stack.
    pub fn stack_place(&self, pane: &str) -> Option<(usize, Vec<String>)> {
        let c = self.tab_of(pane)?;
        let slot = c.root.slot_of(pane);
        let ids: Vec<String> = c.root.find(&slot).filter(|_| slot != pane)?.children().iter().map(|m| m.id.clone()).collect();
        let at = ids.iter().position(|m| m == pane || c.root.find(m).is_some_and(|n| n.find(pane).is_some()))?;
        Some((at, ids))
    }

    /// Takes a member out of its stack and puts it beside the stack along `axis`
    /// (ushineko spec 001, R5); the stack gives way if one member is left.
    pub fn unstack(&mut self, pane: &str, axis: Axis) -> bool {
        let machine = self.space_of(pane).and_then(|s| s.machine.clone());
        let container = self.fresh_id_on("s", machine.as_deref());
        let Some(c) = self.tab_of_mut(pane) else { return false };
        let slot = c.root.slot_of(pane);
        if slot == pane {
            return false;
        }
        let Some(member_id) = c.root.find(&slot).and_then(|s| s.children().iter().find(|m| m.id == pane || m.find(pane).is_some())).map(|m| m.id.clone()) else {
            return false;
        };
        let others: Vec<String> = c.root.find(&slot).map(|s| s.children().iter().map(|m| m.id.clone()).filter(|m| *m != member_id).collect()).unwrap_or_default();
        let Some(mut member) = c.root.remove(&member_id) else { return false };
        member.size = None;
        c.root.give_way_stacks();
        // Beside the stack, or the member it gave way to.
        let Some(beside) = [slot].into_iter().chain(others).find(|id| c.root.find(id).is_some()) else { return false };
        if !c.root.split(&beside, axis, member, container) {
            return false;
        }
        c.focus(pane);
        true
    }

    /// Rearranges existing panes in one tab without changing their terminal addresses.
    /// No edge swaps their places; an edge places the source beside the target.
    pub fn move_pane(&mut self, source: &str, target: &str, edge: Option<crate::layout::Edge>) -> bool {
        if source == target {
            return false;
        }
        let Some(tab) = self.tab_of(source) else { return false };
        if !tab.root.find(source).is_some_and(Node::is_pane) || !tab.root.find(target).is_some_and(Node::is_pane) {
            return false;
        }
        let mut root = tab.root.clone();
        // A stack moves as one: its members keep their places in it. Two members of
        // the same stack swap within it.
        let (from, to) = (root.slot_of(source), root.slot_of(target));
        if from == to {
            if edge.is_some() || !root.swap(source, target) {
                return false;
            }
        } else if let Some(edge) = edge {
            use crate::layout::Edge;
            let mut moved = root.remove(&from).unwrap();
            moved.size = None;
            let axis = if matches!(edge, Edge::Left | Edge::Right) { Axis::Row } else { Axis::Column };
            let machine = self.space_of(source).and_then(|s| s.machine.clone());
            let container = self.fresh_id_on("s", machine.as_deref());
            if !root.split(&to, axis, moved, container) {
                return false;
            }
            if matches!(edge, Edge::Left | Edge::Top) {
                root.swap(&from, &to);
            }
        } else if !root.swap(&from, &to) {
            return false;
        }
        let tab = self.tab_of_mut(source).unwrap();
        tab.root = root;
        tab.focus(source);
        true
    }

    pub fn swap_panes(&mut self, pane: &str, target: &str) -> Result<(), String> {
        let is_pane = |m: &Model, id: &str| m.tab_of(id).and_then(|c| c.root.find(id)).is_some_and(Node::is_pane);
        if !is_pane(self, pane) {
            return Err(format!("no pane {pane:?}"));
        }
        if !is_pane(self, target) {
            return Err(format!("no target pane {target:?}"));
        }
        if pane == target {
            return Err("pane.swap target is the pane itself".into());
        }
        let Some(c) = self.tab_of_mut(pane) else { return Err(format!("no pane {pane:?}")) };
        if c.root.find(target).is_none() {
            return Err(format!("pane.swap target {target:?} is in another tab"));
        }
        // Members of one stack swap within it; otherwise their stacks swap places.
        let (a, b) = (c.root.slot_of(pane), c.root.slot_of(target));
        if a == b {
            c.root.swap(pane, target);
        } else {
            c.root.swap(&a, &b);
        }
        Ok(())
    }

    /// Removes a pane. Returns what else closed: the tab, and the space if it was its last.
    pub fn remove_pane(&mut self, pane_id: &str) -> (bool, bool) {
        let Some(c) = self.tab_of_mut(pane_id) else { return (false, false) };
        // A stack's member: the stack shows its neighbour (Node::remove), gives way
        // with one member left, and the member drawn in its place takes the focus
        // (ushineko spec 001, R5).
        let slot = c.root.slot_of(pane_id);
        let members: Vec<String> =
            if slot == pane_id { vec![] } else { c.root.find(&slot).map(|s| s.children().iter().map(|m| m.id.clone()).collect()).unwrap_or_default() };
        c.root.remove(pane_id);
        c.root.give_way_stacks();
        // One pane left is all there is to show: the zoom ends with the split.
        if c.zoomed.as_deref().is_some_and(|z| z == pane_id || c.root.find(z).is_none()) || c.root.visible_blocks().len() < 2 {
            c.zoomed = None;
        }
        if !c.root.panes().is_empty() {
            c.before.retain(|p| p != pane_id);
            if c.focused.as_deref() == Some(pane_id) {
                let here: Vec<String> = c.root.panes().iter().map(|n| n.id.clone()).collect();
                c.before.retain(|p| here.contains(p));
                let in_place = if members.is_empty() {
                    None
                } else {
                    let place = match c.root.find(&slot) {
                        Some(stack) => stack.active_child(),
                        None => members.iter().find_map(|m| c.root.find(m)),
                    };
                    place.and_then(|n| n.panes().first().map(|p| p.id.clone()))
                };
                // Else back to the pane focused before it that's still here, else the first drawn.
                let next = in_place.or_else(|| c.before.pop()).or_else(|| c.first_drawn());
                if let Some(n) = &next {
                    c.root.reveal(n);
                }
                c.focused = next;
            }
            return (false, false);
        }
        let id = c.id.clone();
        let (_, space_closed) = self.remove_tab(&id);
        (true, space_closed)
    }

    /// Removes a tab. Returns its terminal addresses and whether its space closed.
    pub fn remove_tab(&mut self, ctx: &str) -> (Vec<String>, bool) {
        let Some(pi) = self.spaces.iter().position(|p| p.tab(ctx).is_some()) else { return (vec![], false) };
        let p = &mut self.spaces[pi];
        let ci = p.tabs.iter().position(|c| c.id == ctx).unwrap();
        let removed = p.tabs.remove(ci);
        if p.active.as_deref() == Some(ctx) {
            // The tab that slides into the slot, or the last one.
            p.active = p.tabs.get(ci).or(p.tabs.last()).map(|c| c.id.clone());
        }
        let closed = p.tabs.is_empty();
        if closed {
            let id = p.id.clone();
            self.remove_space(&id);
        }
        (addresses(&removed.root), closed)
    }

    /// Removes a space (remembered in `recent`). Returns its terminal addresses.
    pub fn remove_space(&mut self, id: &str) -> Vec<String> {
        let Some(pi) = self.spaces.iter().position(|p| p.id == id) else { return vec![] };
        let was_active = self.active_index() == Some(pi);
        let p = self.spaces.remove(pi);
        self.recent.retain(|r| r.name != p.name);
        self.recent.insert(0, Recent { name: p.name.clone(), folder: p.folder.clone() });
        self.recent.truncate(20);
        if was_active {
            self.active = self.spaces.get(pi).or(self.spaces.last()).map(|p| p.id.clone());
        }
        p.tabs.iter().flat_map(|c| addresses(&c.root)).collect()
    }

    /// The focused pane of the selected space's selected tab.
    pub fn focused_pane(&self) -> Option<String> {
        self.active_tab()?.focused_pane()
    }

    /// Selects a tab and its space. Shown again, a settled tab is back.
    pub fn select_tab(&mut self, ctx: &str) -> bool {
        let Some(p) = self.spaces.iter_mut().find(|p| p.tab(ctx).is_some()) else { return false };
        p.select(ctx);
        self.active = Some(p.id.clone());
        self.unsettle(ctx);
        true
    }

    /// Puts a tab away. The shown one hands over to the next unsettled
    /// tab of its space, if there is one.
    pub fn settle(&mut self, ctx: &str, now: u64) -> bool {
        let Some(c) = self.tab_mut(ctx) else { return false };
        c.settled = Some(now);
        let Some(p) = self.spaces.iter_mut().find(|p| p.tab(ctx).is_some()) else { return true };
        if p.active_tab().is_some_and(|c| c.id == ctx) {
            let i = p.tabs.iter().position(|c| c.id == ctx).unwrap_or(0);
            let n = p.tabs.len();
            if let Some(next) = (1..n).map(|k| &p.tabs[(i + k) % n]).find(|c| c.settled.is_none()) {
                p.active = Some(next.id.clone());
            }
        }
        true
    }

    pub fn unsettle(&mut self, ctx: &str) -> bool {
        self.tab_mut(ctx).is_some_and(|c| c.settled.take().is_some())
    }

    /// Zooms a pane, or unzooms it when it's the zoomed one. A tab with one
    /// pane doesn't zoom. Zooming focuses the pane: a zoomed tab never hides
    /// the pane that has the keyboard. Returns whether the pane is now zoomed.
    pub fn toggle_zoom(&mut self, pane_id: &str) -> bool {
        let Some(c) = self.tab_of_mut(pane_id) else { return false };
        // Counted as drawn: a stack is one place. A member zooms its stack.
        if c.root.visible_blocks().len() < 2 {
            return false;
        }
        let slot = c.root.slot_of(pane_id);
        if c.zoomed.as_deref() == Some(slot.as_str()) {
            c.zoomed = None;
            return false;
        }
        c.zoomed = Some(slot);
        c.focus(pane_id);
        true
    }

    /// Focuses a pane anywhere: selects its space and tab.
    pub fn focus_pane(&mut self, pane_id: &str) -> bool {
        let Some(c) = self.tab_of_mut(pane_id) else { return false };
        c.focus(pane_id);
        let ctx = c.id.clone();
        self.select_tab(&ctx)
    }

    /// Adds `step` px to `pane`'s text size offset; an offset back at 0 is removed.
    /// The offset is kept within what the app's size can reach (6..72 px, with
    /// `font_size`), so stepping past an end doesn't pile up.
    pub fn step_font(&mut self, pane: &str, step: f32, app_size: f32) -> f32 {
        let now = self.fonts.get(pane).copied().unwrap_or(0.0);
        let next = (now + step).clamp(6.0 - app_size, 72.0 - app_size).round();
        if next == 0.0 { self.fonts.remove(pane) } else { self.fonts.insert(pane.to_owned(), next) };
        next
    }

    /// Back to the app's text size.
    pub fn reset_font(&mut self, pane: &str) {
        self.fonts.remove(pane);
    }

    /// The address shown in a pane block.
    pub fn address_of(&self, pane_id: &str) -> Option<String> {
        self.tabs().find_map(|c| c.root.find(pane_id)).and_then(|n| n.terminal()).map(str::to_owned)
    }

    pub fn pane_of(&self, address: &str) -> Option<String> {
        self.tabs().flat_map(|c| c.root.terminals()).find(|n| n.terminal() == Some(address)).map(|n| n.id.clone())
    }

    /// Every terminal in every tab, in space → tab → pane order.
    pub fn all_addresses(&self) -> Vec<String> {
        self.tabs().flat_map(|c| addresses(&c.root)).collect()
    }

    /// Applies a status word from core (Herdr's seen rules).
    pub fn set_word(&mut self, address: &str, word: Option<String>, app: Option<String>, looking: bool) -> bool {
        let a = self.agents.entry(address.to_owned()).or_insert_with(|| Agent { seen: true, ..Default::default() });
        a.app = app.or(a.app.take());
        if a.word == word {
            return false;
        }
        let was_busy = matches!(a.word.as_deref(), Some("working" | "blocked"));
        match word.as_deref() {
            Some("working" | "blocked") => a.seen = true,
            // A finish you didn't watch is "done" until you look at it.
            Some(_) if was_busy => a.seen = looking,
            _ => {}
        }
        a.word = word;
        self.seq += 1;
        a.seq = self.seq;
        a.since = now_ms();
        true
    }

    /// Herdr's attention rule for a change of 7501 word: needing you always
    /// alerts; finishing alerts only if the person wasn't looking.
    pub fn alert(prev: Option<&str>, new: Option<&str>, looking: bool) -> Option<Alert> {
        let blocked = |w: Option<&str>| matches!(w, Some("blocked" | "error"));
        let busy = |w: Option<&str>| matches!(w, Some("working" | "blocked" | "error"));
        if blocked(new) && !blocked(prev) {
            Some(Alert::Blocked)
        } else if busy(prev) && new.is_some() && !busy(new) && !looking {
            Some(Alert::Done)
        } else {
            None
        }
    }

    /// `alert` for one terminal: only ours ring. A sub-agent reports to its
    /// parent; a terminal in none of the spaces (another machine's, another
    /// app's) isn't the person's business here.
    pub fn alert_for(&self, addr: &str, sub_agent: bool, prev: Option<&str>, new: Option<&str>, looking: bool) -> Option<Alert> {
        if sub_agent || self.pane_of(addr).is_none() {
            return None;
        }
        Self::alert(prev, new, looking)
    }

    /// Marks what the person is looking at as seen.
    pub fn mark_seen(&mut self, addresses: &[String]) -> bool {
        let mut changed = false;
        for addr in addresses {
            if let Some(a) = self.agents.get_mut(addr)
                && !a.seen
            {
                a.seen = true;
                changed = true;
            }
        }
        changed
    }

    /// Core's turn and the shared seen turn for an agent; true when either changed.
    pub fn set_turn(&mut self, address: &str, turn: u64, seen_turn: Option<u64>) -> bool {
        let Some(a) = self.agents.get_mut(address) else { return false };
        let changed = (a.turn, a.seen_turn) != (turn, seen_turn);
        (a.turn, a.seen_turn) = (turn, seen_turn);
        changed
    }

    /// What the UI shows: working, blocked, done (finished, unseen), idle, or None (not an agent).
    pub fn status(&self, address: &str) -> Option<&'static str> {
        let a = self.agents.get(address)?;
        Some(match a.word.as_deref()? {
            "working" => "working",
            "blocked" | "error" => "blocked",
            _ if a.seen_turn.map_or(!a.seen, |s| a.turn > s) => "done",
            _ => "idle",
        })
    }

    /// When something in a tab last changed state, ms (None: nothing since the app started).
    pub fn changed_at(&self, c: &Tab) -> Option<u64> {
        addresses(&c.root).iter().filter_map(|a| self.agents.get(a)).map(|a| a.since).filter(|t| *t > 0).max()
    }

    /// Since when an agent in a tab has been working, ms (the earliest, if several).
    pub fn working_since(&self, c: &Tab) -> Option<u64> {
        addresses(&c.root)
            .iter()
            .filter_map(|a| self.agents.get(a))
            .filter(|a| a.word.as_deref() == Some("working") && a.since > 0)
            .map(|a| a.since)
            .min()
    }

    /// The most urgent status among some terminals.
    pub fn rollup<'a>(&self, addresses: impl IntoIterator<Item = &'a String>) -> Option<&'static str> {
        addresses.into_iter().filter_map(|a| self.status(a)).max_by_key(|s| priority(Some(s)))
    }


}

/// What `Model::restack` found (ushineko spec 008).
#[derive(Debug, PartialEq, Eq)]
pub enum Restack {
    /// The terminal is a member of the stack.
    Done,
    /// It was adopted beside it and is now a member.
    Moved,
    /// It has no pane yet.
    Waiting,
    /// The stack is gone, or the terminal was put somewhere on purpose: nothing to do.
    Gone,
}

pub fn pane(id: &str, address: &str) -> Node {
    Node::block(id, Content::Terminal { terminal: address.to_owned() })
}

/// A folder as a name: its last part, `~` for the home folder (`/` and `\` both).
pub fn folder_name(path: &str, home: &str) -> String {
    let full = path;
    let path = path.trim_end_matches(['/', '\\']);
    let home = home.trim_end_matches(['/', '\\']);
    let same = if cfg!(windows) { path.eq_ignore_ascii_case(home) } else { path == home };
    if full.is_empty() || same {
        return "~".into();
    }
    if path.is_empty() {
        return full[..1].to_owned();
    }
    path.rsplit(['/', '\\']).find(|s| !s.is_empty()).unwrap_or(path).to_owned()
}

/// Terminal addresses in a subtree, in tree order.
pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

pub fn addresses(node: &Node) -> Vec<String> {
    node.terminals().iter().filter_map(|n| n.terminal().map(str::to_owned)).collect()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FolderInfo {
    /// The checkout's top folder (a worktree's own), else the folder itself.
    pub top: String,
    pub branch: Option<String>,
}

/// A space as mods see it. `name` is what to call it; `named`: someone gave it
/// (else it's Herdr's automatic name, which a mod may show its own way).
pub fn space_json(m: &Model, p: &Space, index: usize, branch: Option<&str>, home: &str) -> Value {
    let active = p.active_tab().map(|c| c.id.clone());
    let tabs: Vec<Value> = p
        .tabs
        .iter()
        .enumerate()
        .map(|(i, c)| {
            json!({
                "id": c.id,
                "index": i + 1,
                "name": Model::tab_name(p, c),
                "named": !c.name.is_empty(),
                "active": Some(&c.id) == active.as_ref(),
                "status": m.rollup(&addresses(&c.root)),
                "panes": c.root.panes().len(),
                "zoomed": c.zoomed.is_some(),
                "settled": c.settled.is_some(),
                "settled_at": c.settled,
                "changed_at": m.changed_at(c),
                "working_since": m.working_since(c),
            })
        })
        .collect();
    let all: Vec<String> = p.tabs.iter().flat_map(|c| addresses(&c.root)).collect();
    json!({
        "id": p.id,
        "index": index + 1,
        "name": m.space_name(p, home),
        "named": !p.name.is_empty(),
        "folder": p.folder,
        "machine": p.machine,
        "branch": branch,
        "active": m.active.as_deref() == Some(&p.id),
        "status": m.rollup(&all),
        "tabs": tabs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_name_as_in_herdr_on_every_system() {
        assert_eq!(folder_name("/home/can", "/home/can"), "~");
        assert_eq!(folder_name("/home/can/", "/home/can"), "~");
        assert_eq!(folder_name("/Users/can/Projects/herdr", "/Users/can"), "herdr");
        assert_eq!(folder_name("/", "/home/can"), "/");
        assert_eq!(folder_name("", "/home/can"), "~");
        assert_eq!(folder_name(r"C:\Users\can\src\api", r"C:\Users\can"), "api");
        assert_eq!(folder_name(r"\\?\C:\Users\can\src\api\", r"C:\Users\can"), "api");
        assert_eq!(folder_name("C:/Users/can/src/web", r"C:\Users\can"), "web");
    }

    #[test]
    fn unnamed_spaces_follow_their_first_terminal_and_tabs_count() {
        let mut m = Model::default();
        m.add_space("p1", "", "/home/me", Tab::new("c1", "", "x1", "t1"));
        m.add_tab("p1", Tab::new("c2", "review", "x2", "t2"));
        m.add_tab("p1", Tab::new("c3", "", "x3", "t3"));
        let p = m.space("p1").unwrap().clone();
        assert_eq!(m.space_name(&p, "/home/me"), "~");
        m.pane_folders.insert("x1".into(), "/src/notes".into());
        assert_eq!(m.space_name(&p, "/home/me"), "notes");
        m.folder_info.insert("t1".into(), FolderInfo { top: "/src/herdr".into(), branch: Some("main".into()) });
        assert_eq!(m.space_name(&p, "/home/me"), "herdr");
        let names: Vec<String> = p.tabs.iter().map(|c| Model::tab_name(&p, c)).collect();
        assert_eq!(names.iter().map(String::as_str).collect::<Vec<_>>(), ["1", "review", "3"]);
        m.space_mut("p1").unwrap().name = "api".into();
        assert_eq!(m.space_name(m.space("p1").unwrap(), "/home/me"), "api");
    }

    #[test]
    fn alerts_follow_herdr() {
        let alert = Model::alert;
        assert_eq!(alert(Some("working"), Some("blocked"), true), Some(Alert::Blocked));
        assert_eq!(alert(Some("blocked"), Some("error"), false), None);
        assert_eq!(alert(Some("working"), Some("idle"), false), Some(Alert::Done));
        assert_eq!(alert(Some("blocked"), Some("done"), false), Some(Alert::Done));
        assert_eq!(alert(Some("working"), Some("idle"), true), None);
        assert_eq!(alert(None, Some("idle"), false), None);
        assert_eq!(alert(Some("working"), None, false), None);
    }

    #[test]
    fn only_our_own_agents_alert() {
        let m = model_with_one();
        // In a space: it rings.
        assert_eq!(m.alert_for("t1", false, Some("working"), Some("done"), false), Some(Alert::Done));
        // Another machine's, or another app's, in none of the spaces: quiet.
        assert_eq!(m.alert_for("vps/t7", false, Some("working"), Some("done"), false), None);
        assert_eq!(m.alert_for("t9", false, Some("working"), Some("blocked"), false), None);
        // A sub-agent reports to its parent, not to the person.
        assert_eq!(m.alert_for("t1", true, Some("working"), Some("blocked"), false), None);
    }

    #[test]
    fn tab_move_refuses_panes_and_containers_and_leaves_the_tabs_alone() {
        let mut m = Model::default();
        m.add_space("s1", "api", "/src", Tab::new("c1", "", "x1", "t1"));
        m.split("x1", crate::layout::Axis::Column, "x2", "t2");
        m.add_tab("s1", Tab::new("c2", "", "x3", "t3"));
        // The column split wraps x1 and x2 in a container of their own, inside the tab's root.
        let inner = &m.tab("c1").unwrap().root.children()[0];
        assert!(!inner.is_pane() && inner.id != "c1");
        let container = inner.id.clone();
        let tabs = |m: &Model| m.space("s1").unwrap().tabs.iter().map(|c| c.id.clone()).collect::<Vec<_>>();
        for id in ["x1", "x3", container.as_str(), "s1", "nope"] {
            assert!(!m.move_tab(id, 2), "{id}");
            assert_eq!(tabs(&m), ["c1", "c2"], "{id}");
        }
        assert!(m.move_tab("c2", 1));
        assert_eq!(tabs(&m), ["c2", "c1"]);
        assert!(m.move_tab("c2", 9));
        assert_eq!(tabs(&m), ["c1", "c2"]);
    }

    #[test]
    fn shift_tab_steps_over_the_shown_tabs_and_wraps() {
        let mut m = Model::default();
        m.add_space("s1", "api", "/src", Tab::new("c1", "", "x1", "t1"));
        for (c, x) in [("c2", "x2"), ("c3", "x3"), ("c4", "x4")] {
            m.add_tab("s1", Tab::new(c, "", x, "t"));
        }
        let tabs = |m: &Model| m.space("s1").unwrap().tabs.iter().map(|c| c.id.clone()).collect::<Vec<_>>();
        assert!(m.shift_tab("c2", 1));
        assert_eq!(tabs(&m), ["c1", "c3", "c2", "c4"]);
        assert!(m.shift_tab("c2", -1));
        assert_eq!(tabs(&m), ["c1", "c2", "c3", "c4"]);
        // Past either end: to the other end.
        assert!(m.shift_tab("c4", 1));
        assert_eq!(tabs(&m), ["c4", "c1", "c2", "c3"]);
        assert!(m.shift_tab("c4", -1));
        assert_eq!(tabs(&m), ["c1", "c2", "c3", "c4"]);
        // A settled tab isn't shown, so a step goes past it.
        m.space_mut("s1").unwrap().tabs[2].settled = Some(1);
        assert!(m.shift_tab("c2", 1));
        assert_eq!(tabs(&m), ["c1", "c3", "c4", "c2"]);
        assert!(m.shift_tab("c2", 0));
        assert_eq!(tabs(&m), ["c1", "c3", "c4", "c2"]);
        // Past the end with the settled one before it: to the front.
        assert!(m.shift_tab("c2", 1));
        assert_eq!(tabs(&m), ["c2", "c1", "c3", "c4"]);
        // The settled tab itself moves among the shown ones.
        assert!(m.shift_tab("c3", -1));
        assert_eq!(tabs(&m), ["c2", "c3", "c1", "c4"]);
        // More places than tabs wraps round; i64's ends don't overflow.
        assert!(m.shift_tab("c4", 7));
        assert_eq!(tabs(&m), ["c4", "c2", "c3", "c1"]);
        assert!(m.shift_tab("c4", i64::MAX));
        assert!(m.shift_tab("c4", i64::MIN));
        assert!(!m.shift_tab("x1", 1));
        assert!(!m.shift_tab("nope", 1));
    }

    fn model_with_one() -> Model {
        let mut m = Model::default();
        m.add_space("p1", "api", "/src/api", Tab::new("c1", "fix login", "x1", "t1"));
        m
    }

    #[test]
    fn unshown_spaces_and_unselected_tabs_keep_what_is_shown() {
        let mut m = Model::default();
        m.add_space_unshown("p1", "", "/a", Tab::new("c1", "", "x1", "t1"));
        assert_eq!(m.active.as_deref(), Some("p1"), "with nothing shown, the new space is");
        m.add_space_unshown("p2", "", "/b", Tab::new("c2", "", "x2", "t2"));
        assert_eq!(m.active.as_deref(), Some("p1"));
        assert_eq!(m.space("p2").unwrap().active.as_deref(), Some("c2"), "shown later, it opens on its tab");
        assert!(m.add_tab_unselected("p1", Tab::new("c3", "", "x3", "t3")));
        assert!(m.add_tab_unselected("p2", Tab::new("c4", "", "x4", "t4")));
        assert_eq!(m.active_tab().map(|c| c.id.as_str()), Some("c1"));
        assert_eq!(m.space("p2").unwrap().active.as_deref(), Some("c2"));
        assert!(m.add_tab_unselected("p1", Tab::new("c5", "", "x5", "t5")));
        let order: Vec<&str> = m.space("p1").unwrap().tabs.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(order, ["c1", "c3", "c5"], "at the end, in the order they came");
        assert_eq!(m.active_tab().map(|c| c.id.as_str()), Some("c1"));

        let mut stale = Model { active: Some("gone".into()), ..Model::default() };
        stale.add_space_unshown("p9", "", "/c", Tab::new("c9", "", "x9", "t9"));
        assert_eq!(stale.active.as_deref(), Some("p9"), "a stale id shows nothing, so the new space is shown");
    }

    #[test]
    fn settling_the_shown_tab_hands_over_and_showing_it_brings_it_back() {
        let mut m = model_with_one();
        m.add_tab("p1", Tab::new("c2", "docs", "x2", "t2"));
        m.select_tab("c1");
        assert!(m.settle("c1", 5));
        assert_eq!(m.active_tab().map(|c| c.id.as_str()), Some("c2"));
        assert_eq!(m.tab("c1").unwrap().settled, Some(5));
        // The last unsettled one stays shown, settled.
        assert!(m.settle("c2", 6));
        assert_eq!(m.active_tab().map(|c| c.id.as_str()), Some("c2"));
        m.select_tab("c1");
        assert_eq!(m.tab("c1").unwrap().settled, None);
    }

    #[test]
    fn closing_the_last_pane_closes_tab_then_space_and_remembers_it() {
        let mut m = model_with_one();
        m.add_tab("p1", Tab::new("c2", "docs", "x2", "t2"));
        m.add_space("p2", "web", "/src/web", Tab::new("c3", "deploy", "x3", "t3"));
        assert_eq!(m.active.as_deref(), Some("p2"));
        assert_eq!(m.remove_pane("x3"), (true, true));
        assert_eq!(m.active.as_deref(), Some("p1"));
        assert_eq!(m.recent, [Recent { name: "web".into(), folder: "/src/web".into() }]);
        // A tab closes with its last pane; the space stays while it has another.
        assert_eq!(m.remove_pane("x2"), (true, false));
        assert_eq!(m.active_tab().map(|c| c.id.as_str()), Some("c1"));
        // Opening it again takes it off the recent list.
        m.add_space("p4", "web", "/src/web", Tab::new("c4", "x", "x4", "t4"));
        assert!(m.recent.is_empty());
    }

    #[test]
    fn a_mod_is_a_pane_beside_terminals() {
        let mut m = model_with_one();
        let viewer = Node::block("x2", Content::Mod { name: "markdown".into(), props: json!({ "file": "README.md" }) });
        assert!(m.split_with("x1", Axis::Row, viewer));
        let c = m.tab("c1").unwrap();
        assert_eq!(c.root.panes().len(), 2);
        assert_eq!(c.focused.as_deref(), Some("x2"));
        // It has no terminal: nothing to restart or kill, and the tab survives
        // its terminal pane closing.
        assert_eq!(m.address_of("x2"), None);
        assert_eq!(m.remove_pane("x1"), (false, false));
        assert_eq!(m.tab("c1").unwrap().root.panes().len(), 1);
    }

    #[test]
    fn pane_moves_preserve_terminals_and_focus_for_swap_and_every_edge() {
        use crate::layout::Edge;
        for edge in [None, Some(Edge::Left), Some(Edge::Right), Some(Edge::Top), Some(Edge::Bottom)] {
            let mut m = model_with_one();
            m.split("x1", Axis::Row, "x2", "t2");
            m.split("x2", Axis::Column, "x3", "t3");
            assert!(m.move_pane("x1", "x3", edge));
            assert_eq!(m.focused_pane().as_deref(), Some("x1"));
            for (pane, address) in [("x1", "t1"), ("x2", "t2"), ("x3", "t3")] {
                assert_eq!(m.address_of(pane).as_deref(), Some(address));
            }
            let root = &m.active_tab().unwrap().root;
            assert_eq!(root.panes().len(), 3);
            if let Some(edge) = edge {
                let parent = root.parent_of("x1").unwrap();
                let expected_axis = if matches!(edge, Edge::Left | Edge::Right) { Axis::Row } else { Axis::Column };
                assert_eq!(parent.axis(), Some(expected_axis));
                let ids: Vec<_> = parent.children().iter().map(|n| n.id.as_str()).collect();
                let source = ids.iter().position(|id| *id == "x1").unwrap();
                let target = ids.iter().position(|id| *id == "x3").unwrap();
                assert_eq!(source < target, matches!(edge, Edge::Left | Edge::Top));
                assert_eq!(source.abs_diff(target), 1);
            }
        }
    }

    #[test]
    fn cross_axis_pane_moves_split_equally_not_with_the_old_slot_size() {
        use crate::layout::{Edge, Size};
        for old_size in [Some(Size::Weight { weight: 0.5 }), Some(Size::Px { px: 200. })] {
            let mut m = model_with_one();
            m.split("x1", Axis::Row, "x2", "t2");
            m.tab_of_mut("x2").unwrap().root.find_mut("x2").unwrap().size = old_size;
            assert!(m.move_pane("x2", "x1", Some(Edge::Bottom)));
            let parent = m.active_tab().unwrap().root.parent_of("x2").unwrap();
            assert_eq!(parent.children()[0].size, None);
            assert_eq!(parent.children()[1].size, None);
        }
    }

    #[test]
    fn invalid_pane_moves_leave_the_model_alone() {
        let mut m = model_with_one();
        m.add_tab("p1", Tab::new("c2", "docs", "x2", "t2"));
        let before = format!("{:?}", m.spaces);
        for (source, target) in [("x1", "x1"), ("x1", "missing"), ("missing", "x1"), ("x1", "x2"), ("c1", "x1")] {
            assert!(!m.move_pane(source, target, None));
            assert_eq!(format!("{:?}", m.spaces), before);
        }
    }

    #[test]
    fn new_tabs_go_after_the_selected_one() {
        let mut m = model_with_one();
        m.add_tab("p1", Tab::new("c2", "b", "x2", "t2"));
        m.select_tab("c1");
        m.add_tab("p1", Tab::new("c3", "c", "x3", "t3"));
        let order: Vec<&str> = m.spaces[0].tabs.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(order, ["c1", "c3", "c2"]);
        assert_eq!(m.active_tab().map(|c| c.id.as_str()), Some("c3"));
    }

    fn three_panes_and_another_tab() -> Model {
        let mut m = model_with_one();
        m.split("x1", Axis::Row, "x2", "t2");
        m.split("x2", Axis::Row, "x3", "t3");
        m.add_tab("p1", Tab::new("c2", "docs", "x4", "t4"));
        m.select_tab("c1");
        m.focus_pane("x1");
        m
    }

    fn pane_order(m: &Model, tab: &str) -> Vec<String> {
        m.tab(tab).unwrap().root.panes().iter().map(|n| n.id.clone()).collect()
    }

    #[test]
    fn swapping_panes_by_id_trades_places_and_keeps_focus_on_the_same_id() {
        let mut m = three_panes_and_another_tab();
        assert_eq!(m.swap_panes("x1", "x3"), Ok(()));
        assert_eq!(pane_order(&m, "c1"), ["x3", "x2", "x1"]);
        assert_eq!(m.focused_pane().as_deref(), Some("x1"));
        assert_eq!(m.address_of("x1").as_deref(), Some("t1"));
        assert_eq!(m.swap_panes("x2", "x3"), Ok(()));
        assert_eq!(pane_order(&m, "c1"), ["x2", "x3", "x1"]);
        assert_eq!(m.focused_pane().as_deref(), Some("x1"));
    }

    #[test]
    fn swapping_panes_by_id_refuses_each_bad_pair_without_changes() {
        let mut m = three_panes_and_another_tab();
        let cases = [
            ("nope", "x2", "no pane \"nope\""),
            ("x1", "nope", "no target pane \"nope\""),
            ("x1", "x1", "pane.swap target is the pane itself"),
            ("x1", "x4", "pane.swap target \"x4\" is in another tab"),
        ];
        for (pane, target, error) in cases {
            assert_eq!(m.swap_panes(pane, target), Err(error.to_owned()), "{pane} {target}");
            assert_eq!(pane_order(&m, "c1"), ["x1", "x2", "x3"], "{pane} {target}");
            assert_eq!(pane_order(&m, "c2"), ["x4"], "{pane} {target}");
            assert_eq!(m.focused_pane().as_deref(), Some("x1"), "{pane} {target}");
        }
    }

    #[test]
    fn swapping_refuses_a_container_as_pane_or_target() {
        let mut m = three_panes_and_another_tab();
        let container = m.tab("c1").unwrap().root.id.clone();
        assert_eq!(m.swap_panes(&container, "x1"), Err(format!("no pane {container:?}")));
        assert_eq!(m.swap_panes("x1", &container), Err(format!("no target pane {container:?}")));
        assert_eq!(pane_order(&m, "c1"), ["x1", "x2", "x3"]);
    }

    #[test]
    fn splits_focus_the_new_pane_and_closing_it_moves_focus() {
        let mut m = model_with_one();
        assert!(m.split("x1", Axis::Row, "x9", "t9"));
        assert_eq!(m.focused_pane().as_deref(), Some("x9"));
        assert_eq!(m.remove_pane("x9"), (false, false));
        assert_eq!(m.focused_pane().as_deref(), Some("x1"));
        // The arrangement keeps the tab's id with one pane left.
        assert_eq!(m.active_tab().unwrap().root.id, "c1");
    }

    #[test]
    fn closing_the_focused_pane_goes_back_to_the_one_before() {
        let mut m = model_with_one();
        m.split("x1", Axis::Row, "x2", "t2");
        m.split("x2", Axis::Row, "x3", "t3");
        // From x2 to x3; closing x3 lands on x2, not on the first pane.
        m.remove_pane("x3");
        assert_eq!(m.focused_pane().as_deref(), Some("x2"));
        // Clicked around: x1, then x2; close x2 and it's x1.
        m.split("x2", Axis::Row, "x4", "t4");
        m.focus_pane("x1");
        m.focus_pane("x4");
        m.remove_pane("x4");
        assert_eq!(m.focused_pane().as_deref(), Some("x1"));
        // The one before is gone too: the next one back that's still there.
        m.split("x2", Axis::Row, "x5", "t5");
        m.focus_pane("x2");
        m.remove_pane("x5");
        m.remove_pane("x2");
        assert_eq!(m.focused_pane().as_deref(), Some("x1"));
    }

    #[test]
    fn finishes_you_did_not_watch_are_done_until_seen() {
        let mut m = model_with_one();
        m.set_word("t1", Some("working".into()), Some("claude".into()), false);
        assert_eq!(m.status("t1"), Some("working"));
        m.set_word("t1", Some("idle".into()), None, false);
        assert_eq!(m.status("t1"), Some("done"));
        assert_eq!(m.rollup(&m.all_addresses()), Some("done"));
        m.mark_seen(&["t1".into()]);
        assert_eq!(m.status("t1"), Some("idle"));
        // Watching it finish: straight to idle.
        m.set_word("t1", Some("working".into()), None, true);
        m.set_word("t1", Some("done".into()), None, true);
        assert_eq!(m.status("t1"), Some("idle"));
        m.set_word("t1", Some("blocked".into()), None, true);
        assert_eq!(m.rollup(&m.all_addresses()), Some("blocked"));
    }

    #[test]
    fn a_shared_seen_turn_decides_over_this_screen() {
        let mut m = model_with_one();
        m.set_word("t1", Some("working".into()), None, true);
        m.set_word("t1", Some("idle".into()), None, true);
        assert_eq!(m.status("t1"), Some("idle"));
        // Another client hasn't seen turn 3 (marked unread): done, though we watched.
        assert!(m.set_turn("t1", 3, Some(2)));
        assert_eq!(m.status("t1"), Some("done"));
        assert!(!m.set_turn("t1", 3, Some(2)));
        // Seen elsewhere: idle, though we didn't watch.
        m.set_word("t1", Some("working".into()), None, false);
        m.set_word("t1", Some("idle".into()), None, false);
        m.set_turn("t1", 4, Some(4));
        assert_eq!(m.status("t1"), Some("idle"));
        // Needing you or working beats seen.
        m.set_word("t1", Some("blocked".into()), None, false);
        assert_eq!(m.status("t1"), Some("blocked"));
        // No label: this screen's own rule.
        m.set_word("t1", Some("idle".into()), None, false);
        m.set_turn("t1", 5, None);
        assert_eq!(m.status("t1"), Some("done"));
    }

    #[test]
    fn focusing_another_pane_in_a_zoomed_tab_moves_the_zoom() {
        let mut m = model_with_one();
        assert!(m.split("x1", Axis::Row, "x2", "t2"));
        m.tab_mut("c1").unwrap().zoomed = Some("x2".into());
        assert!(m.focus_pane("x1"));
        assert_eq!(m.tab("c1").unwrap().zoomed.as_deref(), Some("x1"));
        // A tab nobody zoomed stays unzoomed when focus moves.
        m.tab_mut("c1").unwrap().zoomed = None;
        assert!(m.focus_pane("x2"));
        assert_eq!(m.tab("c1").unwrap().zoomed, None);
    }

    #[test]
    fn zooming_a_pane_focuses_it() {
        let mut m = model_with_one();
        // A tab with one pane doesn't zoom.
        assert!(!m.toggle_zoom("x1"));
        assert!(m.split("x1", Axis::Row, "x2", "t2"));
        assert!(m.focus_pane("x2"));
        // Zooming the other pane (its header's button) shows it and gives it the keyboard.
        assert!(m.toggle_zoom("x1"));
        assert_eq!(m.tab("c1").unwrap().zoomed.as_deref(), Some("x1"));
        assert_eq!(m.focused_pane().as_deref(), Some("x1"));
        assert_eq!(m.tab("c1").unwrap().before, ["x2"]);
        // Unzooming leaves focus where it is.
        assert!(!m.toggle_zoom("x1"));
        assert_eq!(m.tab("c1").unwrap().zoomed, None);
        assert_eq!(m.focused_pane().as_deref(), Some("x1"));
    }

    #[test]
    fn a_tab_left_with_one_pane_is_not_zoomed() {
        let mut m = model_with_one();
        m.split("x1", Axis::Row, "x2", "t2");
        m.split("x2", Axis::Row, "x3", "t3");
        // A hidden pane closes (its program exits): two are left, x1 stays zoomed.
        assert!(m.toggle_zoom("x1"));
        m.remove_pane("x3");
        assert_eq!(m.tab("c1").unwrap().zoomed.as_deref(), Some("x1"));
        // The last hidden pane closes: x1 is the tab's only pane, with nothing to unzoom to.
        m.remove_pane("x2");
        assert_eq!(m.tab("c1").unwrap().zoomed, None);
    }

    #[test]
    fn focus_follows_panes_across_tabs_and_spaces() {
        let mut m = model_with_one();
        m.add_tab("p1", Tab::new("c2", "b", "x2", "t2"));
        assert_eq!(m.focused_pane().as_deref(), Some("x2"));
        m.add_space("p2", "web", "/w", Tab::new("c3", "c", "x3", "t3"));
        assert!(m.focus_pane("x1"));
        assert_eq!(m.active.as_deref(), Some("p1"));
        assert_eq!(m.focused_pane().as_deref(), Some("x1"));
        assert_eq!(m.active_tab().map(|c| addresses(c.shown())).unwrap_or_default(), ["t1"]);
    }

    // ushineko spec 001: tab t holds a nested-tab stack `st` of p and p2, p shown.
    fn stacked() -> Model {
        let mut m = Model::default();
        m.add_space("s", "work", "/work", Tab::new("t", "task", "p", "t1"));
        m.split("p", Axis::Row, "p2", "t2");
        let root = &mut m.tab_mut("t").unwrap().root;
        let members = root.children().to_vec();
        root.kind = crate::layout::Kind::Row {
            children: vec![Node::new("st", crate::layout::Kind::Stack { children: members, active: Some("p".into()), header: None })],
        };
        m.tab_mut("t").unwrap().focused = Some("p".into());
        m
    }

    fn drawn_panes(m: &Model) -> Vec<String> {
        m.tab("t").unwrap().root.visible_blocks().iter().map(|n| n.id.clone()).collect()
    }

    #[test]
    fn focusing_a_hidden_member_shows_it() {
        let mut m = stacked();
        assert_eq!(drawn_panes(&m), ["p"]);
        assert!(m.focus_pane("p2"));
        assert_eq!(drawn_panes(&m), ["p2"]);
        assert_eq!(m.tab("t").unwrap().focused_pane().as_deref(), Some("p2"));
        assert_eq!(m.tab("t").unwrap().before, ["p"]);
    }

    #[test]
    fn focusing_a_pane_inside_a_member_shows_that_member() {
        // An unmodified build splits a member in place: the member is a column.
        let mut m = stacked();
        m.tab_mut("t").unwrap().root.find_mut("st").unwrap().kind = crate::layout::Kind::Stack {
            children: vec![pane("p", "t1"), Node::container("col", Axis::Column, vec![pane("p2", "t2"), pane("p3", "t3")])],
            active: Some("p".into()),
            header: None,
        };
        m.focus_pane("p");
        assert_eq!(drawn_panes(&m), ["p"]);
        m.focus_pane("p3");
        assert_eq!(drawn_panes(&m), ["p2", "p3"]);
    }

    #[test]
    fn focus_never_falls_back_to_a_hidden_member() {
        let mut m = stacked();
        let t = m.tab_mut("t").unwrap();
        t.focused = None;
        assert!(t.root.reveal("p2"));
        assert_eq!(t.focused_pane().as_deref(), Some("p2"), "the first drawn pane, not the first member");
        assert!(!t.drawn("p") && t.drawn("p2"));
        assert!(!t.root.reveal("p2"), "already shown: nothing changes");
    }

    fn root_ids(m: &Model) -> Vec<String> {
        m.tab("t").unwrap().root.children().iter().map(|n| n.id.clone()).collect()
    }

    fn members(m: &Model) -> Vec<String> {
        m.tab("t").unwrap().root.find("st").map(|s| s.children().iter().map(|n| n.id.clone()).collect()).unwrap_or_default()
    }

    #[test]
    fn splitting_a_member_puts_the_new_pane_beside_its_stack() {
        let mut m = stacked();
        assert!(m.split("p", Axis::Row, "p3", "t3"));
        assert_eq!(root_ids(&m), ["st", "p3"]);
        assert_eq!(members(&m), ["p", "p2"]);
        // A hidden member too: still beside the stack, not inside it.
        assert!(m.split("p2", Axis::Row, "p4", "t4"));
        assert_eq!(members(&m), ["p", "p2"]);
        assert_eq!(root_ids(&m).len(), 3);
    }

    #[test]
    fn zooming_a_member_zooms_its_stack() {
        let mut m = stacked();
        assert!(!m.toggle_zoom("p"), "a tab holding only a stack has nothing to zoom out of");
        m.split("p", Axis::Row, "p3", "t3");
        assert!(m.toggle_zoom("p"));
        assert_eq!(m.tab("t").unwrap().zoomed.as_deref(), Some("st"));
        m.focus_pane("p2");
        assert_eq!(m.tab("t").unwrap().zoomed.as_deref(), Some("st"), "the zoom stays on the stack");
        assert_eq!(drawn_panes(&m), ["p2", "p3"]);
        assert!(!m.toggle_zoom("p2"), "zooming it again ends the zoom");
    }

    #[test]
    fn swapping_and_moving_take_the_whole_stack() {
        let mut m = stacked();
        m.split("p", Axis::Row, "p3", "t3");
        m.swap_panes("p2", "p3").unwrap();
        assert_eq!(root_ids(&m), ["p3", "st"], "a member swaps its stack's place");
        m.swap_panes("p", "p2").unwrap();
        assert_eq!(members(&m), ["p2", "p"], "members of one stack swap within it");
        assert!(m.move_pane("p", "p3", Some(crate::layout::Edge::Left)));
        assert_eq!(root_ids(&m), ["st", "p3"]);
        assert_eq!(members(&m), ["p2", "p"]);
        assert!(!m.move_pane("p", "p2", Some(crate::layout::Edge::Right)), "no edge drop within one stack");
    }

    #[test]
    fn closing_a_member_shows_and_focuses_its_neighbour_then_the_stack_gives_way() {
        let mut m = stacked();
        m.split("p", Axis::Row, "p3", "t3");
        m.tab_mut("t").unwrap().root.find_mut("st").unwrap().kind = crate::layout::Kind::Stack {
            children: vec![pane("p", "t1"), pane("p2", "t2"), pane("p5", "t5")],
            active: Some("p2".into()),
            header: None,
        };
        m.focus_pane("p2");
        m.focus_pane("p3");
        m.focus_pane("p2");
        assert_eq!(m.remove_pane("p2"), (false, false));
        assert_eq!(members(&m), ["p", "p5"]);
        assert_eq!(m.tab("t").unwrap().focused.as_deref(), Some("p5"), "the neighbour in its place, not p3 from before");
        assert_eq!(drawn_panes(&m), ["p5", "p3"]);
        m.remove_pane("p5");
        assert!(m.tab("t").unwrap().root.find("st").is_none(), "one member left: the stack gives way");
        assert_eq!(root_ids(&m), ["p", "p3"]);
        assert_eq!(m.tab("t").unwrap().focused.as_deref(), Some("p"));
    }

    #[test]
    fn an_emptied_stack_leaves_no_blank_place() {
        let mut m = stacked();
        m.split("p", Axis::Row, "p3", "t3");
        let root = &mut m.tab_mut("t").unwrap().root;
        root.find_mut("st").unwrap().kind = crate::layout::Kind::Stack { children: vec![], active: None, header: None };
        root.give_way_stacks();
        assert_eq!(root_ids(&m), ["p3"]);
    }

    #[test]
    fn a_pane_becomes_a_stack_and_new_members_go_after_the_shown_one() {
        let mut m = Model::default();
        m.add_space("s", "work", "/work", Tab::new("t", "task", "p", "t1"));
        m.split("p", Axis::Row, "q", "tq");
        assert!(m.stack_with("p", pane("p2", "t2"), true));
        let root = &m.tab("t").unwrap().root;
        let stack = root.slot_of("p");
        assert_ne!(stack, "p");
        assert_eq!(root.children().iter().map(|n| n.id.clone()).collect::<Vec<_>>(), [stack.clone(), "q".into()], "the stack takes p's place");
        assert_eq!(m.tab("t").unwrap().focused.as_deref(), Some("p2"));
        // Another, not shown: after the shown member (p2), and p2 stays shown and focused.
        assert!(m.stack_with("p2", pane("p3", "t3"), false));
        assert_eq!(m.stack_place("p3").map(|(_, ids)| ids), Some(vec!["p".into(), "p2".into(), "p3".into()]));
        assert_eq!(m.tab("t").unwrap().focused.as_deref(), Some("p2"));
        assert!(m.tab("t").unwrap().drawn("p2"));
        assert_eq!(m.stack_place("q"), None, "q is in no stack");
    }

    #[test]
    fn showing_a_member_without_focus_keeps_the_keyboard_on_its_stack() {
        let mut m = stacked();
        m.split("p", Axis::Row, "q", "tq");
        m.focus_pane("p");
        assert!(m.show_pane("p2"));
        assert_eq!(m.tab("t").unwrap().focused.as_deref(), Some("p2"), "the keyboard was in the stack: it follows");
        m.focus_pane("q");
        m.show_pane("p");
        assert_eq!(m.tab("t").unwrap().focused.as_deref(), Some("q"), "the keyboard was elsewhere: it stays");
        assert!(m.tab("t").unwrap().drawn("p"));
    }

    #[test]
    fn members_reorder_and_come_out_beside_their_stack() {
        let mut m = stacked();
        m.stack_with("p", pane("p3", "t3"), false);
        assert_eq!(members(&m), ["p", "p3", "p2"]);
        assert!(m.move_in_stack("p2", 0));
        assert_eq!(members(&m), ["p2", "p", "p3"]);
        assert!(m.unstack("p3", Axis::Row));
        assert_eq!(root_ids(&m), ["st", "p3"]);
        assert_eq!(members(&m), ["p2", "p"]);
        assert_eq!(m.tab("t").unwrap().focused.as_deref(), Some("p3"));
        // The last but one out: the stack gives way, and the pane goes beside what's left.
        assert!(m.unstack("p2", Axis::Column));
        assert!(m.tab("t").unwrap().root.find("st").is_none());
        assert!(!m.unstack("p", Axis::Row), "p is in no stack now");
        assert_eq!(m.tab("t").unwrap().root.panes().len(), 3);
    }

    #[test]
    fn a_member_knows_its_stack_place_and_whether_it_is_shown() {
        let mut m = stacked();
        let root = &m.tab("t").unwrap().root;
        assert_eq!(root.stack_info("p"), Some(("st".into(), 0, true)));
        assert_eq!(root.stack_info("p2"), Some(("st".into(), 1, false)));
        assert_eq!(root.stack_info("st"), None, "the stack itself is no member");
        m.split("p", Axis::Row, "q", "tq");
        assert_eq!(m.tab("t").unwrap().root.stack_info("q"), None);
    }

    // ushineko spec 002.
    #[test]
    fn a_panes_text_size_steps_within_reach_and_resets() {
        let mut m = Model::default();
        assert_eq!(m.step_font("p", 1.0, 15.0), 1.0);
        assert_eq!(m.step_font("p", -1.0, 15.0), 0.0);
        assert!(m.fonts.is_empty(), "back at the app's size: no entry");
        assert_eq!(m.step_font("p", -100.0, 15.0), -9.0, "6 px at most smaller");
        assert_eq!(m.step_font("p", 200.0, 15.0), 57.0, "72 px at most larger");
        m.reset_font("p");
        assert!(m.fonts.is_empty());
    }
}

