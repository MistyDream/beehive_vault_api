use chrono::Utc;

use crate::{
    error::{ApiError, ProblemKind},
    features::accounts::{Account, AccountRepository},
    types::{CurrencyCode, HouseholdId},
};

use super::{
    domain::{NetWorthByInstitution, NetWorthSummary, NetWorthTotals},
    history::{HistoryPeriod, HistoryReport, PeriodError},
    repository::HistoryRepository,
};

#[derive(Clone)]
pub struct NetWorthService {
    account_repository: AccountRepository,
    history_repository: HistoryRepository,
}

impl NetWorthService {
    pub fn new(
        account_repository: AccountRepository,
        history_repository: HistoryRepository,
    ) -> Self {
        Self {
            account_repository,
            history_repository,
        }
    }

    pub async fn history(
        &self,
        household_id: HouseholdId,
        period: HistoryPeriod,
    ) -> Result<HistoryReport, ApiError> {
        let dates = period.dates().map_err(|error| match error {
            PeriodError::Reversed => ApiError::query_validation(
                "#/dateFrom",
                "invalid_date_range",
                "dateFrom must be on or before dateTo.",
            ),
            PeriodError::TooLarge => ApiError::query_validation(
                "#/dateTo",
                "history_range_too_large",
                "History is limited to 366 days or 120 calendar months.",
            ),
        })?;
        let mut transaction = self.history_repository.begin().await?;
        let (currency, timezone) = HistoryRepository::household(&mut transaction, household_id)
            .await?
            .ok_or_else(|| ApiError::new(ProblemKind::HouseholdNotFound))?;
        let today = timezone
            .date_at(Utc::now())
            .map_err(|_| ApiError::new(ProblemKind::InternalError))?;
        for (pointer, date) in [
            ("#/dateFrom", period.date_from),
            ("#/dateTo", period.date_to),
        ] {
            if date > today {
                return Err(ApiError::query_validation(
                    pointer,
                    "date_in_future",
                    "The date must not be in the future in the household time zone.",
                ));
            }
        }
        let data =
            HistoryRepository::load(&mut transaction, household_id, dates[0], period.date_to)
                .await?;
        transaction.commit().await?;
        Ok(HistoryReport {
            currency,
            timezone,
            period,
            points: data.points(&dates),
        })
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
