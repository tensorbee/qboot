//! Resource limits are installed before the worker acknowledges configuration.
use qboot_core::knowledge::extractor::Policy;
use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};
pub fn install(address_space: u64, policy: &Policy) -> std::io::Result<()> {
    policy.validate()?;
    if address_space == 0 || address_space > i64::MAX as u64 {
        return Err(std::io::Error::other("invalid address-space limit"));
    }
    for (resource, soft, hard) in [
        (Resource::Core, 0, 0),
        (Resource::Cpu, policy.cpu_soft, policy.cpu_hard),
        (Resource::As, address_space, address_space),
    ] {
        setrlimit(
            resource,
            Rlimit {
                current: Some(soft),
                maximum: Some(hard),
            },
        )?;
        let installed = getrlimit(resource);
        if installed.current != Some(soft) || installed.maximum != Some(hard) {
            return Err(std::io::Error::other("resource limit readback mismatch"));
        }
    }
    Ok(())
}
