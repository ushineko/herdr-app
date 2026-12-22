//! HERDR (ushineko spec 006 R0): why cached views are laid out again. Off unless
//! `HERDR_APP_CACHE_TRACE` names a file; then once a second it appends a JSON line:
//! frames drawn, and per view (labelled with its type or `label`) the cached
//! prepaints reused, the ones missed by reason, what made it dirty, and how often
//! each entity was notified.

use crate::EntityId;
use std::collections::HashMap;
use std::io::Write;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

struct Trace {
    path: String,
    since: Instant,
    frames: u64,
    names: HashMap<EntityId, String>,
    hits: HashMap<EntityId, u64>,
    misses: HashMap<(EntityId, &'static str), u64>,
    dirty_from: HashMap<EntityId, EntityId>,
    origins: HashMap<(EntityId, EntityId), u64>,
    notified: HashMap<EntityId, u64>,
}

fn trace() -> Option<&'static Mutex<Trace>> {
    static TRACE: OnceLock<Option<Mutex<Trace>>> = OnceLock::new();
    TRACE
        .get_or_init(|| {
            let path = std::env::var("HERDR_APP_CACHE_TRACE").ok().filter(|p| !p.is_empty())?;
            Some(Mutex::new(Trace {
                path,
                since: Instant::now(),
                frames: 0,
                names: HashMap::new(),
                hits: HashMap::new(),
                misses: HashMap::new(),
                dirty_from: HashMap::new(),
                origins: HashMap::new(),
                notified: HashMap::new(),
            }))
        })
        .as_ref()
}

fn with(f: impl FnOnce(&mut Trace)) {
    if let Some(t) = trace() {
        f(&mut t.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
    }
}

/// Whether tracing is on.
pub fn enabled() -> bool {
    trace().is_some()
}

/// Names an entity in the trace (e.g. `mod:ushi-naruse`).
pub fn label(id: EntityId, name: impl Into<String>) {
    with(|t| {
        t.names.insert(id, name.into());
    });
}

pub(crate) fn named(id: EntityId, type_name: &'static str) {
    with(|t| {
        t.names.entry(id).or_insert_with(|| short(type_name).to_owned());
    });
}

fn short(type_name: &str) -> &str {
    let base = type_name.split('<').next().unwrap_or(type_name);
    base.rsplit("::").next().unwrap_or(base)
}

pub(crate) fn notified(id: EntityId) {
    with(|t| *t.notified.entry(id).or_default() += 1);
}

pub(crate) fn dirtied(view: EntityId, origin: EntityId) {
    with(|t| {
        t.dirty_from.entry(view).or_insert(origin);
    });
}

pub(crate) fn hit(view: EntityId) {
    with(|t| *t.hits.entry(view).or_default() += 1);
}

pub(crate) fn miss(view: EntityId, reason: &'static str) {
    with(|t| {
        *t.misses.entry((view, reason)).or_default() += 1;
        if reason == "dirty"
            && let Some(origin) = t.dirty_from.get(&view).copied()
        {
            *t.origins.entry((view, origin)).or_default() += 1;
        }
    });
}

/// A frame was drawn: the dirty marks are spent, and once a second the counts go
/// to the file.
pub(crate) fn frame() {
    with(|t| {
        t.frames += 1;
        t.dirty_from.clear();
        if t.since.elapsed().as_secs() < 1 {
            return;
        }
        let name = |id: &EntityId| {
            let n = t.names.get(id).map(String::as_str).unwrap_or("?");
            format!("{n}#{}", id.as_u64())
        };
        let esc = |s: String| s.replace('\\', "\\\\").replace('"', "\\\"");
        let mut out = format!("{{\"secs\":{:.2},\"frames\":{}", t.since.elapsed().as_secs_f64(), t.frames);
        let mut list = |key: &str, items: Vec<(String, u64)>| {
            let mut items = items;
            items.sort_by(|a, b| b.1.cmp(&a.1));
            let body: Vec<String> = items.into_iter().map(|(k, v)| format!("\"{}\":{v}", esc(k))).collect();
            out.push_str(&format!(",\"{key}\":{{{}}}", body.join(",")));
        };
        list("hits", t.hits.iter().map(|(id, n)| (name(id), *n)).collect());
        list("misses", t.misses.iter().map(|((id, r), n)| (format!("{} {r}", name(id)), *n)).collect());
        list("dirty_from", t.origins.iter().map(|((v, o), n)| (format!("{} <- {}", name(v), name(o)), *n)).collect());
        list("notified", t.notified.iter().map(|(id, n)| (name(id), *n)).collect());
        out.push_str("}\n");
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&t.path) {
            let _ = f.write_all(out.as_bytes());
        }
        t.since = Instant::now();
        t.frames = 0;
        t.hits.clear();
        t.misses.clear();
        t.origins.clear();
        t.notified.clear();
    });
}
