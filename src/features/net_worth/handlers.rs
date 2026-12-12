use axum::{Json, extract::State};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use crate::{
    error::ApiError,
    extract::{ApiPath, ApiQuery},
    features::accounts::{Account, AccountKind},
    types::{AccountBalance, AccountId, CurrencyCode, HouseholdId, InstitutionId, TimeZoneId},
};

use super::{
    NetWorthModule,
    domain::{InstitutionGroup, NetWorthByInstitution, NetWorthSummary, economic_balance},
    history::{Granularity, HistoryPeriod, HistoryPoint, HistoryReport},
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct NetWorthResponse {
    currency: CurrencyCode,
    assets: AccountBalance,
    liabilities: AccountBalance,
    net_worth: AccountBalance,
}

impl From<NetWorthSummary> for NetWorthResponse {
    fn from(summary: NetWorthSummary) -> Self {
        Self {
            currency: summary.currency,
            assets: summary.totals.assets,
            liabilities: summary.totals.liabilities,
            net_worth: summary.totals.net_worth,
        }
    }
}

pub(super) async fn summary(
    State(module): State<NetWorthModule>,
    ApiPath(household_id): ApiPath<HouseholdId>,
) -> Result<Json<NetWorthResponse>, ApiError> {
    Ok(Json(module.service.summary(household_id).await?.into()))
}

#[derive(Serialize)]
pub(super) struct NetWorthByInstitutionResponse {
    currency: CurrencyCode,
    groups: Vec<InstitutionGroupResponse>,
}

impl From<NetWorthByInstitution> for NetWorthByInstitutionResponse {
    fn from(report: NetWorthByInstitution) -> Self {
        Self {
            currency: report.currency,
            groups: report.groups.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct InstitutionGroupResponse {
    institution_id: Option<InstitutionId>,
    assets: AccountBalance,
    liabilities: AccountBalance,
    net_worth: AccountBalance,
    accounts: Vec<AccountContributionResponse>,
}

impl From<InstitutionGroup> for InstitutionGroupResponse {
    fn from(group: InstitutionGroup) -> Self {
        Self {
            institution_id: group.institution_id,
            assets: group.totals.assets,
            liabilities: group.totals.liabilities,
            net_worth: group.totals.net_worth,
            accounts: group.accounts.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AccountContributionResponse {
    id: AccountId,
    name: String,
    kind: AccountKind,
    calculated_balance: AccountBalance,
    economic_balance: AccountBalance,
}

impl From<Account> for AccountContributionResponse {
    fn from(account: Account) -> Self {
        Self {
            economic_balance: economic_balance(&account),
            id: account.id,
            name: account.name,
            kind: account.kind,
            calculated_balance: account.calculated_balance,
        }
    }
}

pub(super) async fn by_institution(
    State(module): State<NetWorthModule>,
    ApiPath(household_id): ApiPath<HouseholdId>,
) -> Result<Json<NetWorthByInstitutionResponse>, ApiError> {
    Ok(Json(
        module.service.by_institution(household_id).await?.into(),
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct HistoryQuery {
    date_from: Option<String>,
    date_to: Option<String>,
    granularity: Option<Granularity>,
}

impl TryFrom<HistoryQuery> for HistoryPeriod {
    type Error = ApiError;

    fn try_from(query: HistoryQuery) -> Result<Self, Self::Error> {
        fn date(input: Option<String>, pointer: &str) -> Result<NaiveDate, ApiError> {
            let value = input.unwrap_or_default();
            value
                .parse::<NaiveDate>()
                .ok()
                .filter(|date| value.len() == 10 && date.to_string() == value)
                .ok_or_else(|| {
                    ApiError::query_validation(
                        pointer,
                        "invalid_value",
                        "A valid date in YYYY-MM-DD format is required.",
                    )
                })
        }
        Ok(Self {
            date_from: date(query.date_from, "#/dateFrom")?,
            date_to: date(query.date_to, "#/dateTo")?,
            granularity: query.granularity.ok_or_else(|| {
                ApiError::query_validation(
                    "#/granularity",
                    "invalid_value",
                    "Granularity must be day or month.",
                )
            })?,
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct HistoryResponse {
    currency: CurrencyCode,
    timezone: TimeZoneId,
    date_from: NaiveDate,
    date_to: NaiveDate,
    granularity: Granularity,
    complete: bool,
    points: Vec<HistoryPointResponse>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HistoryPointResponse {
    date: NaiveDate,
    missing_account_count: usize,
    assets: Option<AccountBalance>,
    liabilities: Option<AccountBalance>,
    net_worth: Option<AccountBalance>,
}

impl From<HistoryPoint> for HistoryPointResponse {
    fn from(point: HistoryPoint) -> Self {
        Self {
            date: point.date,
            missing_account_count: point.missing_account_count,
            assets: point.totals.as_ref().map(|totals| totals.assets),
            liabilities: point.totals.as_ref().map(|totals| totals.liabilities),
            net_worth: point.totals.map(|totals| totals.net_worth),
        }
    }
}

impl From<HistoryReport> for HistoryResponse {
    fn from(report: HistoryReport) -> Self {
        Self {
            currency: report.currency,
            timezone: report.timezone,
            date_from: report.period.date_from,
            date_to: report.period.date_to,
            granularity: report.period.granularity,
            complete: report.points.iter().all(|point| point.totals.is_some()),
            points: report.points.into_iter().map(Into::into).collect(),
        }
    }
}

pub(super) async fn history(
    State(module): State<NetWorthModule>,
    ApiPath(household_id): ApiPath<HouseholdId>,
    ApiQuery(query): ApiQuery<HistoryQuery>,
) -> Result<Json<HistoryResponse>, ApiError> {
    Ok(Json(
        module
            .service
            .history(household_id, query.try_into()?)
            .await?
            .into(),
    ))
}

#[cfg(test)]
mod tests {
    use rust_decimal::Decimal;
    use serde_json::json;

    use super::*;
    use crate::features::net_worth::history::{BalanceChange, HistoryData};

    #[test]
    fn history_serializes_unknown_totals_and_exact_decimals_across_a_clock_change() {
        let period = HistoryPeriod {
            date_from: "2024-03-30".parse().unwrap(),
            date_to: "2024-04-01".parse().unwrap(),
            granularity: Granularity::Day,
        };
        let id = AccountId::new();
        let data = HistoryData {
            accounts: [(id, (AccountKind::Cash, None))].into(),
            changes: vec![BalanceChange {
                account_id: id,
                date: "2024-03-31".parse().unwrap(),
                amount: Decimal::new(1, 4),
                is_snapshot: true,
            }],
            transfers: vec![],
        };
        let response = HistoryResponse::from(HistoryReport {
            currency: CurrencyCode::new("EUR").unwrap(),
            timezone: TimeZoneId::new("Europe/Paris").unwrap(),
            points: data.points(&period.dates().unwrap()),
            period,
        });
        assert_eq!(
            serde_json::to_value(response).unwrap(),
            json!({
                "currency":"EUR", "timezone":"Europe/Paris",
                "dateFrom":"2024-03-30", "dateTo":"2024-04-01",
                "granularity":"day", "complete":false,
                "points":[
                    {"date":"2024-03-30", "missingAccountCount":1,
                     "assets":null, "liabilities":null, "netWorth":null},
                    {"date":"2024-03-31", "missingAccountCount":0,
                     "assets":"0.0001", "liabilities":"0", "netWorth":"0.0001"},
                    {"date":"2024-04-01", "missingAccountCount":0,
                     "assets":"0.0001", "liabilities":"0", "netWorth":"0.0001"}
                ]
            })
        );
    }
}
