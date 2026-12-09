use crate::local::{LocalError, Result};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::Duration;
use tokio::time::Instant;

pub enum Process {
    Native {
        child: Child,
        tree: crate::platform::process::Tree,
        port: u16,
    },
    #[cfg(test)]
    Fake(std::sync::Arc<std::sync::atomic::AtomicBool>),
}
impl Process {
    pub fn terminate(&mut self) {
        match self {
            Self::Native { child, tree, .. } => {
                tree.stop();
                let _ = child.kill();
                let _ = child.wait();
            }
            #[cfg(test)]
            Self::Fake(alive) => alive.store(false, std::sync::atomic::Ordering::SeqCst),
        }
    }
    pub fn alive(&mut self) -> bool {
        match self {
            Self::Native { child, .. } => matches!(child.try_wait(), Ok(None)),
            #[cfg(test)]
            Self::Fake(alive) => alive.load(std::sync::atomic::Ordering::SeqCst),
        }
    }

    pub fn port_ready(&mut self) -> Result<bool> {
        if !self.alive() {
            return Err(LocalError::Crash);
        }
        match self {
            Self::Native { child, port, .. } => listening_owner(*port, child.id()),
            #[cfg(test)]
            Self::Fake(_) => Ok(true),
        }
    }

    pub fn launch(exe: &Path, model: &Path, port: u16, threads: u16, gpu: bool) -> Result<Self> {
        let mut command = Command::new(exe);
        command
            .current_dir(exe.parent().ok_or(LocalError::MissingServer)?)
            .arg("--host")
            .arg("127.0.0.1")
            .arg("--port")
            .arg(port.to_string())
            .arg("--model")
            .arg(model)
            .arg("--threads")
            .arg(threads.max(1).to_string())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if !gpu {
            command.arg("--no-gpu");
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x00000004 | 0x08000000);
        }
        let mut tree = crate::platform::process::Tree::new().map_err(|_| LocalError::Launch)?;
        let mut child = command.spawn().map_err(|_| LocalError::Launch)?;
        if tree.attach(&child).is_err() {
            let _ = child.kill();
            let _ = child.wait();
            return Err(LocalError::Launch);
        }
        Ok(Self::Native { child, tree, port })
    }
}

#[derive(Default)]
pub struct RestartBudget(u8);
impl RestartBudget {
    pub fn crashed(&mut self) -> Result<()> {
        if self.0 >= 1 {
            return Err(LocalError::Crash);
        }
        self.0 += 1;
        Ok(())
    }
}
impl Drop for Process {
    fn drop(&mut self) {
        self.terminate();
    }
}

pub fn free_port() -> Result<u16> {
    TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .and_then(|s| s.local_addr())
        .map(|a| a.port())
        .map_err(|_| LocalError::Port)
}

