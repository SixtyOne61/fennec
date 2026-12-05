//! Text search of one window: one search at a time, results streamed over
//! the event bus as `searchResults` / `searchDone` events. The files come
//! from the project's file list (`ProjectFiles`); nothing else is kept once
//! a search ends.

use crate::events::UiEvent;
use crate::session::Session;
use fennec_files::{CancelToken, ExtraTree, SearchQuery, TextSearch};
use serde::Deserialize;
use std::sync::{Mutex, PoisonError};

/// The running search of a window, if any.
#[derive(Default)]
pub struct Searches {
    current: Mutex<Option<CancelToken>>,
}

impl Searches {
    /// Stops the running search, if any.
    pub fn cancel(&self) {
        if let Some(t) = self.slot().take() {
            t.cancel();
        }
    }

    fn slot(&self) -> std::sync::MutexGuard<'_, Option<CancelToken>> {
        self.current.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A query as sent by the Search view.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct QueryArgs {
    pub pattern: String,
    pub regex: bool,
    pub match_case: bool,
    pub whole_word: bool,
    pub include: String,
    pub exclude: String,
    /// Also search the engine's public headers (when they are indexed).
    #[serde(default)]
    pub include_engine: bool,
}

impl QueryArgs {
    fn to_query(&self) -> SearchQuery {
        SearchQuery {
            pattern: self.pattern.clone(),
            regex: self.regex,
            match_case: self.match_case,
            whole_word: self.whole_word,
            include: vec![self.include.clone()],
            exclude: vec![self.exclude.clone()],
        }
    }
}

/// Starts search `id` (chosen by the window, so it knows the id before any
/// result arrives) and cancels the previous one. An invalid pattern or glob
/// is returned at once; results and the summary come as events tagged `id`.
pub fn start(session: &Session, id: u64, args: QueryArgs) -> Result<(), String> {
    let files = session.project_files().ok_or("no project")?;
    let search = TextSearch::new(files.root(), &args.to_query()).map_err(|e| e.to_string())?;
    // The engine folders, only when their headers are attached to the index.
    let extra: Vec<ExtraTree> = match session.index_roots() {
        Some((_, Some(engine))) if args.include_engine => {
            vec![fennec_index::engine_search_tree(&engine)]
        }
        _ => Vec::new(),
    };
    let token = CancelToken::new();
    if let Some(old) = session.searches.slot().replace(token.clone()) {
        old.cancel();
    }
    let bus = session.bus.clone();
    std::thread::Builder::new()
        .name("fennec-search".into())
        .spawn(move || {
            let summary = search.run_with(&files, &extra, &token, &|f| {
                bus.send(UiEvent::SearchResults { id, files: vec![f] });
            });
            bus.send(UiEvent::SearchDone { id, summary });
        })
        .map_err(|e| e.to_string())?;
    Ok(())
}
