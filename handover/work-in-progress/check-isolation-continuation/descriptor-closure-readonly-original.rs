//! Single-threaded trusted bootstrap. Close inherited capabilities before the
//! OS sandbox or any project-controlled interpreter/script is entered.
#![forbid(unsafe_code)]

fn main() {
    if let Err(error) = launch() {
        eprintln!("Confined check bootstrap refused: {error}");
        std::process::exit(125);
    }
}

#[cfg(not(target_os = "macos"))]
fn launch() -> Result<(), Box<dyn std::error::Error>> {
    Err("no qualified isolation backend for this platform".into())
}

#[cfg(target_os = "macos")]
fn launch() -> Result<(), Box<dyn std::error::Error>> {
    use std::{os::unix::process::CommandExt, path::Path, process::Command};
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    if args.len() < 3
        || args[0] != "--qboot-confined-check-v1"
        || args[1].len() > 64 * 1024
        || !Path::new(&args[2]).is_absolute()
        || args.len() > 256
    {
        return Err("invalid internal launch request".into());
    }
    close_inherited()?;
    install_limits()?;
    // A fresh exec of the fixed OS backend; there is no unsandboxed retry path.
    let error = Command::new("/usr/bin/sandbox-exec")
        .arg("-p")
        .arg(&args[1])
        .args(&args[2..])
        .exec();
    Err(error.into())
}

#[cfg(target_os = "macos")]
fn descriptors() -> Result<Vec<i32>, Box<dyn std::error::Error>> {
    let mut result = vec![];
    // The only listing descriptor is closed when this function returns, before
    // any numeric close. This standalone process has never started a thread.
    for entry in std::fs::read_dir("/dev/fd")? {
        let entry = entry?;
        let fd: i32 = entry
            .file_name()
            .to_str()
            .ok_or("non UTF-8 descriptor")?
            .parse()?;
        if fd > 2 {
            result.push(fd);
        }
        if result.len() > 65536 {
            return Err("too many inherited descriptors".into());
        }
    }
    Ok(result)
}

#[cfg(target_os = "macos")]
fn close_inherited() -> Result<(), Box<dyn std::error::Error>> {
    for fd in descriptors()? {
        match nix::unistd::close(fd) {
            Ok(()) | Err(nix::errno::Errno::EBADF) => {}
            Err(error) => return Err(error.into()),
        }
    }
    // A fresh enumeration contains only its own already-closed listing handle.
    // fcntl is unnecessary: another close must be EBADF for every listed number.
    for fd in descriptors()? {
        match nix::unistd::close(fd) {
            Err(nix::errno::Errno::EBADF) => {}
            _ => return Err("an inherited descriptor survived closure".into()),
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn install_limits() -> Result<(), Box<dyn std::error::Error>> {
    use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};
    for (resource, soft, hard) in [
        (Resource::Core, 0, 0),
        (Resource::Nproc, 0, 0),
        (Resource::Cpu, 300, 301),
        (Resource::Fsize, 64 * 1024 * 1024, 64 * 1024 * 1024),
        (Resource::Nofile, 128, 128),
    ] {
        let limit = Rlimit {
            current: Some(soft),
            maximum: Some(hard),
        };
        setrlimit(resource, limit)?;
        let actual = getrlimit(resource);
        if actual.current != limit.current || actual.maximum != limit.maximum {
            return Err("resource limit readback mismatch".into());
        }
    }
    Ok(())
}
