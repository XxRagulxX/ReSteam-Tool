use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex as StdMutex};
use std::time::Duration;

use tauri::AppHandle;

use crate::error::{AppError, AppResult};
use crate::steam_community::session::is_session_revoked;
use crate::steam_community::{cookie_header, steam_client, SteamCookies};

use super::scan::{emit_progress, fetch_gamecards, gamecards_url};
use super::{
    BadgeCraftOutcome, BadgeCraftRequest, BadgeCraftResult, BadgeCraftSkipReason, BadgeCraftSummary,
    BADGE_CRAFT_PROGRESS_EVENT,
};

/// Pause between one game's craft and the next game's re-check.
const CRAFT_DELAY: Duration = Duration::from_secs(3);
/// Retries for a rate-limited (429) or server-error (5xx) response, waiting 5s, 10s, 20s.
const MAX_RETRIES: u32 = 3;
const RETRY_BASE_DELAY_MS: u64 = 5_000;

/// Running craft runs, keyed by SteamID64 - lets [`cancel_craft`] reach a run in progress and stops
/// a second run for the same account starting while one is going (two runs racing over the same
/// cards would each see the set as complete).
static ACTIVE_RUNS: LazyLock<StdMutex<HashMap<String, Arc<AtomicBool>>>> =
    LazyLock::new(|| StdMutex::new(HashMap::new()));

/// Removes the account's entry from [`ACTIVE_RUNS`] when the run ends, however it ends.
struct ActiveRunGuard {
    steam_id: String,
}

impl Drop for ActiveRunGuard {
    fn drop(&mut self) {
        if let Ok(mut runs) = ACTIVE_RUNS.lock() {
            runs.remove(&self.steam_id);
        }
    }
}

/// What one craft request came back with.
enum CraftAttempt {
    Crafted,
    RateLimited,
    Rejected(String),
}

/// Sends one craft request, retrying a rate limit or server error with a growing wait.
async fn send_craft(
    client: &reqwest::Client,
    steam_id: &str,
    cookies: &SteamCookies,
    request: &BadgeCraftRequest,
    levels: u32,
) -> AppResult<CraftAttempt> {
    let cookie_value = cookie_header(steam_id, cookies);
    let url = format!("https://steamcommunity.com/profiles/{steam_id}/ajaxcraftbadge/");
    let form = [
        ("appid", request.app_id.to_string()),
        ("series", "1".to_string()),
        (
            "border_color",
            if request.foil { "1" } else { "0" }.to_string(),
        ),
        ("levels", levels.to_string()),
        ("sessionid", cookies.sid.clone()),
    ];

    let mut retry = 0;
    loop {
        let result = client
            .post(&url)
            .header("Cookie", &cookie_value)
            .header("Origin", "https://steamcommunity.com")
            .header(
                "Referer",
                gamecards_url(steam_id, request.app_id, request.foil),
            )
            .form(&form)
            .send()
            .await;

        let retryable = match &result {
            Err(_) => true,
            Ok(response) => {
                response.status().as_u16() == 429 || response.status().is_server_error()
            }
        };
        if retryable {
            if retry >= MAX_RETRIES {
                return Ok(match result {
                    Ok(response) if response.status().as_u16() == 429 => CraftAttempt::RateLimited,
                    Ok(response) => CraftAttempt::Rejected(format!("HTTP {}", response.status())),
                    Err(e) => CraftAttempt::Rejected(e.to_string()),
                });
            }
            let wait = Duration::from_millis(RETRY_BASE_DELAY_MS * (1 << retry));
            tracing::warn!(
                steam_id,
                app_id = request.app_id,
                retry = retry + 1,
                wait_secs = wait.as_secs(),
                "badge crafting: craft request rate limited or failed, retrying"
            );
            retry += 1;
            tokio::time::sleep(wait).await;
            continue;
        }

        let response = result.expect("non-retryable result is always Ok");
        if is_session_revoked(&response) {
            return Err(AppError::SteamCommunitySessionExpired(steam_id.to_string()));
        }
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        let json: serde_json::Value = serde_json::from_str(&body).unwrap_or(serde_json::Value::Null);
        // Steam's own badges.js treats a reply carrying a `Badge` object as crafted; the `success`
        // EResult (1 = OK) is what ASFEnhance checks. Require both.
        let success = json["success"].as_i64();
        if success == Some(1) && json.get("Badge").is_some_and(|badge| !badge.is_null()) {
            return Ok(CraftAttempt::Crafted);
        }
        return Ok(CraftAttempt::Rejected(match success {
            Some(code) => format!("Steam returned result {code}"),
            None => format!("unexpected response (HTTP {status})"),
        }));
    }
}

