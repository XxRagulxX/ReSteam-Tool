use std::collections::HashSet;

use tauri::{AppHandle, Emitter};

use crate::error::AppResult;
use crate::max_playtime;

use super::super::{cache, settings, AutoIdleEntry};
use super::AUTO_IDLE_LIST_CHANGED_EVENT;

/// Removes a game `max_playtime::enforcement` just stopped for reaching its max playtime from the
/// account's queue, so no later start or rotation idles it again. Best-effort: a failure is logged
/// and the game is caught again by [`drop_over_cap_games`] on the next start or rotation.
pub async fn remove_after_max_playtime(app_handle: &AppHandle, steam_id: &str, app_id: u32) {
    match cache::remove(app_handle, steam_id, app_id).await {
        Ok(_) => {
            tracing::info!(
                steam_id,
                app_id,
                "auto-idle: removed game from the queue (max playtime reached)"
            );
            emit_list_changed(app_handle, steam_id);
        }
        Err(e) => {
            tracing::warn!(
                steam_id,
                app_id,
                error = %e.code(),
                "auto-idle: failed to remove game that reached its max playtime from the queue"
            );
        }
    }
}

/// Reads the queue and removes every enabled game already at or over its max playtime - see this
/// module's doc comment. Playtime comes from the owned-games cache (a read failure counts as "no
/// known playtime", so it never blocks a start); it can lag behind, which is why
/// `max_playtime::enforcement` also checks games while they idle.
pub(super) async fn drop_over_cap_games(
    app_handle: &AppHandle,
    steam_id: &str,
) -> AppResult<Vec<AutoIdleEntry>> {
    let entries = cache::read(app_handle, steam_id).await?;
    let caps = max_playtime::settings::snapshot(app_handle, steam_id).await?;
    let playtime = super::owned_playtime(app_handle, steam_id);
    let over_cap: HashSet<u32> = entries
        .iter()
        .filter(|entry| {
            entry.enabled
                && caps.is_over_cap(
                    entry.app_id,
                    playtime.get(&entry.app_id).copied().unwrap_or(0),
                )
        })
        .map(|entry| entry.app_id)
        .collect();
    if over_cap.is_empty() {
        return Ok(entries);
    }

    let remaining = cache::remove_many(app_handle, steam_id, &over_cap).await?;
    tracing::info!(
        steam_id,
        removed = over_cap.len(),
        app_ids = ?over_cap,
        "auto-idle: removed games from the queue (max playtime reached)"
    );
    emit_list_changed(app_handle, steam_id);
    Ok(remaining)
}

fn emit_list_changed(app_handle: &AppHandle, steam_id: &str) {
    if let Err(e) = app_handle.emit(
        AUTO_IDLE_LIST_CHANGED_EVENT,
        serde_json::json!({ "steamId": steam_id }),
    ) {
        tracing::warn!(steam_id, error = %e, "auto-idle: failed to emit list-changed event");
    }
}
