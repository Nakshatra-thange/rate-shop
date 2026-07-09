use async_trait::async_trait;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use crate::carrier::{Carrier, CarrierError, CarrierRate, RateRequest};

pub struct MockCarrier {
    name: &'static str,
    pub failing: AtomicBool,
    pub delay_ms: AtomicU64,
}

impl MockCarrier {
    pub fn new(name: &'static str) -> Self {
        Self {
            name,
            failing: AtomicBool::new(false),
            delay_ms: AtomicU64::new(100),
        }
    }
}

#[async_trait]
impl Carrier for MockCarrier {
    fn name(&self) -> &'static str {
        self.name
    }

    async fn get_rates(&self, _req: &RateRequest) -> Result<Vec<CarrierRate>, CarrierError> {
        let delay = self.delay_ms.load(Ordering::Relaxed);
        tokio::time::sleep(Duration::from_millis(delay)).await;

        if self.failing.load(Ordering::Relaxed) {
            return Err(CarrierError::RequestFailed(
                self.name.to_string(),
                "simulated outage".to_string(),
            ));
        }

        Ok(vec![CarrierRate {
            carrier: self.name.to_string(),
            service: "Ground".to_string(),
            rate: 12.40,
            currency: "USD".to_string(),
            delivery_days: Some(3),
        }])
    }
}