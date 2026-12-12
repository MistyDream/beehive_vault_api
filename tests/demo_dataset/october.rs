use std::collections::BTreeMap;

use axum::Router;
use beehive_vault_api::features::demo::DEMO_CHECKING_ACCOUNT_ID as CHECKING;
use rust_decimal::Decimal;
use serde_json::Value;

use super::request;

const SAVINGS: &str = "019d9000-0000-7000-8000-000000000016";
const INVESTMENT: &str = "019d9000-0000-7000-8000-000000000017";
const LOAN: &str = "019d9000-0000-7000-8000-000000000018";
const EVERYDAY_BANK: &str = "019d9000-0000-7000-8000-00000000000b";
const INVESTMENT_BANK: &str = "019d9000-0000-7000-8000-00000000000c";

// Category name (None for uncategorized), net amount and number of source transactions.
type Category = (Option<&'static str>, &'static str, usize);
type Operations = BTreeMap<String, Value>;

pub(super) struct Expected {
    income: &'static [Category],
    expenses: &'static [Category],
    income_total: &'static str,
    expense_total: &'static str,
    net_flow: i32,
    checking: i32,
    assets: i32,
    net_worth: i32,
}

pub(super) const BEFORE_IMPORT: Expected = Expected {
    income: &[(Some("Salary"), "2700", 1)],
    expenses: &[
        (Some("Housing"), "800", 1),
        (Some("Groceries"), "220", 2),
        (None, "20", 1),
    ],
    income_total: "2700",
    expense_total: "1040",
    net_flow: 1660,
    checking: 3945,
    assets: 10745,
    net_worth: 1045,
};

pub(super) const AFTER_IMPORT: Expected = Expected {
    income: &[(Some("Salary"), "2700", 1), (None, "75.25", 1)],
    expenses: &[
        (Some("Housing"), "800", 1),
        (Some("Groceries"), "220", 2),
        (None, "60.25", 3),
    ],
    income_total: "2775.25",
    expense_total: "1080.25",
    net_flow: 1695,
    checking: 3980,
    assets: 10780,
    net_worth: 1080,
};

fn money(row: &Value, field: &str) -> Decimal {
    row[field]
        .as_str()
        .and_then(|s| Decimal::from_str_exact(s).ok())
        .unwrap_or_else(|| panic!("2026-10: invalid {field} in {row}"))
}

pub(super) async fn check(app: &Router, household: &str, expected: Expected) {
    let report = request(
        app,
        "GET",
        &format!("{household}/monthly-flows/2026-10"),
        None,
    )
    .await;
    assert_eq!(report["month"], "2026-10");
    assert_eq!(report["dateFrom"], "2026-10-01");
    assert_eq!(report["dateTo"], "2026-10-31");
    assert_eq!(report["currency"], "EUR", "2026-10");

    let count: usize = expected
        .income
        .iter()
        .chain(expected.expenses)
        .map(|c| c.2)
        .sum();
    let mut operations = transactions(app, household, "", count + 2).await;
    let mut net = Decimal::ZERO;
    for (section, nature, categories, total) in [
        ("income", "income", expected.income, expected.income_total),
        (
            "expenses",
            "expense",
            expected.expenses,
            expected.expense_total,
        ),
    ] {
        let rows = report[section]["categories"].as_array().unwrap();
        assert_eq!(rows.len(), categories.len(), "2026-10 {section}: {rows:?}");
        let mut amount = Decimal::ZERO;
        let mut count = 0;
        for &category in categories {
            amount += check_category(app, household, nature, rows, category, &mut operations).await;
            count += category.2;
        }
        assert_eq!(
            amount,
            Decimal::from_str_exact(total).unwrap(),
            "2026-10 {section}"
        );
        assert_eq!(
            money(&report[section], "total"),
            amount,
            "2026-10 {section}"
        );
        assert_eq!(
            report[section]["transactionCount"], count,
            "2026-10 {section}"
        );
        net += if nature == "income" { amount } else { -amount };
    }
    assert_eq!(net, Decimal::from(expected.net_flow), "2026-10 sources");
    assert_eq!(money(&report, "netFlow"), net, "2026-10 net flow");
    check_transfers(&operations, net, expected.checking);
    check_balances(app, household, &expected, net).await;
}

