use crate::{
    error::{ApiError, ProblemKind},
    features::accounts::{Account, AccountRepository},
    types::{CurrencyCode, HouseholdId},
};

use super::domain::{NetWorthByInstitution, NetWorthSummary, NetWorthTotals};

#[derive(Clone)]
pub struct NetWorthService {
    account_repository: AccountRepository,
}

impl NetWorthService {
    pub fn new(account_repository: AccountRepository) -> Self {
        Self { account_repository }
    }

    pub async fn summary(&self, household_id: HouseholdId) -> Result<NetWorthSummary, ApiError> {
        let (currency, accounts) = self.active_accounts(household_id).await?;
        Ok(NetWorthSummary {
            currency,
            totals: NetWorthTotals::from_accounts(&accounts),
        })
    }

    pub async fn by_institution(
        &self,
        household_id: HouseholdId,
    ) -> Result<NetWorthByInstitution, ApiError> {
        let (currency, accounts) = self.active_accounts(household_id).await?;
        Ok(NetWorthByInstitution::from_accounts(currency, accounts))
    }

    async fn active_accounts(
        &self,
        household_id: HouseholdId,
    ) -> Result<(CurrencyCode, Vec<Account>), ApiError> {
        let currency = self
            .account_repository
            .household_currency(household_id)
            .await?
            .ok_or_else(|| ApiError::new(ProblemKind::HouseholdNotFound))?;
        let accounts = self.account_repository.list(household_id).await?;
        Ok((currency, accounts))
    }
}
