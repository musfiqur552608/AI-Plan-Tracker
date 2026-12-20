//! Works out the next renewal date from one known date and a billing cycle.

use jiff::{Span, civil::Date};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cycle {
    Once,
    Monthly,
    Yearly,
}

impl Cycle {
    pub fn as_str(self) -> &'static str {
        match self {
            Cycle::Once => "once",
            Cycle::Monthly => "monthly",
            Cycle::Yearly => "yearly",
        }
    }

    pub fn parse(s: &str) -> Option<Cycle> {
        [Cycle::Once, Cycle::Monthly, Cycle::Yearly].into_iter().find(|c| c.as_str() == s)
    }
}

/// Steps are always counted from the known date, so a plan bought on the 31st
/// renews on 28 February and then goes back to the 31st.
pub fn next_renewal(known: Date, cycle: Cycle, today: Date) -> Date {
    let step = match cycle {
        Cycle::Once => return known,
        Cycle::Monthly => Span::new().months(1),
        Cycle::Yearly => Span::new().years(1),
    };
    (0..)
        .map_while(|n| known.checked_add(step * n).ok())
        .find(|date| *date >= today)
        .unwrap_or(known)
}
