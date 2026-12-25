//! `rikurid [--home DIR] [--socket PATH]`: open the canonical store under
//! DIR and serve the local socket PATH (default `DIR/run/rikurid.sock`).
//! DIR defaults to `$RIKURI_HOME`, then `~/.local/share/rikuri`.
//! `rikurid [--home DIR] key save|check|restore FILE` looks after the spare
//! of the master key instead (`rikurid::keys`); `backup` and `restore` make
//! an encrypted copy of DIR and bring one back (`rikurid::backups`).

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use rikuri_domain::{SystemClock, SystemIdSource};
use rikurid::backups::{self, BackupCommand, Restore, Said};
use rikurid::crash::{CrashHook, NoCrash};
use rikurid::keys::{self, KeyCommand};
use rikurid::{Idempotency, Kernel, KernelConfig, server};

fn main() -> ExitCode {
    if std::env::args_os()
        .skip(1)
        .any(|a| a == "--help" || a == "-h")
    {
        let _ = writeln!(std::io::stdout(), "{USAGE}");
        return ExitCode::SUCCESS;
    }
    // a panic's message can quote what was being read, so only its place is
    // logged
    std::panic::set_hook(Box::new(|p| {
        let place = p.location().map(ToString::to_string);
        let place = place.unwrap_or_else(|| "an unknown place".into());
        let _ = writeln!(std::io::stderr(), "rikurid: internal failure at {place}");
    }));
    let mut err = std::io::stderr();
    match run(&mut err) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            let _ = writeln!(err, "rikurid: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run(log: &mut dyn Write) -> Result<(), String> {
    let Args { home, socket, once } = args()?;
    if let Some(once) = once {
        let done = match once {
            Once::Key(command, spare) => keys::run(command, &home, &spare)?,
            Once::Backup(command) => backups::run(&command, &home)?,
        };
        return writeln!(std::io::stdout(), "{done}").map_err(|e| e.to_string());
    }
    let (crash, idempotency) = test_hooks(log)?;
    let kernel = Kernel::open(
        &home,
        KernelConfig {
            ids: Box::new(SystemIdSource::new()),
            clock: Box::new(SystemClock),
            crash,
            idempotency,
        },
    )
    .map_err(|e| format!("cannot open {}: {e}", home.display()))?;
    #[cfg(feature = "crash-injection")]
    let kernel = kernel.with_importers(vec![Box::new(rikurid::test_importer::Lines)]);
    let report = kernel.check_consistency();
    if !report.problems.is_empty() {
        let _ = writeln!(
            log,
            "rikurid: WARNING the ledger-consistency check failed (state and history disagree, \
             or the check could not run), so writes are refused until repaired (quarantine): {}",
            report.problems.join("; ")
        );
    }
    if let Some(why) = kernel.content_problem() {
        let _ = writeln!(log, "rikurid: WARNING stored content is unavailable: {why}");
    }
    if kernel.needs_spare_key() {
        let _ = writeln!(
            log,
            "rikurid: NOTE no spare key was ever saved; without one, losing the key file loses \
             the stored content. Stop rikurid and run: rikurid key save FILE"
        );
    }
    let socket = socket.unwrap_or_else(|| server::socket_path(&home));
    let listener =
        server::bind(&socket).map_err(|e| format!("cannot bind {}: {e}", socket.display()))?;
    let _ = writeln!(log, "rikurid: ready on {}", socket.display());
    server::serve(&kernel, &listener, log).map_err(|e| e.to_string())
}

const USAGE: &str = "usage: rikurid [--home DIR] [--socket PATH]
       rikurid [--home DIR] key save FILE     save a spare of the key that opens stored content
       rikurid [--home DIR] key check FILE    check that a spare opens what is stored
       rikurid [--home DIR] key restore FILE  put the key back from a spare
       rikurid [--home DIR] backup FOLDER     make an encrypted backup in a folder
       rikurid [--home DIR] backup --same FOLDER
       rikurid [--home DIR] backup --copy FOLDER
                                              the same, when rikurid asks whether the folder is the
                                              one it knows or a copy of it
       rikurid [--home DIR] backup --drop FOLDER
                                              stop telling a folder that is gone for good what
                                              was forgotten
       rikurid [--home DIR] restore [--verify] [--record-lost] BACKUP SPARE
                                              bring a home back from a backup and the spare key;
                                              --verify only tries it out, --record-lost goes on
                                              without knowing what was forgotten since
Stop rikurid before using these commands.";

/// Something to do instead of running the daemon.
enum Once {
    Key(KeyCommand, PathBuf),
    Backup(BackupCommand),
}

struct Args {
    home: PathBuf,
    socket: Option<PathBuf>,
    once: Option<Once>,
}

/// What follows `backup` or `restore`: flags first, then paths.
fn backup_command(word: &str, rest: Vec<std::ffi::OsString>) -> Option<BackupCommand> {
    let at = rest
        .iter()
        .position(|a| !a.to_string_lossy().starts_with("--"))?;
    let (flags, paths) = rest.split_at(at);
    let has = |flag: &str| flags.iter().any(|f| f == flag);
    let paths: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
    match (word, paths.as_slice(), flags.len()) {
        ("backup", [folder], n) if n == 0 || has("--same") || has("--copy") => {
            let said = match (n, has("--same")) {
                (0, _) => Said::Nothing,
                (1, true) => Said::Same,
                (1, false) => Said::Copy,
                _ => return None,
            };
            Some(BackupCommand::Save {
                folder: folder.clone(),
                said,
            })
        }
        ("backup", [folder], 1) if has("--drop") => Some(BackupCommand::Drop {
            folder: folder.clone(),
        }),
        ("restore", [backup, spare], n) => {
            let (verify, record_lost) = (has("--verify"), has("--record-lost"));
            (n == usize::from(verify) + usize::from(record_lost)).then(|| {
                BackupCommand::Restore(Restore {
                    backup: backup.clone(),
                    spare: spare.clone(),
                    verify,
                    record_lost,
                })
            })
        }
        _ => None,
    }
}

fn args() -> Result<Args, String> {
    let (mut home, mut socket, mut once) = (None, None, None);
    let mut args = std::env::args_os().skip(1);
    while let Some(flag) = args.next() {
        let flag = flag.to_string_lossy().into_owned();
        if matches!(flag.as_str(), "backup" | "restore") && socket.is_none() {
            let command = backup_command(&flag, args.by_ref().collect());
            once = Some(Once::Backup(command.ok_or_else(|| USAGE.to_owned())?));
            break;
        }
        let value = args.next().ok_or_else(|| USAGE.to_owned())?;
        match flag.as_str() {
            "--home" if home.is_none() => home = Some(PathBuf::from(value)),
            "key" if socket.is_none() => {
                let command =
                    KeyCommand::parse(&value.to_string_lossy()).ok_or_else(|| USAGE.to_owned())?;
                let file = args.next().ok_or_else(|| USAGE.to_owned())?;
                if args.next().is_some() {
                    return Err(USAGE.to_owned());
                }
                once = Some(Once::Key(command, PathBuf::from(file)));
            }
            "--socket" if socket.is_none() => socket = Some(PathBuf::from(value)),
            _ => return Err(USAGE.to_owned()),
        }
    }
    let home = match home {
        Some(h) => h,
        None => match std::env::var_os("RIKURI_HOME") {
            Some(dir) => PathBuf::from(dir),
            None => std::env::var_os("HOME")
                .map(|h| PathBuf::from(h).join(".local/share/rikuri"))
                .ok_or_else(|| "set --home, RIKURI_HOME or HOME".to_owned())?,
        },
    };
    Ok(Args { home, socket, once })
}

/// Test hooks exist only in `crash-injection` builds. A production build
/// that sees the test variables says so instead of silently ignoring them.
#[cfg(not(feature = "crash-injection"))]
fn test_hooks(log: &mut dyn Write) -> Result<(Box<dyn CrashHook>, Idempotency), String> {
    for var in ["RIKURI_CRASH_AT", "RIKURI_TEST_DISABLE_IDEMPOTENCY"] {
        if std::env::var_os(var).is_some() {
            let _ = writeln!(
                log,
                "rikurid: {var} is set but this build has no crash injection; ignored"
            );
        }
    }
    Ok((Box::new(NoCrash), Idempotency::Enforced))
}

#[cfg(feature = "crash-injection")]
fn test_hooks(log: &mut dyn Write) -> Result<(Box<dyn CrashHook>, Idempotency), String> {
    let crash: Box<dyn CrashHook> = match std::env::var("RIKURI_CRASH_AT") {
        Ok(spec) => {
            let _ = writeln!(log, "rikurid: TEST BUILD: will stop at {spec}");
            Box::new(rikurid::crash::HangAtPoint::from_spec(&spec)?)
        }
        Err(_) => Box::new(NoCrash),
    };
    let idempotency = if std::env::var_os("RIKURI_TEST_DISABLE_IDEMPOTENCY").is_some() {
        let _ = writeln!(
            log,
            "rikurid: TEST BUILD: idempotency DISABLED for the T00.08 regression"
        );
        Idempotency::DisabledForRegressionTest
    } else {
        Idempotency::Enforced
    };
    Ok((crash, idempotency))
}
