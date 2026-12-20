//! What the speed results say together.

use crate::db::SpeedResult;
use jiff::tz::TimeZone;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Slot {
    Morning,
    Noon,
    Evening,
    Night,
}

impl Slot {
    pub const ALL: [Slot; 4] = [Slot::Morning, Slot::Noon, Slot::Evening, Slot::Night];

    pub fn name(self) -> &'static str {
        match self {
            Slot::Morning => "সকাল",
            Slot::Noon => "দুপুর",
            Slot::Evening => "সন্ধ্যা",
            Slot::Night => "রাত",
        }
    }

    /// "সবচেয়ে ধীর রাতে": the name as it reads after "in".
    pub fn when(self) -> &'static str {
        match self {
            Slot::Morning => "সকালে",
            Slot::Noon => "দুপুরে",
            Slot::Evening => "সন্ধ্যায়",
            Slot::Night => "রাতে",
        }
    }

    /// সকাল 6–12, দুপুর 12–17, সন্ধ্যা 17–21, রাত 21–6.
    pub fn of(hour: i8) -> Slot {
        match hour {
            6..12 => Slot::Morning,
            12..17 => Slot::Noon,
            17..21 => Slot::Evening,
            _ => Slot::Night,
        }
    }
}

/// Average download and the number of tests in each part of the day that has any, morning first.
pub fn slots(results: &[SpeedResult], tz: &TimeZone) -> Vec<(Slot, f64, usize)> {
    Slot::ALL
        .into_iter()
        .filter_map(|slot| {
            let downs: Vec<f64> = results
                .iter()
                .filter(|r| Slot::of(r.taken_at.to_zoned_datetime(tz.clone()).hour()) == slot)
                .map(|r| r.down_mbps)
                .collect();
            (!downs.is_empty()).then(|| (slot, downs.iter().sum::<f64>() / downs.len() as f64, downs.len()))
        })
        .collect()
}
