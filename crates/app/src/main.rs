mod db;
mod ui;

use anyhow::Result;
use eframe::egui;
use std::sync::Arc;

fn main() -> Result<()> {
    let db_path = std::env::var("JANUS_DB_PATH").unwrap_or_else(|_| default_db_path());
    if let Some(parent) = std::path::Path::new(&db_path).parent() {
        std::fs::create_dir_all(parent).ok();
    }
    let db = db::Db::open(&db_path)?;
    db.init()?;

    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("node") {
        let once = args.iter().any(|a| a == "--once");
        ui::node_loop(Arc::new(db), once).map_err(|e| anyhow::anyhow!(e))?;
        return Ok(());
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([900.0, 600.0])
            .with_title("Janus-RS"),
        ..Default::default()
    };

    let app = ui::JanusApp::new(db);
    eframe::run_native("Janus-RS", options, Box::new(|cc| Ok(Box::new(ui::JanusApp::with_cc(app, cc)))))
        .map_err(|e| anyhow::anyhow!("eframe error: {e}"))?;
    Ok(())
}

fn default_db_path() -> String {
    let base = std::env::var("XDG_DATA_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| std::env::var("HOME").ok().map(|h| format!("{h}/.local/share")))
        .unwrap_or_else(|| ".".to_string());
    format!("{base}/janus-rs/janus.db")
}
