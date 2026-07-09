use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, Deserialize)]
pub struct RateRequest {
    pub from_zip: String,
    pub from_country: String,
    pub to_zip: String,
    pub to_country: String,
    pub weight_oz: f64,
    pub length_in: f64,
    pub width_in: f64,
    pub height_in: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct CarrierRate {
    pub carrier: String,
    pub service: String,
    pub rate: f64,
    pub currency: String,
    pub delivery_days: Option<i32>,
}

#[derive(Debug, Error)]
pub enum CarrierError {
    #[error("request to {0} timed out")]
    Timeout(String),
    #[error("{0} request failed: {1}")]
    RequestFailed(String, String),
    #[error("{0} returned unparseable response: {1}")]
    ParseError(String, String),
}

#[async_trait]
pub trait Carrier: Send + Sync {
    fn name(&self) -> &'static str;
    async fn get_rates(&self, req: &RateRequest) -> Result<Vec<CarrierRate>, CarrierError>;
}

#[async_trait]
impl<T: Carrier + ?Sized> Carrier for std::sync::Arc<T> {
    fn name(&self) -> &'static str {
        (**self).name()
    }
    async fn get_rates(&self, req: &RateRequest) -> Result<Vec<CarrierRate>, CarrierError> {
        (**self).get_rates(req).await
    }
}
