//! Text search of one window: one search at a time, results streamed over
//! the event bus as `searchResults` / `searchDone` events. Nothing is kept
//! once a search ends.

use crate::events::UiEvent;
use crate::session::Session;
use fennec_files::{CancelToken, SearchQuery, TextSearch};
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
pub struct QueryArgs {
    pub pattern: String,
    pub regex: bool,
    pub match_case: bool,
    pub whole_word: bool,
    pub include: String,
    pub exclude: String,
}

impl From<QueryArgs> for SearchQuery {
    fn from(q: QueryArgs) -> Self {
        Self {
            pattern: q.pattern,
            regex: q.regex,
            match_case: q.match_case,
            whole_word: q.whole_word,
            include: vec![q.include],
            exclude: vec![q.exclude],
        }
    }
}

/// Starts search `id` (chosen by the window, so it knows the id before any
/// result arrives) and cancels the previous one. An invalid pattern or glob
/// is returned at once; results and the summary come as events tagged `id`.
pub fn start(session: &Session, id: u64, query: SearchQuery) -> Result<(), String> {
    let files = session.project_files().ok_or("no project")?;
    let search = TextSearch::new(files.root(), &query).map_err(|e| e.to_string())?;
    let token = CancelToken::new();
    if let Some(old) = session.searches.slot().replace(token.clone()) {
        old.cancel();
    }
    let bus = session.bus.clone();
    std::thread::Builder::new()
        .name("fennec-search".into())
        .spawn(move || {
            let exclusions = files.exclusions();
            let summary = search.run(&exclusions, &token, &|f| {
                bus.send(UiEvent::SearchResults { id, files: vec![f] });
            });
            bus.send(UiEvent::SearchDone { id, summary });
        })
        .map_err(|e| e.to_string())?;
    Ok(())
}
