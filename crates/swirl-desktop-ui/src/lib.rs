pub mod draft;
pub mod single_instance;
pub mod ui;

pub use draft::{PlatformExtra, SettingsDraft, SLIDER_DEBOUNCE};
pub use single_instance::SingleInstanceGuard;
pub use ui::run_settings_window;
