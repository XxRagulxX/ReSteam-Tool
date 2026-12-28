//! Market actions - price lookup, listing, and removing listings. Ported from `main`'s
//! `get_card_price`/`list_trading_cards`/`remove_market_listings`, same URLs/fee math/parsing,
//! typed onto this module's result structs instead of `main`'s ad hoc `serde_json::Value`. Applies
//! to any marketable item, not trading cards specifically - see `mod.rs`'s doc comment. Unlike
//! [`super::scraper`] (inventory fetch), [`get_item_price`] needs no Steam Community session at all
//! - Steam's market orderbook endpoint is anonymous - so it's the one function here that takes
//! neither `account` nor `manual_cookies`.

mod listing;
mod price;

// Re-export inventory types so sub-modules can reach them via `super::`.
pub(super) use super::{
    ListItemsResult, ListingResult, OrderGraphEntry, PriceData, RemoveListingsResult, RemovedListing,
};

pub use listing::{list_items, remove_market_listings};
pub use price::get_item_price;

/// Returns true for Steam currency codes that have no sub-units (0 decimal places). For these
/// currencies row[0] from the histogram is already in the smallest unit (e.g. JPY 3 = 3, KRW 100 =
/// 100) so no x100 conversion is needed. IDR is intentionally excluded: despite being used
/// colloquially without decimals, Steam stores it in hundredths like USD/EUR.
pub(super) fn is_zero_decimal_currency(code: u32) -> bool {
    matches!(
        code,
        8   // JPY - Japanese Yen
        | 15  // VND - Vietnamese Dong
        | 16  // KRW - South Korean Won
        | 25 // CLP - Chilean Peso
    )
}

/// Formats a price with the correct number of decimal places for its currency.
pub(super) fn format_price(price: f64, currency_code: u32) -> String {
    if is_zero_decimal_currency(currency_code) {
        format!("{price:.0}")
    } else {
        format!("{price:.2}")
    }
}

pub(super) fn currency_multiplier(currency_code: u32) -> f64 {
    if is_zero_decimal_currency(currency_code) { 1.0 } else { 100.0 }
}
