//! Identity of the product: everything that has to change to rename it.

pub const NAME: &str = "Immich Windows Edition";
/// Name of the file, without the extension: with no space, it is easy to type in a terminal.
pub const PROGRAM: &str = "ImmichWindowsEdition";
/// The same name, for the command pipe and the folders that other programs read: small letters and no space.
pub const ID: &str = "immich-windows-edition";
/// Log of the host: `logs\app.log`.
pub const LOG: &str = "app";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
