//! Persistent Muelle configuration stored in `%APPDATA%\Muelle\config.json`.

mod config;
mod dock;
mod look;
mod menu_icon;
mod search;
mod store;
mod weather;
mod widgets;
pub use config::*;
pub use dock::*;
pub use look::*;
pub use menu_icon::*;
pub use search::*;
pub use store::*;
pub use weather::*;
pub use widgets::*;
