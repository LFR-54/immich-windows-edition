//! Droits d'accès : canal de commande et données réservés au compte qui a lancé l'hôte.

use std::io;
use std::mem::size_of;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use windows::Win32::Foundation::{HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
  ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, GetNamedSecurityInfoW, SDDL_REVISION_1,
  SE_FILE_OBJECT,
};
use windows::Win32::Security::{
  GetTokenInformation, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
  TokenUser,
};
use windows::Win32::Storage::FileSystem::CreateDirectoryW;
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::{HSTRING, PWSTR};

/// Descripteur de sécurité alloué par Windows, libéré avec la valeur.
pub struct Access(PSECURITY_DESCRIPTOR);

impl Access {
  /// `flags` : drapeaux d'héritage, `rights` : droits accordés, au format SDDL.
  fn new(flags: &str, rights: &str, administrators: bool) -> io::Result<Self> {
    let user = user_sid()?;
    // Propriétaire explicite : pour un programme élevé, Windows choisirait le groupe des administrateurs. Le panneau
    // vérifie ainsi que le canal appartient bien à son utilisateur avant d'y confier un secret.
    let mut text = format!("O:{user}D:P(A;{flags};{rights};;;{user})(A;{flags};{rights};;;SY)");
    if administrators {
      text += &format!("(A;{flags};{rights};;;BA)");
    }
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    // SAFETY: the descriptor is freed by Drop.
    unsafe {
      ConvertStringSecurityDescriptorToSecurityDescriptorW(&HSTRING::from(text), SDDL_REVISION_1, &mut descriptor, None)?;
    }
    Ok(Self(descriptor))
  }

  pub fn pipe() -> io::Result<Self> {
    Self::new("", "GA", false)
  }

  /// À utiliser tant que `self` existe.
  pub fn attributes(&self) -> SECURITY_ATTRIBUTES {
    SECURITY_ATTRIBUTES {
      nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
      lpSecurityDescriptor: self.0.0,
      bInheritHandle: false.into(),
    }
  }
}

impl Drop for Access {
  fn drop(&mut self) {
    // SAFETY: the descriptor was allocated by the conversion function.
    unsafe { LocalFree(Some(HLOCAL(self.0.0))) };
  }
}

/// Crée un dossier que les autres comptes de la machine ne peuvent pas lire, même hors du profil de l'utilisateur.
pub fn create_private_dir(path: &Path) -> io::Result<()> {
  if let Some(parent) = path.parent() {
    std::fs::create_dir_all(parent)?;
  }
  let access = Access::new("OICI", "FA", true)?;
  // SAFETY: the attributes refer to `access`, which outlives the call.
  unsafe { CreateDirectoryW(&HSTRING::from(path), Some(&access.attributes()))? };
  Ok(())
}

/// Crée un dossier privé s'il manque ; un dossier déjà là garde ses droits.
pub fn private_dir(path: &Path) -> io::Result<()> {
  if path.is_dir() { Ok(()) } else { create_private_dir(path) }
}

/// Vrai si le compte courant est propriétaire de ce fichier ou dossier.
pub fn owned_by_user(path: &Path) -> io::Result<bool> {
  let mut owner = PSID::default();
  let mut descriptor = PSECURITY_DESCRIPTOR::default();
  // SAFETY: `owner` points inside `descriptor`, which is freed once the text has been copied.
  unsafe {
    let (name, wanted) = (HSTRING::from(path), OWNER_SECURITY_INFORMATION);
    GetNamedSecurityInfoW(&name, SE_FILE_OBJECT, wanted, Some(&mut owner), None, None, None, &mut descriptor).ok()?;
    let text = sid_text(owner);
    LocalFree(Some(HLOCAL(descriptor.0)));
    Ok(text? == user_sid()?)
  }
}

/// # Safety
/// `sid` doit désigner un identifiant valide.
unsafe fn sid_text(sid: PSID) -> io::Result<String> {
  unsafe {
    let mut text = PWSTR::null();
    ConvertSidToStringSidW(sid, &mut text)?;
    let copy = text.to_string().map_err(io::Error::other);
    LocalFree(Some(HLOCAL(text.0.cast())));
    copy
  }
}

pub fn user_sid() -> io::Result<String> {
  // SAFETY: the token is closed by its owner and the buffer is aligned and large enough for TOKEN_USER.
  unsafe {
    let mut token = HANDLE::default();
    OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
    let token = OwnedHandle::from_raw_handle(token.0);
    let mut buffer = [0u64; 32];
    let mut size = 0;
    let bytes = size_of::<[u64; 32]>() as u32;
    GetTokenInformation(HANDLE(token.as_raw_handle()), TokenUser, Some(buffer.as_mut_ptr().cast()), bytes, &mut size)?;
    sid_text((*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid)
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_private_folder_does_not_inherit_the_rights_of_its_parent() {
    let path = std::env::temp_dir().join(format!("vitrine-prive-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    create_private_dir(&path).unwrap();
    std::fs::write(path.join("secret"), "x").unwrap();
    let rights = crate::files::tests::quiet("icacls").arg(path.join("secret")).output().unwrap();
    let text = String::from_utf8_lossy(&rights.stdout).into_owned();
    // Le compte, SYSTEM et les administrateurs, rien d'autre.
    assert_eq!(text.matches(":(I)(F)").count(), 3, "{text}");
    std::fs::remove_dir_all(&path).unwrap();
  }
}