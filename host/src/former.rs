//! Passage from "Vitrine", the first name of the project, which the versions up to 4.0.1.6 gave to their files, to their
//! database role and to their exchanges with the server. Nothing else in the host knows it.
//!
//! An update tries the new version and goes back to the old one if it fails: the host therefore still speaks to a server
//! of that time in its own words.

use crate::layout::{Layout, instance_of};
use crate::process::Environment;
use crate::{alias, files, product};
use std::io;
use std::path::PathBuf;

const NAME: &str = "Vitrine";
pub const ROLE: &str = "vitrine";
pub const EVENT_MARK: &str = "@vitrine ";
/// Start of the backups exported under this name.
pub const MAGIC: &[u8; 8] = b"VITRINE\x01";
/// Settings, in the data folder and in the backups.
pub const SETTINGS: &str = "vitrine.json";
/// File that `postgresql.conf` reads.
pub const DATABASE_SETTINGS: &str = "vitrine.conf";

/// Archive of our sources, next to the website.
pub const SOURCES: &str = "vitrine-sources.zip";
/// Log of the host.
pub const LOG: &str = "vitrine";

/// Files of the data folder, and the name they have now.
const FILES: [(&str, &str); 5] = [
  ("config/vitrine.json", "config/settings.json"),
  ("db/vitrine.prepared", "db/host.prepared"),
  ("db/vitrine.restauration", "db/host.restoring"),
  ("db/vitrine.menage", "db/host.leftover"),
  (".vitrine-install.json", ".immich-windows-edition.json"),
];

