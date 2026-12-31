use anyhow::Result;
use async_trait::async_trait;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerAction {
    ExitToDesktop,
    Sleep,
    Restart,
    Shutdown,
}

impl PowerAction {
    pub fn label(&self) -> &'static str {
        match self {
            PowerAction::ExitToDesktop => "Exit to Desktop",
            PowerAction::Sleep => "Sleep",
            PowerAction::Restart => "Restart System",
            PowerAction::Shutdown => "Shut Down System",
        }
    }

    pub fn requires_safety_guard(&self) -> bool {
        !matches!(self, PowerAction::ExitToDesktop)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PowerCapabilities {
    pub can_sleep: bool,
    pub can_restart: bool,
    pub can_shutdown: bool,
}

#[async_trait]
pub trait SystemPowerProvider: Send + Sync {
    async fn capabilities(&self) -> PowerCapabilities;
    async fn execute(&self, action: PowerAction) -> Result<()>;
}

#[derive(Debug, Clone, Default)]
pub struct PlatformPowerProvider;

#[cfg(target_os = "linux")]
#[async_trait]
impl SystemPowerProvider for PlatformPowerProvider {
    async fn capabilities(&self) -> PowerCapabilities {
        let Ok(conn) = zbus::Connection::system().await else {
            return PowerCapabilities::default();
        };
        let Ok(proxy) = zbus::Proxy::new(
            &conn,
            "org.freedesktop.login1",
            "/org/freedesktop/login1",
            "org.freedesktop.login1.Manager",
        )
        .await
        else {
            return PowerCapabilities::default();
        };

        let check = |method: &'static str| {
            let p = proxy.clone();
            async move {
                let res: zbus::Result<String> = p.call(method, &()).await;
                matches!(res.as_deref(), Ok("yes" | "challenge"))
            }
        };

        PowerCapabilities {
            can_sleep: check("CanSuspend").await,
            can_restart: check("CanReboot").await,
            can_shutdown: check("CanPowerOff").await,
        }
    }

    async fn execute(&self, action: PowerAction) -> Result<()> {
        if action == PowerAction::ExitToDesktop {
            return Ok(());
        }
        let conn = zbus::Connection::system().await?;
        let proxy = zbus::Proxy::new(
            &conn,
            "org.freedesktop.login1",
            "/org/freedesktop/login1",
            "org.freedesktop.login1.Manager",
        )
        .await?;

        match action {
            PowerAction::Sleep => {
                proxy.call::<_, _, ()>("Suspend", &(true,)).await?;
            }
            PowerAction::Restart => {
                proxy.call::<_, _, ()>("Reboot", &(true,)).await?;
            }
            PowerAction::Shutdown => {
                proxy.call::<_, _, ()>("PowerOff", &(true,)).await?;
            }
            PowerAction::ExitToDesktop => {}
        }
        Ok(())
    }
}

#[cfg(target_os = "windows")]
#[async_trait]
impl SystemPowerProvider for PlatformPowerProvider {
    async fn capabilities(&self) -> PowerCapabilities {
        PowerCapabilities {
            can_sleep: true,
            can_restart: true,
            can_shutdown: true,
        }
    }

    async fn execute(&self, action: PowerAction) -> Result<()> {
        if action == PowerAction::ExitToDesktop {
            return Ok(());
        }
        tokio::task::spawn_blocking(move || windows_power_action(action)).await?
    }
}

#[cfg(target_os = "windows")]
fn windows_power_action(action: PowerAction) -> Result<()> {
    use anyhow::Context;
    use windows::Win32::Foundation::{HANDLE, LUID};
    use windows::Win32::Security::{
        AdjustTokenPrivileges, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED, SE_SHUTDOWN_NAME,
        TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
    };
    use windows::Win32::System::Power::SetSuspendState;
    use windows::Win32::System::Shutdown::{
        EWX_POWEROFF, EWX_REBOOT, EWX_SHUTDOWN, ExitWindowsEx, SHTDN_REASON_MAJOR_APPLICATION,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut token,
        )
        .context("OpenProcessToken failed")?;

        let mut luid = LUID::default();
        LookupPrivilegeValueW(None, SE_SHUTDOWN_NAME, &mut luid)
            .context("LookupPrivilegeValueW failed")?;

        let mut tp = TOKEN_PRIVILEGES {
            PrivilegeCount: 1,
            ..Default::default()
        };
        tp.Privileges[0].Luid = luid;
        tp.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;

        AdjustTokenPrivileges(token, false, Some(&tp), 0, None, None)
            .context("AdjustTokenPrivileges failed")?;

        match action {
            PowerAction::Sleep => {
                if !SetSuspendState(false, false, false) {
                    anyhow::bail!("SetSuspendState failed");
                }
            }
            PowerAction::Restart => {
                ExitWindowsEx(EWX_REBOOT, SHTDN_REASON_MAJOR_APPLICATION)
                    .context("ExitWindowsEx(EWX_REBOOT) failed")?;
            }
            PowerAction::Shutdown => {
                ExitWindowsEx(EWX_SHUTDOWN | EWX_POWEROFF, SHTDN_REASON_MAJOR_APPLICATION)
                    .context("ExitWindowsEx(EWX_POWEROFF) failed")?;
            }
            PowerAction::ExitToDesktop => {}
        }
    }
    Ok(())
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
#[async_trait]
impl SystemPowerProvider for PlatformPowerProvider {
    async fn capabilities(&self) -> PowerCapabilities {
        PowerCapabilities::default()
    }

    async fn execute(&self, _action: PowerAction) -> Result<()> {
        Ok(())
    }
}
