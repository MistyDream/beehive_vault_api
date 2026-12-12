use std::env;

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use beehive_vault_api::app;
use rust_decimal::Decimal;
use serde_json::{Value, json};
use sqlx::postgres::PgPoolOptions;
use tower::ServiceExt;
use uuid::Uuid;

#[path = "financial_foundation/history.rs"]
mod history;

#[tokio::test]
#[ignore = "requires the local PostgreSQL test database"]
async fn financial_foundation_calculates_net_worth() {
    dotenvy::dotenv().ok();
    let database_url = env::var("TEST_DATABASE_URL")
        .expect("TEST_DATABASE_URL must target an isolated test database");
    let db = PgPoolOptions::new()
        .max_connections(2)
        .connect(&database_url)
        .await
        .expect("test database should be reachable");
    sqlx::migrate!()
        .run(&db)
        .await
        .expect("test migrations should succeed");
    let institution_id = Uuid::now_v7();
    let institution_name = format!("Example Bank {institution_id}");
    sqlx::query("INSERT INTO institutions (id, name) VALUES ($1, $2)")
        .bind(institution_id)
        .bind(&institution_name)
        .execute(&db)
        .await
        .expect("test institution should be created");
    let application = app::build(db.clone());

    let institutions = send_json(
        &application,
        "GET",
        "/v1/institutions",
        Value::Null,
        StatusCode::OK,
    )
    .await;
    assert!(institutions.as_array().unwrap().iter().any(|institution| {
        institution["id"] == institution_id.to_string()
            && institution["name"] == institution_name.as_str()
    }));

    let household = send_json(
        &application,
        "POST",
        "/v1/households",
        json!({
            "name": "Personal finances",
            "baseCurrency": "EUR",
            "timezone": "Europe/Paris"
        }),
        StatusCode::CREATED,
    )
    .await;
    let household_id = household["id"].as_str().unwrap();

    let invalid_institution = send_json(
        &application,
        "POST",
        &format!("/v1/households/{household_id}/accounts"),
        json!({
            "institutionId": Uuid::now_v7(),
            "name": "Invalid institution account",
            "kind": "checking",
            "currency": "EUR",
            "initialBalance": "0.00",
            "balanceDate": "2026-08-10"
        }),
        StatusCode::UNPROCESSABLE_ENTITY,
    )
    .await;
    assert_eq!(
        invalid_institution["errors"][0]["code"],
        "invalid_institution"
    );

    let asset = send_json(
        &application,
        "POST",
        &format!("/v1/households/{household_id}/accounts"),
        json!({
            "institutionId": institution_id,
            "name": "Checking account",
            "kind": "checking",
            "currency": "EUR",
            "initialBalance": "1200.00",
            "balanceDate": "2026-08-10"
        }),
        StatusCode::CREATED,
    )
    .await;
    assert_eq!(asset["latestBalance"], "1200.0000");

    send_json(
        &application,
        "POST",
        &format!("/v1/households/{household_id}/accounts"),
        json!({
            "institutionId": institution_id,
            "name": "Personal loan",
            "kind": "loan",
            "currency": "EUR",
            "initialBalance": "300.00",
            "balanceDate": "2026-08-10"
        }),
        StatusCode::CREATED,
    )
    .await;

    let summary = send_json(
        &application,
        "GET",
        &format!("/v1/households/{household_id}/summary"),
        Value::Null,
        StatusCode::OK,
    )
    .await;
    assert_eq!(summary["assets"], "1200.0000");
    assert_eq!(summary["liabilities"], "300.0000");
    assert_eq!(summary["netWorth"], "900.0000");

    sqlx::query("DELETE FROM households WHERE id = $1::uuid")
        .bind(household_id)
        .execute(&db)
        .await
        .expect("test household cleanup should succeed");
    sqlx::query("DELETE FROM institutions WHERE id = $1")
        .bind(institution_id)
        .execute(&db)
        .await
        .expect("test institution cleanup should succeed");
}

