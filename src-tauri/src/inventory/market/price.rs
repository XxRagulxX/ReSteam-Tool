use std::time::Duration;

use serde_json::Value;

use crate::error::{AppError, AppResult};
use crate::steam_community::steam_client;

use super::{currency_multiplier, format_price, OrderGraphEntry, PriceData};

const MAX_PRICE_RETRIES: u32 = 3;

fn parse_order_graph(entries: &[Value], currency_code: u32) -> Vec<OrderGraphEntry> {
    let multiplier = currency_multiplier(currency_code);
    entries
        .chunks(2)
        .filter(|c| c.len() == 2)
        .filter_map(|c| {
            let price = c[0].as_f64()? / multiplier;
            let qty = c[1].as_u64().unwrap_or(0);
            let label = format!("{} orders at {}", qty, format_price(price, currency_code));
            Some((price, qty, label))
        })
        .collect()
}

/// The current market price/order-book snapshot for one item, by its `market_hash_name` - `main`'s
/// `get_card_price`. No session/cookies needed: Steam's market orderbook endpoint is anonymous, and
/// works for any marketable item (not trading cards specifically).
pub async fn get_item_price(
    market_hash_name: &str,
    currency: Option<String>,
) -> AppResult<PriceData> {
    let client = steam_client().map_err(|e| AppError::MarketPriceFetchFailed(e.to_string()))?;

    let qp = serde_json::to_string(&serde_json::json!([753, market_hash_name]))
        .map_err(|e| AppError::MarketPriceFetchFailed(e.to_string()))?;
    let orderbook_url = format!(
        "https://steamcommunity.com/market/orderbook?q=Load&qp={}&currency={}",
        urlencoding::encode(&qp),
        currency.as_deref().unwrap_or("1")
    );
    let referer = format!(
        "https://steamcommunity.com/market/listings/753/{}",
        urlencoding::encode(market_hash_name)
    );

    let mut retry_count: u32 = 0;
    let json: Value = loop {
        let response = client
            .get(&orderbook_url)
            .header("Referer", &referer)
            .send()
            .await
            .map_err(|e| AppError::MarketPriceFetchFailed(e.to_string()))?;

        let status = response.status();
        // Treat a 5xx (502/503/504 from Steam's edge under momentary load, seen clustering in
        // #2087's log) the same as a 429 - retry with backoff instead of failing the item outright.
        // Without this, one transient blip fails immediately with zero delay, and the frontend's
        // bulk-sell loop moves on to the next item right away with no backoff of its own, which can
        // cascade into a burst of further failures against an already-struggling endpoint.
        if status.as_u16() == 429 || status.is_server_error() {
            if retry_count >= MAX_PRICE_RETRIES {
                if status.as_u16() == 429 {
                    tracing::warn!(
                        market_hash_name,
                        "market: price fetch rate limited after retries"
                    );
                    return Err(AppError::MarketPriceRateLimited);
                }
                tracing::warn!(market_hash_name, %status, "market: price fetch failed after retries");
                return Err(AppError::MarketPriceFetchFailed(format!("HTTP {status}")));
            }
            let delay_ms = 5_000u64 * (1u64 << retry_count);
            retry_count += 1;
            tokio::time::sleep(Duration::from_millis(delay_ms)).await;
            continue;
        }
        if !response.status().is_success() {
            tracing::warn!(
                market_hash_name,
                status = %response.status(),
                "market: price fetch failed"
            );
            return Err(AppError::MarketPriceFetchFailed(format!(
                "HTTP {}",
                response.status()
            )));
        }
        break response
            .json::<Value>()
            .await
            .map_err(|e| AppError::MarketPriceFetchFailed(e.to_string()))?;
    };

    let data = &json["data"]["data"];
    let e_currency = data["eCurrency"].as_u64().unwrap_or(1) as u32;

    let sell_order_graph = data["rgCompactSellOrders"]
        .as_array()
        .map(|arr| parse_order_graph(arr, e_currency))
        .unwrap_or_default();
    let buy_order_graph = data["rgCompactBuyOrders"]
        .as_array()
        .map(|arr| parse_order_graph(arr, e_currency))
        .unwrap_or_default();

    let multiplier = currency_multiplier(e_currency);
    let highest_buy_order = data["amtMaxBuyOrder"].as_f64().map(|p| p / multiplier);
    let lowest_sell_order = data["amtMinSellOrder"].as_f64().map(|p| p / multiplier);
    let c_buy = data["cBuyOrders"].as_u64().unwrap_or(0);
    let c_sell = data["cSellOrders"].as_u64().unwrap_or(0);

    tracing::info!(market_hash_name, "market: fetched item price");

    Ok(PriceData {
        sell_order_graph,
        buy_order_graph,
        highest_buy_order,
        lowest_sell_order,
        buy_order_summary: format!("{c_buy} buy orders"),
        sell_order_summary: format!("{c_sell} sell orders"),
    })
}
