//! Badge crafting: finding which game badges are ready to craft and crafting them.
//!
//! Everything here goes through the same Steam Community web session as the rest of `inventory`
//! (cookies from `steam_community::session::resolve`), so it works identically in both sign-in
//! modes - Steam itself does the crafting, the same request its own "Craft Badge" button sends.
//!
//! - **Scan** ([`scan_craftable_badges`]): the badge overview pages mark every craftable badge with
//!   a "Craft" button (`a.badge_craft_button`, `?border=1` on its href for foil). Those rows say a
//!   full set exists but not how many - so each candidate's `/gamecards/{appid}/` page is read for
//!   the per-card copy counts ("(2)" next to each owned card) and the current level. Craftable
//!   levels = the fewest copies of any card in the set, capped by the levels left to the maximum.
//! - **Craft** ([`craft_badges`]): one game at a time, paced, each re-checked against a fresh
//!   gamecards read immediately before crafting (so a card sold since the scan turns into a
//!   "set incomplete" skip, not a failed request, and re-running a finished batch does nothing).
//!   A craft counts only when Steam's reply says so (`success == 1` with a `Badge` object - the
//!   same check Steam's own `badges.js` / ASFEnhance use). Rate limits and server errors are
//!   retried with a growing wait; a run that stays rate-limited stops and reports the rest as
//!   skipped instead of hammering Steam.
//!
//! The free/Pro split ("craft one" free, "craft all" Gamer) is frontend-only like every other gate
//! in this app - a single craft is just this same command with one entry.

mod craft;
pub mod scan;

pub use craft::{cancel_craft, craft_badges};
pub use scan::scan_craftable_badges;

use serde::{Deserialize, Serialize};

pub const BADGE_SCAN_PROGRESS_EVENT: &str = "badge-scan-progress";
pub const BADGE_CRAFT_PROGRESS_EVENT: &str = "badge-craft-progress";

/// One card in a badge's set, as shown on its gamecards page.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BadgeCard {
    pub name: String,
    pub image: String,
    /// Copies of this card in the inventory - 0 if not owned.
    pub quantity: u32,
}

/// A badge the account can craft right now.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CraftableBadge {
    pub app_id: u32,
    pub app_name: String,
    pub foil: bool,
    pub current_level: u32,
    pub max_level: u32,
    /// How many levels the owned cards cover, already capped at `max_level - current_level`.
    pub craftable_levels: u32,
    pub cards: Vec<BadgeCard>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BadgeScanResult {
    pub badges: Vec<CraftableBadge>,
    /// Games Steam marked craftable whose gamecards page couldn't be read - left out of `badges`
    /// rather than failing the whole scan.
    pub failed_app_ids: Vec<u32>,
}

/// One entry of a craft run: craft up to `levels` levels of this game's badge.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BadgeCraftRequest {
    pub app_id: u32,
    pub foil: bool,
    pub levels: u32,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum BadgeCraftSkipReason {
    /// The re-check right before crafting found the set no longer complete (cards sold, traded or
    /// already crafted since the scan), or the badge already at its maximum level.
    NothingToCraft,
    /// Steam kept rate-limiting an earlier craft in this run, so the run stopped.
    RateLimited,
    /// The user cancelled the run before this game was reached.
    Cancelled,
}

#[derive(Debug, Clone, Serialize)]
#[serde(
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    tag = "status"
)]
pub enum BadgeCraftOutcome {
    Crafted { levels: u32, new_level: u32 },
    Skipped { reason: BadgeCraftSkipReason },
    Failed { message: String },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BadgeCraftResult {
    pub app_id: u32,
    pub foil: bool,
    pub outcome: BadgeCraftOutcome,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BadgeCraftSummary {
    pub results: Vec<BadgeCraftResult>,
}
