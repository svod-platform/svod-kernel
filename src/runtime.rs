//! Process role is fixed at startup. Draining is one-way for this process.
use std::sync::{
    OnceLock,
    atomic::{AtomicBool, Ordering},
};
use tokio::sync::Notify;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mode {
    #[default]
    All,
    Api,
    Worker,
    Scheduler,
}

impl std::str::FromStr for Mode {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> anyhow::Result<Self> {
        match s {
            "all" => Ok(Self::All),
            "api" => Ok(Self::Api),
            "worker" => Ok(Self::Worker),
            "scheduler" => Ok(Self::Scheduler),
            _ => anyhow::bail!("SVOD_MODE: expected all, api, worker or scheduler"),
        }
    }
}

static MODE: OnceLock<Mode> = OnceLock::new();
static DRAINING: AtomicBool = AtomicBool::new(false);
static SHUTDOWN: Notify = Notify::const_new();

pub fn configure() -> anyhow::Result<Mode> {
    let mode = crate::config::str_var("SVOD_MODE")
        .as_deref()
        .unwrap_or("all")
        .parse()?;
    anyhow::ensure!(
        *MODE.get_or_init(|| mode) == mode,
        "cannot change process role at runtime"
    );
    Ok(mode)
}

pub fn mode() -> Mode {
    MODE.get().copied().unwrap_or_default()
}

pub fn workers_enabled() -> bool {
    matches!(mode(), Mode::All | Mode::Worker)
}

pub fn scheduling_enabled() -> bool {
    matches!(mode(), Mode::All | Mode::Scheduler)
}

pub fn draining() -> bool {
    DRAINING.load(Ordering::Acquire)
}

pub fn drain() {
    DRAINING.store(true, Ordering::Release);
    SHUTDOWN.notify_waiters();
}

pub async fn shutdown() {
    let notified = SHUTDOWN.notified();
    if !draining() {
        notified.await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_unknown_roles_instead_of_starting_background_workers() {
        assert!("read-only".parse::<Mode>().is_err());
        assert_eq!("api".parse::<Mode>().ok(), Some(Mode::Api));
        assert_eq!("scheduler".parse::<Mode>().ok(), Some(Mode::Scheduler));
        assert_eq!("worker".parse::<Mode>().ok(), Some(Mode::Worker));
    }
}