/// Crafts each requested badge in turn. Per-game problems become that game's result and the run
/// continues; only a dead session (or a second run for the same account) fails the whole call.
pub async fn craft_badges(
    app_handle: &AppHandle,
    steam_id: &str,
    cookies: &SteamCookies,
    requests: Vec<BadgeCraftRequest>,
) -> AppResult<BadgeCraftSummary> {
    let cancel_flag = Arc::new(AtomicBool::new(false));
    {
        let mut runs = ACTIVE_RUNS
            .lock()
            .map_err(|_| AppError::BadgeCraftRunning)?;
        if runs.contains_key(steam_id) {
            return Err(AppError::BadgeCraftRunning);
        }
        runs.insert(steam_id.to_string(), cancel_flag.clone());
    }
    let _guard = ActiveRunGuard { steam_id: steam_id.to_string() };

    let client = steam_client().map_err(|e| AppError::BadgeScanFailed(e.to_string()))?;
    let cookie_value = cookie_header(steam_id, cookies);
    let total = requests.len();
    let mut results = Vec::with_capacity(total);
    let mut stop_reason: Option<BadgeCraftSkipReason> = None;

    tracing::info!(steam_id, total, "badge crafting: run started");
    emit_progress(app_handle, BADGE_CRAFT_PROGRESS_EVENT, steam_id, 0, total);

    for (index, request) in requests.into_iter().enumerate() {
        if stop_reason.is_none() && cancel_flag.load(Ordering::Relaxed) {
            stop_reason = Some(BadgeCraftSkipReason::Cancelled);
        }
        if let Some(reason) = stop_reason {
            results.push(BadgeCraftResult {
                app_id: request.app_id,
                foil: request.foil,
                outcome: BadgeCraftOutcome::Skipped { reason },
            });
            emit_progress(
                app_handle,
                BADGE_CRAFT_PROGRESS_EVENT,
                steam_id,
                index + 1,
                total,
            );
            continue;
        }
        if index > 0 {
            tokio::time::sleep(CRAFT_DELAY).await;
        }

        let outcome = match fetch_gamecards(
            &client,
            steam_id,
            &cookie_value,
            request.app_id,
            request.foil,
        )
        .await
        {
            Err(error @ AppError::SteamCommunitySessionExpired(_)) => return Err(error),
            Err(error) => {
                tracing::warn!(
                    steam_id,
                    app_id = request.app_id,
                    error = %error,
                    "badge crafting: re-check before crafting failed"
                );
                BadgeCraftOutcome::Failed { message: error.to_string() }
            }
            Ok(detail) => {
                let levels = request.levels.min(detail.craftable_levels(request.foil));
                if levels == 0 {
                    tracing::info!(
                        steam_id,
                        app_id = request.app_id,
                        foil = request.foil,
                        "badge crafting: nothing to craft any more, skipping"
                    );
                    BadgeCraftOutcome::Skipped { reason: BadgeCraftSkipReason::NothingToCraft }
                } else {
                    match send_craft(&client, steam_id, cookies, &request, levels).await? {
                        CraftAttempt::Crafted => {
                            let new_level = detail.current_level + levels;
                            tracing::info!(
                                steam_id,
                                app_id = request.app_id,
                                foil = request.foil,
                                levels,
                                new_level,
                                "badge crafting: crafted badge"
                            );
                            BadgeCraftOutcome::Crafted { levels, new_level }
                        }
                        CraftAttempt::RateLimited => {
                            tracing::warn!(
                                steam_id,
                                app_id = request.app_id,
                                "badge crafting: still rate limited after retries, stopping run"
                            );
                            stop_reason = Some(BadgeCraftSkipReason::RateLimited);
                            BadgeCraftOutcome::Skipped {
                                reason: BadgeCraftSkipReason::RateLimited,
                            }
                        }
                        CraftAttempt::Rejected(message) => {
                            tracing::warn!(
                                steam_id,
                                app_id = request.app_id,
                                foil = request.foil,
                                %message,
                                "badge crafting: craft failed"
                            );
                            BadgeCraftOutcome::Failed { message }
                        }
                    }
                }
            }
        };

        results.push(BadgeCraftResult {
            app_id: request.app_id,
            foil: request.foil,
            outcome,
        });
        emit_progress(
            app_handle,
            BADGE_CRAFT_PROGRESS_EVENT,
            steam_id,
            index + 1,
            total,
        );
    }

    let crafted = results
        .iter()
        .filter(|result| matches!(result.outcome, BadgeCraftOutcome::Crafted { .. }))
        .count();
    tracing::info!(
        steam_id,
        total,
        crafted,
        cancelled = matches!(stop_reason, Some(BadgeCraftSkipReason::Cancelled)),
        "badge crafting: run finished"
    );
    Ok(BadgeCraftSummary { results })
}

/// Asks the account's running craft run to stop before its next game. A no-op if none is running.
pub fn cancel_craft(steam_id: &str) {
    if let Ok(runs) = ACTIVE_RUNS.lock() {
        if let Some(flag) = runs.get(steam_id) {
            flag.store(true, Ordering::Relaxed);
            tracing::info!(steam_id, "badge crafting: cancel requested");
        }
    }
}
