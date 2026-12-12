use chrono::Utc;
use sqlx::PgPool;

use super::*;

async fn setup() -> (PgPool, Router) {
    dotenvy::dotenv().ok();
    let db = PgPoolOptions::new()
        .max_connections(2)
        .connect(&env::var("TEST_DATABASE_URL").expect("isolated TEST_DATABASE_URL is required"))
        .await
        .unwrap();
    sqlx::migrate!().run(&db).await.unwrap();
    let application = app::build(db.clone());
    (db, application)
}

async fn get(app: &Router, path: &str) -> Value {
    send_json(app, "GET", path, Value::Null, StatusCode::OK).await
}

fn assert_point(point: &Value, date: &str, assets: &str, liabilities: &str, net: &str) {
    assert_eq!(point["date"], date);
    assert_eq!(point["missingAccountCount"], 0);
    for (field, expected) in [
        ("assets", assets),
        ("liabilities", liabilities),
        ("netWorth", net),
    ] {
        assert_eq!(
            point[field].as_str().unwrap().parse::<Decimal>().unwrap(),
            expected.parse::<Decimal>().unwrap(),
            "{date} {field}"
        );
    }
}

#[tokio::test]
#[ignore = "requires an isolated PostgreSQL test database"]
async fn history_uses_local_today_and_inclusive_calendar_limits() {
    let (db, app) = setup().await;
    let missing = send_json(
        &app,
        "GET",
        &format!(
            "/v1/households/{}/net-worth/history?dateFrom=2024-01-01&dateTo=2024-01-01&granularity=day",
            Uuid::now_v7()
        ),
        Value::Null,
        StatusCode::NOT_FOUND,
    )
    .await;
    assert_eq!(missing["code"], "household_not_found");

    // Choose a zone whose local date differs from UTC, away from local midnight.
    let now = Utc::now();
    let east = chrono_tz::Pacific::Kiritimati;
    let zone = if now.with_timezone(&east).date_naive() > now.date_naive() {
        east
    } else {
        chrono_tz::Etc::GMTPlus12
    };
    let household = send_json(
        &app,
        "POST",
        "/v1/households",
        json!({"name":"Local time", "baseCurrency":"EUR", "timezone":zone.name()}),
        StatusCode::CREATED,
    )
    .await;
    let id = household["id"].as_str().unwrap();
    let path = format!("/v1/households/{id}/net-worth/history");
    let today = now.with_timezone(&zone).date_naive();
    let tomorrow = today.succ_opt().unwrap();
    let current = get(
        &app,
        &format!("{path}?dateFrom={today}&dateTo={today}&granularity=month"),
    )
    .await;
    assert_eq!(current["currency"], "EUR");
    assert_eq!(current["timezone"], zone.name());
    assert_eq!(current["dateFrom"], today.to_string());
    assert_eq!(current["dateTo"], today.to_string());
    assert_eq!(current["granularity"], "month");
    assert_eq!(current["complete"], true);
    assert_eq!(current["points"].as_array().unwrap().len(), 1);
    assert_point(&current["points"][0], &today.to_string(), "0", "0", "0");

    for (from, pointer) in [(today, "#/dateTo"), (tomorrow, "#/dateFrom")] {
        let problem = send_json(
            &app,
            "GET",
            &format!("{path}?dateFrom={from}&dateTo={tomorrow}&granularity=day"),
            Value::Null,
            StatusCode::UNPROCESSABLE_ENTITY,
        )
        .await;
        assert_eq!(problem["code"], "validation_error");
        assert_eq!(problem["errors"][0]["location"], "query");
        assert_eq!(problem["errors"][0]["pointer"], pointer);
        assert_eq!(problem["errors"][0]["code"], "date_in_future");
    }
    for (from, to, granularity, count) in [
        ("2024-01-01", "2024-12-31", "day", 366),
        ("2015-01-31", "2024-12-01", "month", 120),
    ] {
        let report = get(
            &app,
            &format!("{path}?dateFrom={from}&dateTo={to}&granularity={granularity}"),
        )
        .await;
        let points = report["points"].as_array().unwrap();
        assert_eq!(points.len(), count);
        assert_eq!(points[0]["date"], from);
        assert_eq!(points[count - 1]["date"], to);
    }
    sqlx::query("DELETE FROM households WHERE id = $1::uuid")
        .bind(id)
        .execute(&db)
        .await
        .unwrap();
}

