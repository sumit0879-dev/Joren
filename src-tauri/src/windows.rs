use std::process::Command;
use tauri::command;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;
#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

#[command]
pub async fn arrange_windows_cmd(action: String) -> Result<String, String> {
    let script = match action.as_str() {
        "minimize_all" => {
            // PowerShell command to minimize all windows
            "(New-Object -ComObject Shell.Application).MinimizeAll()"
        }
        "restore_all" => "(New-Object -ComObject Shell.Application).UndoMinimizeAll()",
        _ => return Err("Unknown window action".to_string()),
    };

    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-Command", script]);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let output = cmd
        .output()
        .map_err(|e| format!("Failed to execute powershell: {}", e))?;

    if output.status.success() {
        Ok(format!("Successfully executed window action: {}", action))
    } else {
        Err(String::from_utf8_lossy(&output.stderr).to_string())
    }
}
