use std::sync::Arc;
use tokio::sync::broadcast;

use janus_core::{AdapterRegistry, EventRecord};
use crate::db::Db;

#[derive(Clone)]
pub struct AppState {
    pub db: Db,
    pub registry: Arc<AdapterRegistry>,
    pub events_tx: broadcast::Sender<EventRecord>,
    pub admin_token: Option<String>,
}

impl AppState {
    pub fn new(db: Db, admin_token: Option<String>) -> Self {
        let (events_tx, _) = broadcast::channel(256);
        Self { db, registry: Arc::new(AdapterRegistry::new()), events_tx, admin_token }
    }

    pub fn emit(&self, event: EventRecord) {
        // best-effort: no subscribers is fine
        let _ = self.events_tx.send(event);
    }
}
