//! Identité du produit : tout ce qu'il faut changer pour le renommer.

pub const NAME: &str = "Immich Windows Edition";
/// Nom du fichier, sans l'extension : sans espace, il s'écrit facilement dans un terminal.
pub const PROGRAM: &str = "ImmichWindowsEdition";
/// Nom interne, hérité du premier nom du projet. Il désigne le canal de commande, le rôle de la base, le fichier des
/// réglages et les échanges avec le serveur : le changer couperait l'hôte des données et des versions déjà installées.
pub const ID: &str = "vitrine";
/// Journal de l'hôte : `logs\app.log`.
pub const LOG: &str = "app";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
