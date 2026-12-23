use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use crate::traits::{HarnessAdapter, ProviderAdapter};

/// Runtime registry for live adapter instances.
/// Persistence is handled by the server's DB layer; this holds active adapters.
#[derive(Default)]
pub struct AdapterRegistry {
    harnesses: RwLock<HashMap<String, Arc<dyn HarnessAdapter>>>,
    providers: RwLock<HashMap<String, Arc<dyn ProviderAdapter>>>,
}

impl AdapterRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_harness(&self, id: String, adapter: Arc<dyn HarnessAdapter>) {
        self.harnesses.write().expect("registry lock").insert(id, adapter);
    }

    pub fn get_harness(&self, id: &str) -> Option<Arc<dyn HarnessAdapter>> {
        self.harnesses.read().expect("registry lock").get(id).cloned()
    }

    pub fn list_harness_ids(&self) -> Vec<String> {
        self.harnesses.read().expect("registry lock").keys().cloned().collect()
    }

    pub fn register_provider(&self, id: String, adapter: Arc<dyn ProviderAdapter>) {
        self.providers.write().expect("registry lock").insert(id, adapter);
    }

    pub fn get_provider(&self, id: &str) -> Option<Arc<dyn ProviderAdapter>> {
        self.providers.read().expect("registry lock").get(id).cloned()
    }

    pub fn list_provider_ids(&self) -> Vec<String> {
        self.providers.read().expect("registry lock").keys().cloned().collect()
    }
}
