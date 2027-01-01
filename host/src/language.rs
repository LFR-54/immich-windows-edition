//! Français ou anglais. Chaque texte montré s'écrit dans les deux langues, à l'endroit même où il sert.

use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Globalization::GetUserDefaultUILanguage;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
  #[default]
  Fr,
  En,
}

static ENGLISH: AtomicBool = AtomicBool::new(false);

/// Phrase à compléter, dans la langue choisie. S'emploie comme `format!`.
macro_rules! say {
  ($french:literal, $english:literal $(, $($argument:tt)*)?) => {
    match $crate::language::current() {
      $crate::language::Language::Fr => format!($french $(, $($argument)*)?),
      $crate::language::Language::En => format!($english $(, $($argument)*)?),
    }
  };
}

/// Texte tout fait, dans la langue choisie.
pub fn pick(french: &'static str, english: &'static str) -> &'static str {
  match current() {
    Language::Fr => french,
    Language::En => english,
  }
}

pub fn current() -> Language {
  if ENGLISH.load(Ordering::Relaxed) { Language::En } else { Language::Fr }
}

/// Sans choix enregistré, l'hôte parle la langue de Windows.
pub fn apply(chosen: Option<Language>) {
  // SAFETY: the call takes nothing and only returns a number.
  let system = unsafe { GetUserDefaultUILanguage() };
  ENGLISH.store(chosen.unwrap_or(spoken(system)) == Language::En, Ordering::Relaxed);
}

/// Français pour toutes les variantes du français, anglais pour toute autre langue de Windows.
fn spoken(system: u16) -> Language {
  const FRENCH: u16 = 0x0c;
  // Les dix premiers bits donnent la langue, les autres le pays.
  if system & 0x3ff == FRENCH { Language::Fr } else { Language::En }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn windows_decides_until_the_user_does() {
    // France, Canada, Suisse ; États-Unis, Allemagne, Espagne.
    assert!([0x040c, 0x0c0c, 0x100c].into_iter().all(|system| spoken(system) == Language::Fr));
    assert!([0x0409, 0x0407, 0x0c0a].into_iter().all(|system| spoken(system) == Language::En));
  }
}