/// Gives the role of the server the name that this version expects, in one direction or the other. To be run in the
/// `postgres` database.
pub fn take_role(old: bool) -> String {
  let (from, to) = if old { ("immich", ROLE) } else { (ROLE, "immich") };
  format!("DO $$ BEGIN
  IF EXISTS (SELECT FROM pg_roles WHERE rolname = '{from}') AND NOT EXISTS (SELECT FROM pg_roles WHERE rolname = '{to}') THEN
    ALTER ROLE {from} RENAME TO {to};
  END IF;
END $$;")
}

/// Gives the key of the server its present name, in the database of Immich. Without it, the server would look for missing AI results once more.
pub const ADOPT_KEYS: &str = "DO $$ BEGIN
  IF to_regclass('public.system_metadata') IS NOT NULL THEN
    DELETE FROM public.system_metadata WHERE key = 'vitrine-ml-backfill-v1'
      AND EXISTS (SELECT FROM public.system_metadata WHERE key = 'windows-ml-backfill-v1');
    UPDATE public.system_metadata SET key = 'windows-ml-backfill-v1' WHERE key = 'vitrine-ml-backfill-v1';
  END IF;
END $$;";

/// True for a version whose server speaks under the old name. They were written `4.0.1-5`, except the last one.
pub fn spoken_by(version: &str) -> bool {
  version.contains('-') || version == "4.0.1.6"
}

/// Numbers that put a version in order. `4.0.1-5` and `4.0.1.6` came before `4.0.1.1`, where the count started again.
pub fn rank(version: &str) -> Vec<u32> {
  let mut numbers: Vec<u32> = version.split(['.', '-']).map(|part| part.parse().unwrap_or(0)).collect();
  if spoken_by(version) && numbers.len() == 4 {
    numbers.insert(3, 0);
  }
  numbers
}

/// Repeats the variables of the server under the names an old version reads.
pub fn translate(env: &mut Environment) {
  let old = env.iter().filter_map(|(name, value)| {
    let rest = name.to_str()?.strip_prefix("IWE_")?;
    Some((format!("VITRINE_{rest}").into(), value.clone()))
  });
  let old: Vec<_> = old.collect();
  env.extend(old);
}

/// Renames the files of the data folder. Can be replayed: what already has its new name stays.
pub fn rename_files(layout: &Layout) -> io::Result<()> {
  for (from, to) in FILES.map(|(from, to)| (layout.data.join(from), layout.data.join(to))) {
    if from.exists() && !to.exists() {
      files::rename(&from, &to)?;
    }
  }
  for instance in instances(layout) {
    // Made again under the new name the first time they are needed.
    let _ = alias::remove(&instance);
  }
  Ok(())
}

/// Identifiers this installation may have had. The installer moves the data folder when it carried the old name.
fn instances(layout: &Layout) -> Vec<String> {
  folders(layout).iter().map(|folder| instance_of(ROLE, folder)).collect()
}

fn folders(layout: &Layout) -> Vec<PathBuf> {
  let name = layout.data.file_name().unwrap_or_default().to_string_lossy();
  let old = name.strip_prefix(product::NAME).map(|rest| layout.data.with_file_name(format!("{NAME}{rest}")));
  [Some(layout.data.clone()), old].into_iter().flatten().collect()
}

/// Firewall rules made by the earlier versions. They are still good: making them again would ask for the user's consent.
pub fn firewall_rules(layout: &Layout) -> Vec<String> {
  let current = instance_of(product::NAME, &layout.data);
  let all = folders(layout).into_iter().flat_map(|folder| [product::NAME, NAME].map(|name| instance_of(name, &folder)));
  all.filter(|name| *name != current).collect()
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::ffi::OsString;
  use std::fs;

  #[test]
  fn only_the_versions_of_that_time_speak_under_the_old_name() {
    assert!(["4.0.1-1", "4.0.1-5", "4.0.1.6"].into_iter().all(spoken_by));
    assert!(!["4.0.1.1", "4.0.1.7", "4.0.2.6", ""].into_iter().any(spoken_by));
  }

  #[test]
  fn an_old_server_receives_both_spellings() {
    let mut env = Environment::from([("IWE_ML".into(), "1".into()), ("IMMICH_PORT".into(), "2283".into())]);
    translate(&mut env);
    assert_eq!(env.get(&OsString::from("VITRINE_ML")), Some(&OsString::from("1")));
    assert!(env.len() == 3 && env.contains_key(&OsString::from("IWE_ML")));
  }

  #[test]
  fn files_take_their_new_name_once_and_keep_their_content() {
    let root = std::env::temp_dir().join(format!("iwe-former-{}", std::process::id()));
    let layout = Layout { root: root.clone(), data: root.join("Immich Windows Edition"), version: "4.0.1.1".into() };
    for folder in ["config", "db"] {
      fs::create_dir_all(layout.dir(folder)).unwrap();
    }
    for (from, _) in FILES {
      fs::write(layout.data.join(from), from).unwrap();
    }
    for _ in 0..2 {
      rename_files(&layout).unwrap();
      for (from, to) in FILES {
        assert!(!layout.data.join(from).exists(), "{from}");
        assert_eq!(fs::read_to_string(layout.data.join(to)).unwrap(), from);
      }
    }
    // A file left by someone does not replace the one in use.
    fs::write(layout.data.join("config/vitrine.json"), "late").unwrap();
    rename_files(&layout).unwrap();
    assert_eq!(fs::read_to_string(layout.config_file()).unwrap(), "config/vitrine.json");
    fs::remove_dir_all(&root).unwrap();
  }

  #[test]
  fn the_rules_of_the_old_folder_are_still_known() {
    let layout = |name: &str| Layout { root: "C:/p".into(), data: format!("C:/Home/a/{name}").into(), version: String::new() };
    let rules = firewall_rules(&layout("Immich Windows Edition"));
    assert_eq!(rules.len(), 3);
    let old = instance_of("", &layout("Vitrine").data);
    assert!(rules.contains(&format!("Vitrine{old}")) && rules.contains(&format!("{}{old}", product::NAME)));
    assert_eq!(firewall_rules(&layout("Photos")).len(), 1);
  }
}