#[tokio::test]
#[ignore = "requires an isolated PostgreSQL test database"]
async fn net_worth_by_institution_reconciles_active_accounts_with_the_summary() {
    dotenvy::dotenv().ok();
    let db = PgPoolOptions::new()
        .max_connections(2)
        .connect(&env::var("TEST_DATABASE_URL").expect("isolated TEST_DATABASE_URL is required"))
        .await
        .unwrap();
    sqlx::migrate!().run(&db).await.unwrap();
    let application = app::build(db.clone());
    let mut banks = [Uuid::now_v7(), Uuid::now_v7()];
    banks.sort();
    for bank in banks {
        sqlx::query("INSERT INTO institutions (id, name) VALUES ($1, $2)")
            .bind(bank)
            .bind(format!("Test bank {bank}"))
            .execute(&db)
            .await
            .unwrap();
    }

    let household = create_household(&application, "Main household").await;
    let other = create_household(&application, "Other household").await;
    let path = format!("/v1/households/{household}/net-worth/by-institution");
    let missing = send_json(
        &application,
        "GET",
        &format!("/v1/households/{}/net-worth/by-institution", Uuid::now_v7()),
        Value::Null,
        StatusCode::NOT_FOUND,
    )
    .await;
    assert_eq!(missing["code"], "household_not_found");

    let empty = json!({"currency": "USD", "groups": []});
    assert_eq!(
        send_json(&application, "GET", &path, Value::Null, StatusCode::OK).await,
        empty
    );
    create_account(&application, other, Some(banks[0]), "Other", "cash", "700").await;
    let archived = create_account(&application, household, None, "Closed", "cash", "0").await;
    send_json(
        &application,
        "DELETE",
        &format!("/v1/households/{household}/accounts/{archived}"),
        Value::Null,
        StatusCode::NO_CONTENT,
    )
    .await;
    assert_eq!(
        send_json(&application, "GET", &path, Value::Null, StatusCode::OK).await,
        empty
    );

    let cash = create_account(&application, household, None, "Cash", "cash", "4.1234").await;
    let overdraft = create_account(
        &application,
        household,
        Some(banks[1]),
        "Overdraft",
        "checking",
        "-2.50",
    )
    .await;
    let loan = create_account(
        &application,
        household,
        Some(banks[0]),
        "Loan",
        "loan",
        "20",
    )
    .await;
    let checking = create_account(
        &application,
        household,
        Some(banks[0]),
        "Checking",
        "checking",
        "100.1234",
    )
    .await;
    send_json(
        &application,
        "POST",
        &format!("/v1/households/{household}/transactions"),
        json!({
            "accountId": checking, "bookingDate": "2025-01-02", "label": "Fee",
            "nature": "expense", "effect": "standard", "amount": "0.0001"
        }),
        StatusCode::CREATED,
    )
    .await;

    let report = send_json(&application, "GET", &path, Value::Null, StatusCode::OK).await;
    assert_eq!(report["currency"], "USD");
    let groups = report["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 3);
    assert_eq!(
        groups[0],
        json!({
            "institutionId": banks[0],
            "assets": "100.1233", "liabilities": "20.0000", "netWorth": "80.1233",
            "accounts": [
                {"id": checking, "name": "Checking", "kind": "checking",
                 "calculatedBalance": "100.1233", "economicBalance": "100.1233"},
                {"id": loan, "name": "Loan", "kind": "loan",
                 "calculatedBalance": "20.0000", "economicBalance": "-20.0000"}
            ]
        })
    );
    assert_eq!(groups[1]["institutionId"], json!(banks[1]));
    assert_eq!(groups[1]["accounts"][0]["id"], overdraft);
    assert_eq!(groups[1]["netWorth"], "-2.5000");
    assert_eq!(groups[2].get("institutionId"), Some(&Value::Null));
    assert_eq!(groups[2]["accounts"].as_array().unwrap().len(), 1);
    assert_eq!(groups[2]["accounts"][0]["id"], cash);
    assert_eq!(groups[2]["assets"], "4.1234");

    let summary = send_json(
        &application,
        "GET",
        &format!("/v1/households/{household}/summary"),
        Value::Null,
        StatusCode::OK,
    )
    .await;
    for field in ["assets", "liabilities", "netWorth"] {
        let total: Decimal = groups
            .iter()
            .map(|group| group[field].as_str().unwrap().parse::<Decimal>().unwrap())
            .sum();
        assert_eq!(
            total,
            summary[field].as_str().unwrap().parse::<Decimal>().unwrap()
        );
    }

    sqlx::query("DELETE FROM households WHERE id IN ($1, $2)")
        .bind(household)
        .bind(other)
        .execute(&db)
        .await
        .unwrap();
    sqlx::query("DELETE FROM institutions WHERE id = ANY($1)")
        .bind(&banks[..])
        .execute(&db)
        .await
        .unwrap();
}

async fn create_household(application: &Router, name: &str) -> Uuid {
    let household = send_json(
        application,
        "POST",
        "/v1/households",
        json!({"name": name, "baseCurrency": "USD", "timezone": "UTC"}),
        StatusCode::CREATED,
    )
    .await;
    household["id"].as_str().unwrap().parse().unwrap()
}

async fn create_account(
    application: &Router,
    household: Uuid,
    bank: Option<Uuid>,
    name: &str,
    kind: &str,
    balance: &str,
) -> String {
    let account = send_json(
        application,
        "POST",
        &format!("/v1/households/{household}/accounts"),
        json!({
            "institutionId": bank, "name": name, "kind": kind, "currency": "USD",
            "initialBalance": balance, "balanceDate": "2025-01-01"
        }),
        StatusCode::CREATED,
    )
    .await;
    account["id"].as_str().unwrap().to_owned()
}

async fn send_json(
    application: &Router,
    method: &str,
    uri: &str,
    body: Value,
    expected_status: StatusCode,
) -> Value {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(if body.is_null() {
            Body::empty()
        } else {
            Body::from(body.to_string())
        })
        .unwrap();
    let response = application.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), expected_status);
    let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
    serde_json::from_slice(&bytes).unwrap_or(Value::Null)
}
