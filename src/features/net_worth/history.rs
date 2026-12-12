use std::collections::HashMap;

use chrono::{Datelike, Months, NaiveDate};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::{
    features::accounts::AccountKind,
    types::{AccountId, CurrencyCode, TimeZoneId},
};

use super::domain::{NetWorthTotals, economic_value};

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Granularity {
    Day,
    Month,
}

pub(super) struct HistoryPeriod {
    pub date_from: NaiveDate,
    pub date_to: NaiveDate,
    pub granularity: Granularity,
}

#[derive(Debug)]
pub(super) enum PeriodError {
    Reversed,
    TooLarge,
}

impl HistoryPeriod {
    pub fn dates(&self) -> Result<Vec<NaiveDate>, PeriodError> {
        if self.date_from > self.date_to {
            return Err(PeriodError::Reversed);
        }
        let limit = match self.granularity {
            Granularity::Day => 366,
            Granularity::Month => 120,
        };
        let mut dates = Vec::new();
        let mut start = self.date_from;
        loop {
            if dates.len() == limit {
                return Err(PeriodError::TooLarge);
            }
            let end = match self.granularity {
                Granularity::Day => start,
                Granularity::Month => {
                    let next_month = start.with_day(1).unwrap() + Months::new(1);
                    next_month.pred_opt().unwrap().min(self.date_to)
                }
            };
            dates.push(end);
            if end == self.date_to {
                return Ok(dates);
            }
            start = end.succ_opt().unwrap();
        }
    }
}

pub(super) struct HistoryReport {
    pub currency: CurrencyCode,
    pub timezone: TimeZoneId,
    pub period: HistoryPeriod,
    pub points: Vec<HistoryPoint>,
}

pub(super) struct HistoryPoint {
    pub date: NaiveDate,
    pub missing_account_count: usize,
    pub totals: Option<NetWorthTotals>,
}

pub(super) struct HistoryData {
    pub accounts: HashMap<AccountId, (AccountKind, Option<Decimal>)>,
    pub changes: Vec<BalanceChange>,
    pub transfers: Vec<TransferDates>,
}

#[derive(sqlx::FromRow)]
pub(super) struct BalanceChange {
    pub account_id: AccountId,
    pub date: NaiveDate,
    pub amount: Decimal,
    pub is_snapshot: bool,
}

#[derive(sqlx::FromRow)]
pub(super) struct TransferDates {
    pub source: NaiveDate,
    pub destination: NaiveDate,
    pub amount: Decimal,
}

impl TransferDates {
    fn in_transit(&self, date: NaiveDate) -> Option<Decimal> {
        match (self.source <= date, self.destination <= date) {
            (true, false) => Some(self.amount),
            (false, true) => Some(-self.amount),
            _ => None,
        }
    }
}

impl HistoryData {
    pub fn points(mut self, dates: &[NaiveDate]) -> Vec<HistoryPoint> {
        let mut changes = self.changes.into_iter().peekable();
        let mut points = Vec::with_capacity(dates.len());
        for &date in dates {
            // Changes are chronological, with the closing snapshot last on its day.
            while let Some(change) = changes.next_if(|change| change.date <= date) {
                let (_, balance) = self
                    .accounts
                    .get_mut(&change.account_id)
                    .expect("every change belongs to an account in the same household snapshot");
                if change.is_snapshot {
                    *balance = Some(change.amount);
                } else if let Some(value) = balance {
                    *value += change.amount;
                }
            }
            let missing_account_count = self
                .accounts
                .values()
                .filter(|(_, balance)| balance.is_none())
                .count();
            let totals = (missing_account_count == 0).then(|| {
                let balances = self.accounts.values().filter_map(|(kind, balance)| {
                    balance.map(|value| economic_value(*kind, value))
                });
                let transit = self
                    .transfers
                    .iter()
                    .filter_map(|transfer| transfer.in_transit(date));
                NetWorthTotals::from_values(balances.chain(transit))
            });
            points.push(HistoryPoint {
                date,
                missing_account_count,
                totals,
            });
        }
        points
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::accounts::AccountKind::*;

    fn day(n: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2024, 1, n).unwrap()
    }

    #[test]
    fn calendar_limits_include_partial_months_leap_days_and_single_days() {
        let dates = |from: &str, to: &str, granularity| {
            HistoryPeriod {
                date_from: from.parse().unwrap(),
                date_to: to.parse().unwrap(),
                granularity,
            }
            .dates()
            .unwrap()
        };
        use Granularity::*;
        assert_eq!(dates("2024-01-01", "2024-12-31", Day).len(), 366);
        assert_eq!(dates("2015-01-31", "2024-12-01", Month).len(), 120);
        assert_eq!(dates("2024-01-02", "2024-01-02", Month), [day(2)]);
        assert_eq!(
            dates("2024-01-15", "2024-03-10", Month),
            [
                day(31),
                "2024-02-29".parse().unwrap(),
                "2024-03-10".parse().unwrap()
            ]
        );
    }

    #[test]
    fn snapshots_replace_same_day_activity_and_unknown_totals_are_never_partial() {
        let checking = AccountId::new();
        let investment = AccountId::new();
        let change = |account_id, date, is_snapshot, amount| BalanceChange {
            account_id,
            date: day(date),
            is_snapshot,
            amount: Decimal::new(amount, 4),
        };
        let data = HistoryData {
            accounts: HashMap::from([
                (checking, (Checking, Some(Decimal::from(500)))),
                (investment, (Investment, None)),
            ]),
            changes: vec![
                change(investment, 1, false, 1),
                change(investment, 2, false, 100),
                change(investment, 2, true, 20_000_000),
                change(checking, 3, false, -1_000_001),
                change(investment, 3, false, 1_000_001),
                change(investment, 4, true, 21_200_001),
            ],
            transfers: vec![],
        };
        let points = data.points(&[day(1), day(2), day(3), day(4), day(5)]);
        assert_eq!(points[0].missing_account_count, 1);
        assert!(points[0].totals.is_none());
        for (point, expected) in points[1..].iter().zip([2500, 2500, 2520, 2520]) {
            assert_eq!(point.missing_account_count, 0);
            assert_eq!(
                point.totals.as_ref().unwrap().net_worth.value(),
                Decimal::from(expected)
            );
        }
    }

    #[test]
    fn opposite_transits_stay_separate_even_when_already_reconciled() {
        let transfer = |source, destination, amount| TransferDates {
            source: day(source),
            destination: day(destination),
            amount: Decimal::from(amount),
        };
        let data = HistoryData {
            accounts: HashMap::from([
                (AccountId::new(), (Checking, Some(Decimal::from(-40)))),
                (AccountId::new(), (CreditCard, Some(Decimal::from(-15)))),
            ]),
            changes: vec![],
            transfers: vec![transfer(2, 4, 10), transfer(4, 2, 8), transfer(2, 2, 100)],
        };
        let points = data.points(&[day(1), day(2), day(3), day(4)]);
        for (point, (assets, debts)) in points.iter().zip([(15, 40), (25, 48), (25, 48), (15, 40)])
        {
            let totals = point.totals.as_ref().unwrap();
            assert_eq!(totals.assets.value(), Decimal::from(assets));
            assert_eq!(totals.liabilities.value(), Decimal::from(debts));
            assert_eq!(totals.net_worth.value(), Decimal::from(assets - debts));
        }
    }
}
