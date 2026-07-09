mod breaker;
mod carrier;
mod carriers;

use axum::{
    Json, Router,
    extract::State,
    routing::{get, post},
};
use futures::future::join_all;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use breaker::CircuitBreaker;
use carrier::{Carrier, CarrierRate, RateRequest};
use carriers::{easypost::EasyPostCarrier, mock::MockCarrier, shippo::ShippoCarrier};

const PER_CARRIER_TIMEOUT: Duration = Duration::from_secs(5);
const BREAKER_FAILURE_THRESHOLD: u32 = 3;
const BREAKER_COOLDOWN: Duration = Duration::from_secs(15);

#[derive(Clone)]
struct AppState {
    carriers: Arc<Vec<(Box<dyn Carrier>, Arc<CircuitBreaker>)>>,
    mock: Arc<MockCarrier>,
}

#[derive(serde::Serialize)]
struct RatesResponse {
    rates: Vec<CarrierRate>,
    warnings: Vec<String>,
}

#[derive(serde::Serialize)]
struct CarrierHealth {
    carrier: String,
    breaker_state: String,
}

async fn get_rates(
    State(state): State<AppState>,
    Json(req): Json<RateRequest>,
) -> Json<RatesResponse> {
    let futures = state.carriers.iter().map(|(carrier, breaker)| {
        let carrier_name = carrier.name();
        let req = req.clone();
        async move {
            if !breaker.allow_request() {
                return Err((carrier_name, "circuit open — skipping".to_string()));
            }
            match tokio::time::timeout(PER_CARRIER_TIMEOUT, carrier.get_rates(&req)).await {
                Ok(Ok(rates)) => {
                    breaker.record_success();
                    Ok(rates)
                }
                Ok(Err(e)) => {
                    breaker.record_failure();
                    Err((carrier_name, e.to_string()))
                }
                Err(_) => {
                    breaker.record_failure();
                    Err((carrier_name, "timed out".to_string()))
                }
            }
        }
    });

    let results = join_all(futures).await;
    let mut rates = Vec::new();
    let mut warnings = Vec::new();
    for result in results {
        match result {
            Ok(mut r) => rates.append(&mut r),
            Err((name, msg)) => {
                tracing::warn!("{name}: {msg}");
                warnings.push(format!("{name}: {msg}"));
            }
        }
    }
    rates.sort_by(|a, b| a.rate.total_cmp(&b.rate));
    Json(RatesResponse { rates, warnings })
}

async fn health(State(state): State<AppState>) -> Json<Vec<CarrierHealth>> {
    let statuses = state
        .carriers
        .iter()
        .map(|(carrier, breaker)| CarrierHealth {
            carrier: carrier.name().to_string(),
            breaker_state: breaker.status().to_string(),
        })
        .collect();
    Json(statuses)
}

async fn toggle_mock(State(state): State<AppState>) -> Json<serde_json::Value> {
    let current = state.mock.failing.load(Ordering::Relaxed);
    state.mock.failing.store(!current, Ordering::Relaxed);
    Json(serde_json::json!({ "failing": !current }))
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt::init();

    let shippo_token = std::env::var("SHIPPO_API_TOKEN").expect("set SHIPPO_API_TOKEN");

    let mock = Arc::new(MockCarrier::new("dhl-sim"));

    let mut carriers: Vec<(Box<dyn Carrier>, Arc<CircuitBreaker>)> = vec![
        (
            Box::new(ShippoCarrier::new(shippo_token)),
            Arc::new(CircuitBreaker::new(
                BREAKER_FAILURE_THRESHOLD,
                BREAKER_COOLDOWN,
            )),
        ),
        (
            Box::new(Arc::clone(&mock)),
            Arc::new(CircuitBreaker::new(
                BREAKER_FAILURE_THRESHOLD,
                BREAKER_COOLDOWN,
            )),
        ),
    ];

    if let Ok(easypost_key) = std::env::var("EASYPOST_API_KEY") {
        carriers.push((
            Box::new(EasyPostCarrier::new(easypost_key)),
            Arc::new(CircuitBreaker::new(
                BREAKER_FAILURE_THRESHOLD,
                BREAKER_COOLDOWN,
            )),
        ));
    }

    let state = AppState {
        carriers: Arc::new(carriers),
        mock,
    };

    let app = Router::new()
        .route("/rates", post(get_rates))
        .route("/health", get(health))
        .route("/mock/toggle", post(toggle_mock))
        .with_state(state);

    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await.unwrap();
    tracing::info!("listening on 0.0.0.0:3000");
    axum::serve(listener, app).await.unwrap();
}
