//! Identity of the product: everything that has to change to rename it.

pub const NAME: &str = "Immich Windows Edition";
/// Name of the file, without the extension: with no space, it is easy to type in a terminal.
pub const PROGRAM: &str = "ImmichWindowsEdition";
/// Internal name, inherited from the first name of the project. It names the command pipe, the database role, the settings
/// file and the exchanges with the server: changing it would cut the host off from data and versions already installed.
pub const ID: &str = "vitrine";
/// Log of the host: `logs\app.log`.
pub const LOG: &str = "app";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