#[cfg(windows)]
fn listening_owner(port: u16, pid: u32) -> Result<bool> {
    use windows::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER;
    use windows::Win32::NetworkManagement::IpHelper::{
        GetExtendedTcpTable, MIB_TCP_STATE_LISTEN, MIB_TCPROW_OWNER_PID, MIB_TCPTABLE_OWNER_PID,
        TCP_TABLE_OWNER_PID_LISTENER,
    };
    use windows::Win32::Networking::WinSock::AF_INET;

    let mut size = 0;
    let mut table: Vec<u32> = Vec::new();
    for _ in 0..4 {
        let buffer = (!table.is_empty()).then(|| table.as_mut_ptr().cast());
        // Storage is aligned for this table of DWORDs; size is the available byte count.
        let status =
            unsafe { GetExtendedTcpTable(buffer, &mut size, false, AF_INET.0.into(), TCP_TABLE_OWNER_PID_LISTENER, 0) };
        if status == ERROR_INSUFFICIENT_BUFFER.0 {
            table.resize((size as usize).div_ceil(size_of::<u32>()), 0);
            size = (table.len() * size_of::<u32>()) as u32;
            continue;
        }
        let Some(&count) = table.first() else { return Err(LocalError::Port) };
        let offset = std::mem::offset_of!(MIB_TCPTABLE_OWNER_PID, table);
        let capacity = table.len() * size_of::<u32>();
        if status != 0 || count as usize > capacity.saturating_sub(offset) / size_of::<MIB_TCPROW_OWNER_PID>() {
            return Err(LocalError::Port);
        }
        // The API returned `count` initialized rows, and the allocation bounds were checked.
        let rows = unsafe {
            std::slice::from_raw_parts(
                table.as_ptr().cast::<u8>().add(offset).cast::<MIB_TCPROW_OWNER_PID>(),
                count as usize,
            )
        };
        let mut owned = false;
        for row in rows {
            if row.dwState == MIB_TCP_STATE_LISTEN.0 as u32
                && u16::from_be(row.dwLocalPort as u16) == port
                && matches!(row.dwLocalAddr.to_ne_bytes(), [127, 0, 0, 1] | [0, 0, 0, 0])
            {
                if row.dwOwningPid != pid {
                    return Err(LocalError::PortOwner);
                }
                owned = true;
            }
        }
        return Ok(owned);
    }
    Err(LocalError::Port)
}

#[cfg(not(windows))]
fn listening_owner(_port: u16, _pid: u32) -> Result<bool> {
    Err(LocalError::PortOwner)
}

pub fn idle_expired(last_used: Instant, now: Instant, minutes: u16) -> bool {
    minutes != 0 && now.saturating_duration_since(last_used) >= Duration::from_secs(u64::from(minutes) * 60)
}

pub async fn readiness<F, Fut>(timeout: Duration, mut probe: F) -> Result<()>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<bool>>,
{
    let deadline = Instant::now() + timeout;
    loop {
        match tokio::time::timeout_at(deadline, probe()).await {
            Ok(Ok(true)) => return Ok(()),
            Ok(Ok(false)) => {}
            Ok(Err(error)) => return Err(error),
            Err(_) => return Err(LocalError::Readiness),
        }
        if Instant::now() >= deadline {
            return Err(LocalError::Readiness);
        }
        tokio::time::sleep_until((Instant::now() + Duration::from_millis(200)).min(deadline)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_crash_restart_is_allowed_until_the_session_is_reset() {
        let mut budget = RestartBudget::default();
        assert!(budget.crashed().is_ok());
        assert!(matches!(budget.crashed(), Err(LocalError::Crash)));
        assert!(matches!(budget.crashed(), Err(LocalError::Crash)));
        budget = RestartBudget::default();
        assert!(budget.crashed().is_ok());
    }
    #[test]
    fn port_is_ephemeral_and_idle_zero_never_stops() {
        assert_ne!(free_port().unwrap(), 0);
        let start = Instant::now();
        assert!(!idle_expired(start, start + Duration::from_secs(599), 10));
        assert!(idle_expired(start, start + Duration::from_secs(600), 10));
        assert!(!idle_expired(start, start + Duration::from_secs(999999), 0));
    }
    #[tokio::test(start_paused = true)]
    async fn readiness_waits_then_succeeds_or_times_out() {
        let mut calls = 0;
        readiness(Duration::from_secs(2), || {
            calls += 1;
            let ready = calls == 3;
            async move { Ok(ready) }
        })
        .await
        .unwrap();
        assert_eq!(calls, 3);
        assert!(matches!(readiness(Duration::from_secs(1), || async { Ok(false) }).await, Err(LocalError::Readiness)));
        assert!(matches!(
            readiness(Duration::from_secs(1), || async { Err(LocalError::Crash) }).await,
            Err(LocalError::Crash)
        ));
    }

    #[cfg(windows)]
    #[test]
    fn loopback_listener_must_belong_to_the_expected_process() {
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        assert!(listening_owner(port, std::process::id()).unwrap());
        assert!(matches!(listening_owner(port, 0), Err(LocalError::PortOwner)));
    }
}
