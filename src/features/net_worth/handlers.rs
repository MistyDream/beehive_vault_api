use axum::{Json, extract::State};
use serde::Serialize;

use crate::{
    error::ApiError,
    extract::ApiPath,
    features::accounts::{Account, AccountKind},
    types::{AccountBalance, AccountId, CurrencyCode, HouseholdId, InstitutionId},
};

use super::{
    NetWorthModule,
    domain::{InstitutionGroup, NetWorthByInstitution, NetWorthSummary, economic_balance},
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
