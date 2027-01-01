#![windows_subsystem = "windows"]

#[macro_use]
mod language;

mod access;
mod alias;
mod autostart;
mod backup;
mod cli;
mod copies;
mod crypto;
mod digest;
mod drives;
mod files;
mod firewall;
mod http;
mod immich;
mod job;
mod json;
mod layout;
mod logs;
mod machine;
mod ml;
mod panel;
mod pipe;
mod postgres;
mod process;
mod product;
mod secrets;
mod settings;
mod stack;
mod status;
mod swap;
mod tray;
mod update;
mod valkey;

use layout::Layout;
use settings::Settings;
use stack::Shared;
use std::io;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

fn main() -> ExitCode {
  let mut args: Vec<String> = std::env::args().skip(1).collect();
  let mut option = |name: &str| {
    let index = args.iter().position(|arg| arg == name)?;
    let value = args.get(index + 1).cloned();
    args.drain(index..(index + 2).min(args.len()));
    value.map(PathBuf::from)
  };
  let (root, data, target) = (option("--root"), option("--data"), option(copies::TARGET));
  let command = args.iter().position(|arg| !arg.starts_with("--")).map(|index| args.remove(index));
  let silent = matches!(command.as_deref(), None | Some("serve"));
  if !silent || args.iter().any(|arg| arg == "--help") {
    cli::attach_console();
  }
  let layout = Layout::find(root, data);
  // Des réglages illisibles seront signalés plus loin, dans la langue de Windows.
  let settings = layout.as_ref().ok().and_then(|layout| Settings::load(layout).ok());
  language::apply(settings.and_then(|settings| settings.language));
  if args.iter().any(|arg| arg == "--help") || command.as_deref() == Some("help") {
    println!("{}", cli::help());
    return ExitCode::SUCCESS;
  }

  let result = layout.and_then(|layout| match command.as_deref() {
    None => icon(layout, args.iter().any(|arg| arg == "--background")),
    Some("serve") => serve(layout),
    Some(copies::COMMAND) => copies::run(&layout, target, args.iter().any(|arg| arg == copies::COMPLETE)),
    Some(command) => cli::run(&layout, command, &args),
  });
  match result {
    Ok(()) => ExitCode::SUCCESS,
    Err(error) => {
      if command.is_none() {
        tray::alert(&error.to_string());
      } else {
        eprintln!("{error}");
      }
      ExitCode::FAILURE
    }
  }
}

/// `background` : ouvert par Windows, l'hôte ne montre que son icône. Lancé par l'utilisateur, il ouvre aussi le panneau ;
/// s'il tournait déjà, il ne fait que cela.
fn icon(layout: Layout, background: bool) -> io::Result<()> {
  let claim = pipe::claim(&layout.instance());
  let shared = claim.ok().map(|claim| launch(layout.clone(), claim)).transpose()?;
  if !background {
    panel::open(&layout);
  }
  shared.map_or(Ok(()), |shared| tray::run(shared).map_err(Into::into))
}

/// Le canal est réservé avant toute chose : deux instances ne touchent jamais aux mêmes données.
fn launch(layout: Layout, claim: pipe::Claim) -> io::Result<Arc<Shared>> {
  let shared = stack::spawn(layout)?;
  pipe::serve(claim, shared.clone())?;
  if shared.settings().startup.start_server {
    shared.send(stack::Order::Start);
  }
  Ok(shared)
}

/// Même superviseur sans icône, pour les essais et le mode service.
fn serve(layout: Layout) -> io::Result<()> {
  let claim = pipe::claim(&layout.instance())?;
  let shared = launch(layout, claim)?;
  while !shared.wait_finished(Duration::from_secs(3600)) {}
  Ok(())
}