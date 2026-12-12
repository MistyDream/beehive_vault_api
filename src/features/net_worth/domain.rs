use std::collections::HashMap;

use rust_decimal::Decimal;

use crate::{
    features::accounts::{Account, AccountKind},
    types::{AccountBalance, CurrencyCode, InstitutionId},
};

pub struct NetWorthSummary {
    pub currency: CurrencyCode,
    pub totals: NetWorthTotals,
}

pub struct NetWorthTotals {
    pub assets: AccountBalance,
    pub liabilities: AccountBalance,
    pub net_worth: AccountBalance,
}

pub fn economic_balance(account: &Account) -> AccountBalance {
    AccountBalance::new(economic_value(
        account.kind,
        account.calculated_balance.value(),
    ))
}

pub(super) fn economic_value(kind: AccountKind, balance: Decimal) -> Decimal {
    if kind.is_liability() {
        -balance
    } else {
        balance
    }
}

impl NetWorthTotals {
    pub fn from_accounts(accounts: &[Account]) -> Self {
        Self::from_values(
            accounts
                .iter()
                .map(|account| economic_balance(account).value()),
        )
    }

    pub(super) fn from_values(values: impl Iterator<Item = Decimal>) -> Self {
        let mut assets = Decimal::ZERO;
        let mut liabilities = Decimal::ZERO;
        for balance in values {
            if balance >= Decimal::ZERO {
                assets += balance;
            } else {
                liabilities -= balance;
            }
        }
        Self {
            assets: AccountBalance::new(assets),
            liabilities: AccountBalance::new(liabilities),
            net_worth: AccountBalance::new(assets - liabilities),
        }
    }
}

pub struct NetWorthByInstitution {
    pub currency: CurrencyCode,
    pub groups: Vec<InstitutionGroup>,
}

pub struct InstitutionGroup {
    pub institution_id: Option<InstitutionId>,
    pub totals: NetWorthTotals,
    pub accounts: Vec<Account>,
}

impl NetWorthByInstitution {
    pub fn from_accounts(currency: CurrencyCode, accounts: Vec<Account>) -> Self {
        let mut by_institution = HashMap::new();
        for account in accounts {
            by_institution
                .entry(account.institution_id)
                .or_insert_with(Vec::new)
                .push(account);
        }

        let mut groups = Vec::with_capacity(by_institution.len());
        for (institution_id, mut accounts) in by_institution {
            accounts.sort_by(|left, right| {
                left.name
                    .cmp(&right.name)
                    .then_with(|| left.id.value().cmp(&right.id.value()))
            });
            groups.push(InstitutionGroup {
                institution_id,
                totals: NetWorthTotals::from_accounts(&accounts),
                accounts,
            });
        }
        groups.sort_by_key(|group| {
            let id = group.institution_id.map(InstitutionId::value);
            (id.is_none(), id)
        });
        Self { currency, groups }
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::{
        features::accounts::AccountKind,
        types::{AccountId, HouseholdId},
    };

    #[test]
    fn groups_reconcile_overdrafts_credit_balances_and_unassigned_accounts() {
        let household_id = HouseholdId::new();
        let currency = CurrencyCode::new("EUR").unwrap();
        let account = |institution_id, kind, amount| Account {
            id: AccountId::new(),
            household_id,
            institution_id,
            name: "Same name".to_owned(),
            kind,
            currency: currency.clone(),
            latest_balance: None,
            balance_date: None,
            calculated_balance: AccountBalance::new(Decimal::new(amount, 4)),
            archived_at: None,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };
        let mut banks = [InstitutionId::new(), InstitutionId::new()];
        banks.sort_by_key(|bank| bank.value());
        let mut accounts = vec![
            account(None, AccountKind::Cash, 0),
            account(Some(banks[1]), AccountKind::Savings, 20000),
            account(Some(banks[0]), AccountKind::Checking, -1234),
            account(None, AccountKind::Loan, 30000),
            account(Some(banks[0]), AccountKind::CreditCard, -10001),
        ];
        let summary = NetWorthTotals::from_accounts(&accounts);
        accounts.sort_by_key(|account| std::cmp::Reverse(account.id.value()));
        let report = NetWorthByInstitution::from_accounts(currency, accounts);
        assert_eq!(report.groups.len(), 3);
        let assigned = &report.groups[0];
        let savings = &report.groups[1];
        let unassigned = &report.groups[2];
        assert_eq!(assigned.institution_id, Some(banks[0]));
        assert_eq!(savings.institution_id, Some(banks[1]));
        assert_eq!(savings.accounts.len(), 1);
        assert_eq!(unassigned.institution_id, None);
        for group in [assigned, unassigned] {
            assert_eq!(group.accounts.len(), 2);
            assert!(group.accounts[0].id.value() < group.accounts[1].id.value());
        }
        assert_eq!(assigned.totals.assets.value(), Decimal::new(10001, 4));
        assert_eq!(assigned.totals.liabilities.value(), Decimal::new(1234, 4));
        assert_eq!(assigned.totals.net_worth.value(), Decimal::new(8767, 4));
        assert_eq!(unassigned.totals.net_worth.value(), Decimal::new(-3, 0));
        let sum = |field: fn(&NetWorthTotals) -> AccountBalance| {
            report
                .groups
                .iter()
                .map(|group| field(&group.totals).value())
                .sum::<Decimal>()
        };
        assert_eq!(sum(|totals| totals.assets), summary.assets.value());
        assert_eq!(
            sum(|totals| totals.liabilities),
            summary.liabilities.value()
        );
        assert_eq!(sum(|totals| totals.net_worth), summary.net_worth.value());
    }

    #[test]
    fn empty_household_has_no_institution_groups() {
        let currency = CurrencyCode::new("USD").unwrap();
        let report = NetWorthByInstitution::from_accounts(currency.clone(), vec![]);
        assert_eq!(report.currency, currency);
        assert!(report.groups.is_empty());
    }
}
