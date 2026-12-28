use std::time::Duration;

use regex::Regex;
use scraper::{ElementRef, Html, Selector};
use tauri::{AppHandle, Emitter};

use crate::error::{AppError, AppResult};
use crate::steam_community::session::is_session_revoked;
use crate::steam_community::{badge_pages, cookie_header, steam_client, SteamCookies};

use super::{BadgeCard, BadgeScanResult, CraftableBadge, BADGE_SCAN_PROGRESS_EVENT};

/// Steam's level caps: a regular game badge goes to 5, a foil badge has a single level.
const REGULAR_MAX_LEVEL: u32 = 5;
const FOIL_MAX_LEVEL: u32 = 1;

/// Pause between reading one game's gamecards page and the next during a scan.
const SCAN_PAGE_DELAY: Duration = Duration::from_millis(1_500);

pub(super) fn max_level(foil: bool) -> u32 {
    if foil { FOIL_MAX_LEVEL } else { REGULAR_MAX_LEVEL }
}

pub(super) fn gamecards_url(steam_id: &str, app_id: u32, foil: bool) -> String {
    let border = if foil { "&border=1" } else { "" };
    format!("https://steamcommunity.com/profiles/{steam_id}/gamecards/{app_id}/?l=english{border}")
}

fn element_text(element: ElementRef) -> String {
    element
        .text()
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// A craftable badge as listed on a badge overview page, before its gamecards page is read.
#[derive(Debug, Clone, PartialEq)]
struct CraftCandidate {
    app_id: u32,
    foil: bool,
    app_name: String,
}

/// Every row on one badge overview page that carries Steam's "Craft" button.
fn parse_craft_candidates(html: &str) -> Vec<CraftCandidate> {
    let document = Html::parse_document(html);
    let row_selector = Selector::parse(".badge_row").unwrap();
    let craft_button_selector = Selector::parse("a.badge_craft_button").unwrap();
    let title_selector = Selector::parse(".badge_title").unwrap();
    let details_selector = Selector::parse(".badge_view_details").unwrap();
    let app_id_regex = Regex::new(r"/gamecards/(\d+)").unwrap();

    let mut candidates = Vec::new();
    for row in document.select(&row_selector) {
        let Some(href) = row
            .select(&craft_button_selector)
            .next()
            .and_then(|button| button.value().attr("href"))
        else {
            continue;
        };
        let Some(app_id) = app_id_regex
            .captures(href)
            .and_then(|captures| captures[1].parse::<u32>().ok())
        else {
            continue;
        };
        // The title cell also holds a "View details" label - drop it so only the game name remains.
        let app_name = row
            .select(&title_selector)
            .next()
            .map(|title| {
                let full = element_text(title);
                match title.select(&details_selector).next() {
                    Some(details) => full.replace(&element_text(details), "").trim().to_string(),
                    None => full,
                }
            })
            .unwrap_or_default();
        candidates.push(CraftCandidate {
            app_id,
            foil: href.contains("border=1"),
            app_name,
        });
    }
    candidates
}

/// What a gamecards page says about one badge.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct GamecardsDetail {
    pub(super) current_level: u32,
    pub(super) cards: Vec<BadgeCardOwned>,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct BadgeCardOwned {
    pub(super) name: String,
    pub(super) image: String,
    pub(super) quantity: u32,
}

impl GamecardsDetail {
    /// Complete sets owned - the fewest copies of any card in the set.
    pub(super) fn complete_sets(&self) -> u32 {
        self.cards
            .iter()
            .map(|card| card.quantity)
            .min()
            .unwrap_or(0)
    }

    pub(super) fn craftable_levels(&self, foil: bool) -> u32 {
        let remaining = max_level(foil).saturating_sub(self.current_level);
        self.complete_sets().min(remaining)
    }
}

/// Parses a gamecards page, or `None` if it isn't one (an error/throttle page served in its place -
/// every real one has a `.badge_card_set_cards` block). Treating that as "no cards owned" would turn
/// a transient Steam hiccup into a silent "set incomplete" skip.
fn parse_gamecards(html: &str) -> Option<GamecardsDetail> {
    let document = Html::parse_document(html);
    let set_selector = Selector::parse(".badge_card_set_cards").unwrap();
    let card_selector = Selector::parse(".badge_card_set_card").unwrap();
    let qty_selector = Selector::parse(".badge_card_set_text_qty").unwrap();
    let title_selector = Selector::parse(".badge_card_set_title").unwrap();
    let image_selector = Selector::parse("img.gamecard").unwrap();
    let level_selector = Selector::parse(".badge_current .badge_info_description").unwrap();
    let qty_regex = Regex::new(r"\((\d+)\)").unwrap();
    let level_regex = Regex::new(r"Level (\d+)").unwrap();

    let set = document.select(&set_selector).next()?;

    let cards = set
        .select(&card_selector)
        .map(|card| {
            let qty_element = card.select(&qty_selector).next();
            let quantity = qty_element
                .and_then(|qty| {
                    qty_regex
                        .captures(&element_text(qty))
                        .and_then(|captures| captures[1].parse::<u32>().ok())
                })
                .unwrap_or(0);
            // The title cell holds both the "(2)" quantity and the card name.
            let name = card
                .select(&title_selector)
                .next()
                .map(|title| {
                    let full = element_text(title);
                    match qty_element {
                        Some(qty) => full.replace(&element_text(qty), "").trim().to_string(),
                        None => full,
                    }
                })
                .unwrap_or_default();
            let image = card
                .select(&image_selector)
                .next()
                .and_then(|img| img.value().attr("src"))
                .unwrap_or_default()
                .to_string();
            BadgeCardOwned { name, image, quantity }
        })
        .collect::<Vec<_>>();

    // No badge yet has no "Level N" line at all.
    let current_level = document
        .select(&level_selector)
        .next()
        .and_then(|description| {
            level_regex
                .captures(&element_text(description))
                .and_then(|captures| captures[1].parse::<u32>().ok())
        })
        .unwrap_or(0);

    Some(GamecardsDetail { current_level, cards })
}

/// Fetches and parses one gamecards page. A session that died mid-run surfaces as
/// `SteamCommunitySessionExpired` (permanent - the caller stops); anything else is a per-game
/// `BadgeScanFailed` the caller can skip past.
pub(super) async fn fetch_gamecards(
    client: &reqwest::Client,
    steam_id: &str,
    cookie_value: &str,
    app_id: u32,
    foil: bool,
) -> AppResult<GamecardsDetail> {
    let response = client
        .get(gamecards_url(steam_id, app_id, foil))
        .header("Cookie", cookie_value)
        .send()
        .await
        .map_err(|e| AppError::BadgeScanFailed(e.to_string()))?;
    if is_session_revoked(&response) {
        return Err(AppError::SteamCommunitySessionExpired(steam_id.to_string()));
    }
    let status = response.status();
    if !status.is_success() {
        return Err(AppError::BadgeScanFailed(format!("HTTP {status}")));
    }
    let html = response
        .text()
        .await
        .map_err(|e| AppError::BadgeScanFailed(e.to_string()))?;
    parse_gamecards(&html)
        .ok_or_else(|| AppError::BadgeScanFailed("not a gamecards page".to_string()))
}

pub(super) fn emit_progress(
    app_handle: &AppHandle,
    event: &str,
    steam_id: &str,
    done: usize,
    total: usize,
) {
    let _ = app_handle.emit(
        event,
        serde_json::json!({ "steamId": steam_id, "done": done, "total": total }),
    );
}

/// Every badge the account can craft right now, with its cards and craftable level count.
pub async fn scan_craftable_badges(
    app_handle: &AppHandle,
    steam_id: &str,
    cookies: &SteamCookies,
) -> AppResult<BadgeScanResult> {
    let pages = badge_pages::fetch_overview_pages(
        steam_id,
        cookies,
        "badge crafting",
        AppError::BadgeScanFailed,
    )
    .await?;
    let candidates: Vec<CraftCandidate> = pages
        .iter()
        .flat_map(|html| parse_craft_candidates(html))
        .collect();
    tracing::info!(
        steam_id,
        candidates = candidates.len(),
        "badge crafting: found badges marked craftable"
    );

    let client = steam_client().map_err(|e| AppError::BadgeScanFailed(e.to_string()))?;
    let cookie_value = cookie_header(steam_id, cookies);
    let total = candidates.len();
    let mut badges = Vec::with_capacity(total);
    let mut failed_app_ids = Vec::new();

    emit_progress(app_handle, BADGE_SCAN_PROGRESS_EVENT, steam_id, 0, total);
    for (index, candidate) in candidates.into_iter().enumerate() {
        if index > 0 {
            tokio::time::sleep(SCAN_PAGE_DELAY).await;
        }
        match fetch_gamecards(
            &client,
            steam_id,
            &cookie_value,
            candidate.app_id,
            candidate.foil,
        )
        .await
        {
            Ok(detail) => {
                let craftable_levels = detail.craftable_levels(candidate.foil);
                if craftable_levels == 0 {
                    // Steam showed a Craft button but the counts say otherwise (e.g. cards moved
                    // between the two reads) - nothing to offer.
                    tracing::warn!(
                        steam_id,
                        app_id = candidate.app_id,
                        foil = candidate.foil,
                        "badge crafting: badge marked craftable but no complete set found"
                    );
                } else {
                    badges.push(CraftableBadge {
                        app_id: candidate.app_id,
                        app_name: candidate.app_name,
                        foil: candidate.foil,
                        current_level: detail.current_level,
                        max_level: max_level(candidate.foil),
                        craftable_levels,
                        cards: detail
                            .cards
                            .into_iter()
                            .map(|card| BadgeCard {
                                name: card.name,
                                image: card.image,
                                quantity: card.quantity,
                            })
                            .collect(),
                    });
                }
            }
            Err(error @ AppError::SteamCommunitySessionExpired(_)) => return Err(error),
            Err(error) => {
                tracing::warn!(
                    steam_id,
                    app_id = candidate.app_id,
                    foil = candidate.foil,
                    error = %error,
                    "badge crafting: failed to read gamecards page, skipping"
                );
                failed_app_ids.push(candidate.app_id);
            }
        }
        emit_progress(
            app_handle,
            BADGE_SCAN_PROGRESS_EVENT,
            steam_id,
            index + 1,
            total,
        );
    }

    tracing::info!(
        steam_id,
        craftable = badges.len(),
        failed = failed_app_ids.len(),
        "badge crafting: scan finished"
    );
    Ok(BadgeScanResult { badges, failed_app_ids })
}

#[cfg(test)]
mod tests {
    use super::*;

    // Trimmed from a real badge overview page (2026-11-30). The craft button markup is taken from
    // ASFEnhance's parser and Steam's own badge page, since no craftable badge was available to
    // capture live.
    const OVERVIEW_ROWS: &str = r#"
        <div class="badges_sheet">
          <div class="badge_row is_link">
            <a class="badge_row_overlay" href="https://steamcommunity.com/id/x/gamecards/494120/"></a>
            <div class="badge_title"> RX squad &nbsp;<span class="badge_view_details">View details</span></div>
            <div class="badge_progress_info"> 3 of 5 cards collected for next level </div>
          </div>
          <div class="badge_row is_link">
            <div class="badge_title"> Some Game <span class="badge_view_details">View details</span></div>
            <a class="badge_craft_button" href="https://steamcommunity.com/id/x/gamecards/1018850/">Ready</a>
          </div>
          <div class="badge_row is_link">
            <div class="badge_title"> Some Game <span class="badge_view_details">View details</span></div>
            <a class="badge_craft_button" href="https://steamcommunity.com/id/x/gamecards/1018850/?border=1">Ready</a>
          </div>
        </div>"#;

    fn gamecards_page(level_line: &str, quantities: &[Option<u32>]) -> String {
        let cards: String = quantities
            .iter()
            .enumerate()
            .map(|(i, qty)| {
                let (class, qty_html) = match qty {
                    Some(n) => ("owned", format!(r#"<div class="badge_card_set_text_qty">({n})</div>"#)),
                    None => ("unowned", String::new()),
                };
                format!(
                    r#"<div class="badge_card_set_card {class}">
                         <div class="game_card_ctn"><img class="gamecard" src="https://img/{i}.png"></div>
                         <div class="badge_card_set_text badge_card_set_title ellipsis">{qty_html} Card {i} <div></div></div>
                         <div class="badge_card_set_text ellipsis"> {n} of 5, Series 1 </div>
                       </div>"#,
                    n = i + 1
                )
            })
            .collect();
        format!(
            r#"<div class="badge_current"><div class="badge_info"><div class="badge_info_description">
                 <div class="badge_info_title">Medal</div>{level_line}</div></div></div>
               <div class="badge_card_set_cards">{cards}</div>"#
        )
    }

    #[test]
    fn overview_finds_only_rows_with_a_craft_button() {
        let candidates = parse_craft_candidates(OVERVIEW_ROWS);
        assert_eq!(
            candidates,
            vec![
                CraftCandidate {
                    app_id: 1018850,
                    foil: false,
                    app_name: "Some Game".to_string()
                },
                CraftCandidate {
                    app_id: 1018850,
                    foil: true,
                    app_name: "Some Game".to_string()
                },
            ]
        );
    }

    #[test]
    fn gamecards_reads_quantities_names_and_level() {
        let html = gamecards_page(
            "<div> Level 1, 100 XP </div>",
            &[Some(2), Some(3), Some(2), Some(4), Some(2)],
        );
        let detail = parse_gamecards(&html).expect("gamecards page");
        assert_eq!(detail.current_level, 1);
        assert_eq!(detail.cards.len(), 5);
        assert_eq!(detail.cards[1].name, "Card 1");
        assert_eq!(detail.cards[1].quantity, 3);
        assert_eq!(detail.cards[0].image, "https://img/0.png");
        assert_eq!(detail.complete_sets(), 2);
        assert_eq!(detail.craftable_levels(false), 2);
    }

    #[test]
    fn craftable_levels_cap_at_the_max_level() {
        let html = gamecards_page("<div> Level 4, 400 XP </div>", &[Some(3), Some(3), Some(3)]);
        let detail = parse_gamecards(&html).unwrap();
        assert_eq!(detail.craftable_levels(false), 1);
        // A foil badge has one level only.
        let html = gamecards_page("", &[Some(3), Some(3), Some(3)]);
        let detail = parse_gamecards(&html).unwrap();
        assert_eq!(detail.current_level, 0);
        assert_eq!(detail.craftable_levels(true), 1);
    }

    #[test]
    fn an_unowned_card_means_no_complete_set() {
        let html = gamecards_page("", &[Some(1), None, Some(2)]);
        let detail = parse_gamecards(&html).unwrap();
        assert_eq!(detail.cards[1].quantity, 0);
        assert_eq!(detail.craftable_levels(false), 0);
    }

    #[test]
    fn an_error_page_is_not_a_gamecards_page() {
        assert!(parse_gamecards(
            "<html><body><h3>An error was encountered while processing your request:</h3></body></html>"
        )
        .is_none());
    }
}
