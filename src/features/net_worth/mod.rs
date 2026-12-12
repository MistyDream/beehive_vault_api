mod domain;
mod handlers;
mod history;
mod repository;
mod service;

use axum::{Router, routing::get};

use crate::{database::Database, features::accounts::AccountRepository};

use repository::HistoryRepository;
use service::NetWorthService;

#[derive(Clone)]
pub(crate) struct NetWorthModule {
    service: NetWorthService,
}

pub(crate) fn configure(database: Database) -> NetWorthModule {
    let account_repository = AccountRepository::new(database.clone());
    let service = NetWorthService::new(account_repository, HistoryRepository::new(database));

    NetWorthModule { service }
}

pub(crate) fn routes(module: NetWorthModule) -> Router {
    Router::new()
        .route("/households/{household_id}/summary", get(handlers::summary))
        .route(
            "/households/{household_id}/net-worth/by-institution",
            get(handlers::by_institution),
        )
        .route(
            "/households/{household_id}/net-worth/history",
            get(handlers::history),
        )
        .with_state(module)
}
