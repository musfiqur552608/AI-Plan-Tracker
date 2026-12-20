//! DeepSeek: the documented balance endpoint, with a key kept in Windows Credential Manager.

use crate::model::{Balance, FetchError, Reading};
use reqwest::StatusCode;
use serde::Deserialize;
use std::time::Duration;

const URL: &str = "https://api.deepseek.com/user/balance";

#[derive(Deserialize)]
struct Response {
    balance_infos: Vec<Info>,
}

#[derive(Deserialize)]
struct Info {
    currency: String,
    total_balance: String,
}

fn entry() -> Result<keyring::v1::Entry, FetchError> {
    keyring::v1::Entry::new("plan-tracker", "deepseek-api-key").map_err(store_error)
}

fn store_error(_: impl std::fmt::Debug) -> FetchError {
    FetchError::Unexpected("Windows Credential Manager কাজ করছে না".into())
}

pub fn save_key(key: &str) -> Result<(), FetchError> {
    entry()?.set_password(key).map_err(store_error)
}

pub fn forget_key() -> Result<(), FetchError> {
    entry()?.delete_credential().map_err(store_error)
}

pub fn has_key() -> bool {
    entry().is_ok_and(|e| e.get_password().is_ok())
}

pub async fn fetch() -> Result<Reading, FetchError> {
    let key = entry()?.get_password().map_err(|_| FetchError::SignInNeeded)?;
    let response = reqwest::Client::new()
        .get(URL)
        .bearer_auth(key)
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|_| FetchError::Offline)?;
    match response.status() {
        StatusCode::OK => parse_balance(&response.text().await.map_err(|_| FetchError::Offline)?),
        StatusCode::UNAUTHORIZED => Err(FetchError::SignInNeeded),
        StatusCode::TOO_MANY_REQUESTS => Err(FetchError::Throttled),
        status => Err(FetchError::Unexpected(format!("DeepSeek সার্ভার {status} দিয়েছে"))),
    }
}

pub fn parse_balance(json: &str) -> Result<Reading, FetchError> {
    let unreadable = || FetchError::Unexpected("DeepSeek-এর উত্তরে balance নেই".into());
    let response: Response = serde_json::from_str(json).map_err(|_| unreadable())?;
    let infos = &response.balance_infos;
    let info = infos.iter().find(|i| i.currency == "USD").or(infos.first()).ok_or_else(unreadable)?;
    let amount = info.total_balance.trim().parse().map_err(|_| unreadable())?;
    let balance = Some(Balance { amount, currency: info.currency.clone() });
    Ok(Reading { balance, ..Reading::default() })
}