async fn check_category(
    app: &Router,
    household: &str,
    nature: &str,
    rows: &[Value],
    (name, amount, count): Category,
    operations: &mut Operations,
) -> Decimal {
    let context = format!("2026-10 {nature} {}", name.unwrap_or("uncategorized"));
    let category = rows
        .iter()
        .find(|row| row["categoryName"].as_str() == name)
        .unwrap_or_else(|| panic!("missing {context}"));
    let filter = match category.get("categoryId") {
        Some(Value::Null) if name.is_none() => "uncategorized=true".to_owned(),
        Some(Value::String(id)) if name.is_some() => format!("categoryId={id}"),
        _ => panic!("invalid category for {context}: {category}"),
    };
    let query = format!("&nature={nature}&{filter}");
    let sources = transactions(app, household, &query, count).await;
    assert_eq!(category["transactionCount"], sources.len(), "{context}");
    let mut subtotal = Decimal::ZERO;
    let mut refunds = Decimal::ZERO;
    for (id, tx) in sources {
        assert_eq!(operations.remove(&id).as_ref(), Some(&tx), "{context} {id}");
        assert_eq!(tx["operationType"], "transaction", "{context}");
        assert_eq!(tx["account"]["id"], CHECKING, "{context}");
        assert_eq!(tx["nature"], nature, "{context}");
        assert_eq!(tx["category"]["id"], category["categoryId"], "{context}");
        assert_eq!(
            tx["category"]["name"], category["categoryName"],
            "{context}"
        );
        let nominal = money(&tx, "amount");
        assert!(nominal > Decimal::ZERO, "{context} {id}");
        let signed = match tx["effect"].as_str() {
            Some("standard") => nominal,
            Some("reversal") => {
                refunds += nominal;
                -nominal
            }
            _ => panic!("invalid effect for {context} {id}"),
        };
        let economic = if nature == "income" { signed } else { -signed };
        assert_eq!(money(&tx, "economicAmount"), economic, "{context} {id}");
        assert_eq!(money(&tx, "accountAmount"), economic, "{context} {id}");
        subtotal += signed;
    }
    let refund = if name == Some("Groceries") { 40 } else { 0 };
    assert_eq!(refunds, Decimal::from(refund), "{context} refunds");
    assert_eq!(
        subtotal,
        Decimal::from_str_exact(amount).unwrap(),
        "{context}"
    );
    assert_eq!(money(category, "amount"), subtotal, "{context}");
    subtotal
}

// One item per page forces both the refund and the imported expenses across pages.
async fn transactions(app: &Router, household: &str, filter: &str, count: usize) -> Operations {
    let mut operations = BTreeMap::new();
    for page in 1..=count {
        let path = format!(
            "{household}/transactions?dateFrom=2026-10-01&dateTo=2026-10-31{filter}&limit=1&page={page}"
        );
        let mut response = request(app, "GET", &path, None).await;
        assert_eq!(response["total"], count, "{path}");
        assert_eq!(response["page"], page, "{path}");
        assert_eq!(response["limit"], 1, "{path}");
        assert_eq!(response["items"].as_array().unwrap().len(), 1, "{path}");
        let item = response["items"][0].take();
        assert!(
            item["bookingDate"]
                .as_str()
                .unwrap()
                .starts_with("2026-10-"),
            "{path}"
        );
        let id = item["id"].as_str().unwrap().to_owned();
        assert!(operations.insert(id, item).is_none(), "duplicate on {path}");
    }
    operations
}

fn check_transfers(remaining: &Operations, net: Decimal, checking: i32) {
    assert_eq!(remaining.len(), 2, "2026-10 transfers");
    let mut balance = Decimal::from(2985) + net;
    for (account, amount, credit) in [(SAVINGS, 600, 600), (LOAN, 100, -100)] {
        let transfer = remaining
            .values()
            .find(|t| t["destination"]["account"]["id"] == account)
            .unwrap_or_else(|| panic!("2026-10 missing transfer to {account}"));
        assert_eq!(transfer["operationType"], "transfer", "2026-10 {account}");
        assert_eq!(
            transfer["source"]["account"]["id"], CHECKING,
            "2026-10 {account}"
        );
        balance += money(&transfer["source"], "accountAmount");
        assert_eq!(
            money(transfer, "amount"),
            Decimal::from(amount),
            "2026-10 {account}"
        );
        for (leg, signed) in [("source", -amount), ("destination", credit)] {
            assert_eq!(
                transfer[leg]["bookingDate"], "2026-10-20",
                "{account} {leg}"
            );
            assert_eq!(
                money(&transfer[leg], "accountAmount"),
                Decimal::from(signed),
                "2026-10 {account} {leg}"
            );
        }
    }
    assert_eq!(balance, Decimal::from(checking), "2026-10 checking");
}

fn check_accounts(accounts: &Value, checking: i32) {
    let active = accounts["items"].as_array().unwrap();
    assert_eq!(active.len(), 4, "2026-10 active accounts");
    for (id, kind, bank, date, snapshot, closing) in [
        (
            CHECKING,
            "checking",
            EVERYDAY_BANK,
            "2026-08-31",
            2010,
            checking,
        ),
        (SAVINGS, "savings", EVERYDAY_BANK, "2026-09-30", 2900, 3500),
        (
            INVESTMENT,
            "investment",
            INVESTMENT_BANK,
            "2026-10-31",
            3300,
            3300,
        ),
        (LOAN, "loan", EVERYDAY_BANK, "2026-10-31", 9700, 9700),
    ] {
        let account = active
            .iter()
            .find(|a| a["id"] == id)
            .unwrap_or_else(|| panic!("2026-10 missing {kind} {id}"));
        assert_eq!(
            account.get("archivedAt"),
            Some(&Value::Null),
            "2026-10 {kind}"
        );
        assert_eq!(account["kind"], kind, "2026-10 {id}");
        assert_eq!(account["institutionId"], bank, "2026-10 {kind}");
        assert_eq!(account["balanceDate"], date, "{kind}");
        assert_eq!(
            money(account, "latestBalance"),
            Decimal::from(snapshot),
            "{date} {kind}"
        );
        assert_eq!(
            money(account, "calculatedBalance"),
            Decimal::from(closing),
            "2026-10 {kind}"
        );
    }
    for (field, amount) in [
        ("daily", checking),
        ("savings", 6800),
        ("liabilities", 9700),
    ] {
        assert_eq!(
            money(&accounts["totals"], field),
            Decimal::from(amount),
            "2026-10 {field}"
        );
    }
}

