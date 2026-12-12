use chrono::NaiveDate;
use rust_decimal::Decimal;
use sqlx::{PgConnection, Postgres, Transaction};

use crate::{
    database::Database,
    features::accounts::AccountKind,
    types::{AccountId, CurrencyCode, HouseholdId, TimeZoneId},
};

use super::history::{BalanceChange, HistoryData, TransferDates};

#[derive(Clone)]
pub(super) struct HistoryRepository {
    database: Database,
}

impl HistoryRepository {
    pub fn new(database: Database) -> Self {
        Self { database }
    }

    pub async fn begin(&self) -> Result<Transaction<'_, Postgres>, sqlx::Error> {
        let mut transaction = self.database.begin_transaction().await?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
            .execute(&mut *transaction)
            .await?;
        Ok(transaction)
    }

    pub async fn household(
        connection: &mut PgConnection,
        household_id: HouseholdId,
    ) -> Result<Option<(CurrencyCode, TimeZoneId)>, sqlx::Error> {
        let row = sqlx::query_as::<_, (CurrencyCode, String)>(
            "SELECT base_currency, timezone FROM households WHERE id = $1",
        )
        .bind(household_id)
        .fetch_optional(connection)
        .await?;
        row.map(|(currency, zone)| {
            let zone =
                TimeZoneId::new(zone).map_err(|error| sqlx::Error::Decode(Box::new(error)))?;
            Ok((currency, zone))
        })
        .transpose()
    }

    pub async fn load(
        connection: &mut PgConnection,
        household_id: HouseholdId,
        first: NaiveDate,
        last: NaiveDate,
    ) -> Result<HistoryData, sqlx::Error> {
        // Keep the opening balance NULL until the first known reconciliation.
        let rows = sqlx::query_as::<_, (AccountId, String, Option<Decimal>)>(
            "SELECT a.id, a.kind, anchor.amount + COALESCE(activity.amount, 0)
             FROM accounts a
             LEFT JOIN LATERAL (
                 SELECT amount, balance_date FROM account_balance_snapshots
                 WHERE account_id = a.id AND balance_date <= $2
                 ORDER BY balance_date DESC LIMIT 1
             ) anchor ON true
             LEFT JOIN LATERAL (
                 SELECT SUM(t.amount) AS amount FROM transactions t
                 LEFT JOIN transfers f ON f.id = t.transfer_id AND f.household_id = t.household_id
                 WHERE t.household_id = $1 AND t.account_id = a.id
                   AND t.deleted_at IS NULL AND f.deleted_at IS NULL
                   AND t.booking_date > anchor.balance_date AND t.booking_date <= $2
             ) activity ON true
             WHERE a.household_id = $1",
        )
        .bind(household_id)
        .bind(first)
        .fetch_all(&mut *connection)
        .await?;
        let mut accounts = std::collections::HashMap::with_capacity(rows.len());
        for (id, kind, amount) in rows {
            let kind = AccountKind::try_from(kind.as_str())
                .map_err(|error| sqlx::Error::Decode(Box::new(error)))?;
            accounts.insert(id, (kind, amount));
        }

        // A reconciliation supersedes all movements on its date (false sorts before true).
        let changes = sqlx::query_as::<_, BalanceChange>(
            "SELECT t.account_id, t.booking_date AS date, SUM(t.amount) AS amount, false AS is_snapshot
             FROM transactions t
             LEFT JOIN transfers f ON f.id = t.transfer_id AND f.household_id = t.household_id
             WHERE t.household_id = $1 AND t.deleted_at IS NULL AND f.deleted_at IS NULL
               AND t.booking_date > $2 AND t.booking_date <= $3
             GROUP BY t.account_id, t.booking_date
             UNION ALL
             SELECT s.account_id, s.balance_date, s.amount, true
             FROM account_balance_snapshots s JOIN accounts a ON a.id = s.account_id
             WHERE a.household_id = $1 AND s.balance_date > $2 AND s.balance_date <= $3
             ORDER BY date, is_snapshot",
        )
        .bind(household_id)
        .bind(first)
        .bind(last)
        .fetch_all(&mut *connection)
        .await?;

        // Either leg may lie outside the requested period or already be reconciled.
        let transfers = sqlx::query_as::<_, TransferDates>(
            "SELECT src.booking_date AS source, dst.booking_date AS destination, ABS(src.amount) AS amount
             FROM transfers f
             JOIN transactions src ON src.household_id = f.household_id AND src.transfer_id = f.id
               AND src.transfer_role = 'source' AND src.deleted_at IS NULL
             JOIN transactions dst ON dst.household_id = f.household_id AND dst.transfer_id = f.id
               AND dst.transfer_role = 'destination' AND dst.deleted_at IS NULL
             WHERE f.household_id = $1 AND f.deleted_at IS NULL
               AND src.booking_date <> dst.booking_date
               AND LEAST(src.booking_date, dst.booking_date) <= $3
               AND GREATEST(src.booking_date, dst.booking_date) > $2",
        )
        .bind(household_id)
        .bind(first)
        .bind(last)
        .fetch_all(connection)
        .await?;

        Ok(HistoryData {
            accounts,
            changes,
            transfers,
        })
    }
}
