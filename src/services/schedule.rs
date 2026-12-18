//! Pure date and money arithmetic for rent schedules and late fees.
use chrono::{Months, NaiveDate};
use rust_decimal::{Decimal, RoundingStrategy};

pub fn months(frequency: &str) -> u32 {
    match frequency {
        "quarterly" => 3,
        "semiannual" => 6,
        "annual" => 12,
        _ => 1,
    }
}

pub fn money(v: Decimal) -> Decimal {
    let mut v = v.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero);
    v.rescale(2);
    v
}

#[derive(Debug, Clone, PartialEq)]
pub struct Period {
    pub start: NaiveDate,
    pub end: NaiveDate,
    pub amount: Decimal,
}

/// Splits an inclusive lease term into billing periods. Every period is anchored on the
/// lease start date (so a 31 January start does not drift to the 28th for good), and a
/// final short period is prorated by days.
pub fn periods(start: NaiveDate, end: NaiveDate, rent: Decimal, frequency: &str) -> Vec<Period> {
    let step = months(frequency);
    let mut out = Vec::new();
    for i in 0u32.. {
        let Some(from) = start.checked_add_months(Months::new(i * step)) else { break };
        if from > end {
            break;
        }
        let Some(next) = start.checked_add_months(Months::new((i + 1) * step)) else { break };
        let Some(full_end) = next.pred_opt() else { break };
        let to = full_end.min(end);
        let amount = if to == full_end { money(rent) } else { prorate(rent, from, full_end, to) };
        out.push(Period { start: from, end: to, amount });
    }
    out
}

/// Share of `amount` for `[start, used_end]` out of the full period `[start, full_end]`.
pub fn prorate(amount: Decimal, start: NaiveDate, full_end: NaiveDate, used_end: NaiveDate) -> Decimal {
    let total = (full_end - start).num_days() + 1;
    let used = ((used_end - start).num_days() + 1).clamp(0, total);
    money(amount * Decimal::from(used) / Decimal::from(total))
}

/// Late fee on an unpaid balance.
pub fn late_fee(kind: &str, value: Decimal, outstanding: Decimal) -> Decimal {
    if outstanding <= Decimal::ZERO {
        return Decimal::ZERO;
    }
    match kind {
        "flat" => money(value),
        "percent" => money(outstanding * value / Decimal::from(100)),
        _ => Decimal::ZERO,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }
    fn m(s: &str) -> Decimal {
        s.parse().unwrap()
    }

    #[test]
    fn full_year_monthly() {
        let p = periods(d("2026-01-01"), d("2026-12-31"), m("1000"), "monthly");
        assert_eq!(p.len(), 12);
        assert_eq!((p[1].start, p[1].end), (d("2026-02-01"), d("2026-02-28")));
        assert_eq!(p.iter().map(|x| x.amount).sum::<Decimal>(), m("12000.00"));
    }

    #[test]
    fn month_end_anchor_does_not_drift() {
        let p = periods(d("2028-01-31"), d("2028-05-30"), m("900"), "monthly");
        let starts: Vec<_> = p.iter().map(|x| x.start).collect();
        assert_eq!(starts, vec![d("2028-01-31"), d("2028-02-29"), d("2028-03-31"), d("2028-04-30")]);
        // Consecutive periods neither overlap nor leave gaps.
        assert!(p.windows(2).all(|w| w[0].end.succ_opt() == Some(w[1].start)));
    }

    #[test]
    fn short_final_period_is_prorated() {
        let p = periods(d("2026-01-01"), d("2026-02-14"), m("2800"), "monthly");
        assert_eq!(p[1].amount, m("1400.00"));
        let q = periods(d("2026-01-01"), d("2026-12-31"), m("3000"), "quarterly");
        assert_eq!(q.len(), 4);
    }

    #[test]
    fn late_fees() {
        assert_eq!(late_fee("flat", m("50"), m("10")), m("50.00"));
        assert_eq!(late_fee("percent", m("5"), m("333.33")), m("16.67"));
        assert_eq!(late_fee("percent", m("5"), m("0")), Decimal::ZERO);
        assert_eq!(late_fee("none", m("50"), m("100")), Decimal::ZERO);
    }
}
