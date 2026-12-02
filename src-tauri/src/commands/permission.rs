use coven_core::PermissionDecision;
use crate::permission_bridge::PendingMap;
use tauri::State;

#[tauri::command]
pub async fn respond(
    pending: State<'_, PendingMap>,
    id: String,
    decision: String,
) -> Result<bool, String> {
    let dec = match decision.as_str() {
        "approved" | "allow" | "yes" => PermissionDecision::Approved,
        "denied" | "deny" | "no" => PermissionDecision::Denied,
        _ => return Err(format!("unknown decision: {decision}")),
    };
    Ok(crate::permission_bridge::respond(&pending, &id, dec).await)
}