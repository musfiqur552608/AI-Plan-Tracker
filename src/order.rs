//! The order of the AI cards on the front page, as the owner arranged them. Cards never move by
//! themselves: plans nobody has placed yet join at the end, in the order they were added.

use crate::db::Db;
use rusqlite::Result;

const KEY: &str = "card_order";

/// Every plan in `ids`, the saved ones first in their saved order, then the rest as given.
pub fn arrange(ids: &[i64], saved: &[i64]) -> Vec<i64> {
    let mut out: Vec<i64> = Vec::with_capacity(ids.len());
    for id in saved.iter().chain(ids) {
        if ids.contains(id) && !out.contains(id) {
            out.push(*id);
        }
    }
    out
}

/// `id` one place earlier or later; at either end, or unknown, nothing moves.
pub fn moved(order: &[i64], id: i64, earlier: bool) -> Vec<i64> {
    let mut out = order.to_vec();
    if let Some(at) = out.iter().position(|x| *x == id) {
        let other = if earlier { at.checked_sub(1) } else { Some(at + 1).filter(|o| *o < out.len()) };
        if let Some(other) = other {
            out.swap(at, other);
        }
    }
    out
}

pub fn parse(text: &str) -> Vec<i64> {
    text.split(',').filter_map(|part| part.trim().parse().ok()).collect()
}

pub fn store(order: &[i64]) -> String {
    order.iter().map(i64::to_string).collect::<Vec<_>>().join(",")
}

pub fn load(db: &Db) -> Vec<i64> {
    db.setting(KEY).ok().flatten().map(|text| parse(&text)).unwrap_or_default()
}

pub fn save(db: &Db, order: &[i64]) -> Result<()> {
    db.set_setting(KEY, &store(order))
}