#[tokio::test]
#[ignore = "requires an isolated PostgreSQL test database"]
async fn history_replays_corrections_transit_and_archived_accounts_in_one_household() {
    let (db, app) = setup().await;
    let home = create_household(&app, "History").await;
    let other = create_household(&app, "Other").await;
    create_account(&app, other, None, "Excluded", "cash", "9000").await;
    let checking = create_account(&app, home, None, "Checking", "checking", "1000").await;
    let loan = create_account(&app, home, None, "Loan", "loan", "300").await;
    let base = format!("/v1/households/{home}");
    let path = format!("{base}/net-worth/history");
    let daily = format!("{path}?dateFrom=2025-01-01&dateTo=2025-01-06&granularity=day");
    let before = get(
        &app,
        &format!("{path}?dateFrom=2024-12-30&dateTo=2024-12-31&granularity=day"),
    )
    .await;
    assert_eq!(before["complete"], false);
    assert_eq!(before["points"].as_array().unwrap().len(), 2);
    assert_eq!(
        before["points"][0],
        json!({"date":"2024-12-30", "missingAccountCount":2,
               "assets":null, "liabilities":null, "netWorth":null})
    );

    let transfer = send_json(
        &app,
        "POST",
        &format!("{base}/transfers"),
        json!({
            "amount":"100",
            "source":{"accountId":checking, "bookingDate":"2025-01-02", "label":"Payment"},
            "destination":{"accountId":loan, "bookingDate":"2025-01-04", "label":"Received"}
        }),
        StatusCode::CREATED,
    )
    .await;
    let transfer_path = format!("{base}/transfers/{}", transfer["id"].as_str().unwrap());
    let expense = send_json(
        &app,
        "POST",
        &format!("{base}/transactions"),
        json!({"accountId":loan, "bookingDate":"2025-01-05", "label":"Fee",
               "amount":"20.0001", "nature":"expense", "effect":"standard"}),
        StatusCode::CREATED,
    )
    .await;
    let expense_path = format!("{base}/transactions/{}", expense["id"].as_str().unwrap());
    let balances = format!("{base}/accounts/{loan}/balances");
    let snapshot = send_json(
        &app,
        "POST",
        &balances,
        json!({"balanceDate":"2025-01-06","amount":"215","source":"reconciliation"}),
        StatusCode::CREATED,
    )
    .await;
    let report = get(&app, &daily).await;
    assert_eq!(report["complete"], true);
    let points = &report["points"];
    assert_point(&points[0], "2025-01-01", "1000", "300", "700");
    assert_point(&points[1], "2025-01-02", "1000", "300", "700");
    assert_point(&points[3], "2025-01-04", "900", "200", "700");
    assert_point(&points[4], "2025-01-05", "900", "220.0001", "679.9999");
    assert_point(&points[5], "2025-01-06", "900", "215", "685");

    send_json(
        &app,
        "PATCH",
        &expense_path,
        json!({"amount":"10"}),
        StatusCode::OK,
    )
    .await;
    let corrected = get(&app, &daily).await;
    assert_point(&corrected["points"][4], "2025-01-05", "900", "210", "690");
    assert_eq!(corrected["points"][5], points[5]);
    send_json(
        &app,
        "DELETE",
        &expense_path,
        Value::Null,
        StatusCode::NO_CONTENT,
    )
    .await;
    send_json(
        &app,
        "PATCH",
        &format!("{balances}/{}", snapshot["id"].as_str().unwrap()),
        json!({"balanceDate":"2025-01-07","amount":"0"}),
        StatusCode::OK,
    )
    .await;
    let moved = get(&app, &daily).await;
    assert_point(&moved["points"][4], "2025-01-05", "900", "200", "700");
    assert_point(&moved["points"][5], "2025-01-06", "900", "200", "700");

    // The opening snapshot already covers the debit. Transit still lasts until credit.
    send_json(
        &app,
        "PATCH",
        &transfer_path,
        json!({"source":{"bookingDate":"2025-01-01"}}),
        StatusCode::OK,
    )
    .await;
    let reconciled = get(&app, &daily).await;
    assert_point(&reconciled["points"][0], "2025-01-01", "1100", "300", "800");
    assert_point(&reconciled["points"][3], "2025-01-04", "1000", "200", "800");

    send_json(
        &app,
        "PATCH",
        &transfer_path,
        json!({"amount":"400", "source":{"bookingDate":"2025-01-04"},
               "destination":{"bookingDate":"2025-01-02"}}),
        StatusCode::OK,
    )
    .await;
    let middle = get(
        &app,
        &format!("{path}?dateFrom=2025-01-03&dateTo=2025-01-03&granularity=day"),
    )
    .await;
    assert_point(&middle["points"][0], "2025-01-03", "1100", "400", "700");
    send_json(
        &app,
        "DELETE",
        &transfer_path,
        Value::Null,
        StatusCode::NO_CONTENT,
    )
    .await;
    let account_path = format!("{base}/accounts/{loan}");
    send_json(
        &app,
        "DELETE",
        &account_path,
        Value::Null,
        StatusCode::NO_CONTENT,
    )
    .await;
    let monthly = format!("{path}?dateFrom=2024-12-15&dateTo=2025-02-10&granularity=month");
    let archived = get(&app, &monthly).await;
    assert_eq!(archived["complete"], false);
    assert_eq!(archived["points"][0]["missingAccountCount"], 2);
    assert_point(&archived["points"][1], "2025-01-31", "1000", "0", "1000");
    assert_point(&archived["points"][2], "2025-02-10", "1000", "0", "1000");
    let deleted = get(&app, &daily).await;
    assert_point(&deleted["points"][2], "2025-01-03", "1000", "300", "700");
    assert_point(&deleted["points"][3], "2025-01-04", "1000", "300", "700");
    send_json(
        &app,
        "POST",
        &format!("{account_path}/restore"),
        Value::Null,
        StatusCode::OK,
    )
    .await;
    assert_eq!(get(&app, &daily).await, deleted);

    sqlx::query("DELETE FROM households WHERE id IN ($1, $2)")
        .bind(home)
        .bind(other)
        .execute(&db)
        .await
        .unwrap();
}