fn check_institutions(active: &[Value], groups: &[Value]) {
    assert_eq!(groups.len(), 2, "2026-10 institutions");
    for bank in [EVERYDAY_BANK, INVESTMENT_BANK] {
        let group = groups
            .iter()
            .find(|g| g["institutionId"] == bank)
            .unwrap_or_else(|| panic!("2026-10 missing bank {bank}"));
        let members = group["accounts"].as_array().unwrap();
        let mut assets = Decimal::ZERO;
        let mut debts = Decimal::ZERO;
        let mut count = 0;
        for account in active.iter().filter(|a| a["institutionId"] == bank) {
            let id = &account["id"];
            let member = members
                .iter()
                .find(|m| m["id"] == *id)
                .unwrap_or_else(|| panic!("2026-10 missing {id} at {bank}"));
            let raw = money(account, "calculatedBalance");
            let economic = if account["kind"] == "loan" {
                debts += raw;
                -raw
            } else {
                assets += raw;
                raw
            };
            assert_eq!(member["kind"], account["kind"], "2026-10 {id}");
            assert_eq!(money(member, "calculatedBalance"), raw, "2026-10 {id}");
            assert_eq!(money(member, "economicBalance"), economic, "2026-10 {id}");
            count += 1;
        }
        assert_eq!(members.len(), count, "2026-10 {bank}");
        assert_eq!(money(group, "assets"), assets, "2026-10 {bank}");
        assert_eq!(money(group, "liabilities"), debts, "2026-10 {bank}");
        assert_eq!(money(group, "netWorth"), assets - debts, "2026-10 {bank}");
    }
}

async fn check_balances(app: &Router, household: &str, expected: &Expected, net: Decimal) {
    let accounts = request(
        app,
        "GET",
        &format!("{household}/accounts?status=active"),
        None,
    )
    .await;
    check_accounts(&accounts, expected.checking);
    let breakdown = request(
        app,
        "GET",
        &format!("{household}/net-worth/by-institution"),
        None,
    )
    .await;
    let groups = breakdown["groups"].as_array().unwrap();
    check_institutions(accounts["items"].as_array().unwrap(), groups);

    let summary = request(app, "GET", &format!("{household}/summary"), None).await;
    let history_path = format!(
        "{household}/net-worth/history?dateFrom=2026-09-30&dateTo=2026-10-31&granularity=day"
    );
    let history = request(app, "GET", &history_path, None).await;
    for response in [&breakdown, &summary, &history] {
        assert_eq!(response["currency"], "EUR", "2026-10");
    }
    assert_eq!(history["complete"], true, "2026-10");
    let points = history["points"].as_array().unwrap();
    assert_eq!(points.len(), 32, "2026-09-30 through 2026-10-31");
    let closing = &points[31];
    assert_eq!(closing["date"], "2026-10-31");
    assert_eq!(closing["missingAccountCount"], 0, "2026-10-31");
    for (field, amount) in [
        ("assets", expected.assets),
        ("liabilities", 9700),
        ("netWorth", expected.net_worth),
    ] {
        let total: Decimal = groups.iter().map(|g| money(g, field)).sum();
        assert_eq!(total, Decimal::from(amount), "2026-10 groups {field}");
        assert_eq!(money(&summary, field), total, "2026-10 summary {field}");
        assert_eq!(money(closing, field), total, "2026-10-31 {field}");
    }

    // September closes at 2985 + 2900 + 3000 - 9800. Both transfers are neutral.
    let opening = money(&points[0], "netWorth");
    let before_reconciliation = money(&points[30], "netWorth");
    assert_eq!(points[0]["date"], "2026-09-30");
    assert_eq!(opening, Decimal::from(-915), "2026-09-30");
    for (day, debt) in [(19, 9800), (20, 9700)] {
        let date = format!("2026-10-{day}");
        let point = &points[day];
        assert_eq!(point["date"], date);
        assert_eq!(
            money(point, "liabilities"),
            Decimal::from(debt),
            "{date} loan"
        );
        assert_eq!(
            money(point, "netWorth"),
            Decimal::from(745),
            "{date} transfers"
        );
    }
    // The loan snapshot already includes the payment. Only the investment changes.
    assert_eq!(points[30]["date"], "2026-10-30");
    assert_eq!(before_reconciliation, opening + net, "2026-10-30");
    assert_eq!(
        money(&points[30], "liabilities"),
        Decimal::from(9700),
        "2026-10-30 loan"
    );
    let change = money(closing, "netWorth") - opening;
    assert_eq!(change - net, Decimal::from(300), "2026-10-31 investment");
}
