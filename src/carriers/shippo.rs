use async_trait::async_trait;
use serde_json::json;

use crate::carrier::{Carrier, CarrierError, CarrierRate, RateRequest};

pub struct ShippoCarrier {
    api_token: String,
    client: reqwest::Client,
}

impl ShippoCarrier {
    pub fn new(api_token: String) -> Self {
        Self {
            api_token,
            client: reqwest::Client::new(),
        }
    }
}

#[async_trait]
impl Carrier for ShippoCarrier {
    fn name(&self) -> &'static str {
        "shippo"
    }

    async fn get_rates(&self, req: &RateRequest) -> Result<Vec<CarrierRate>, CarrierError> {
        let name = self.name();

        let body = json!({
            "address_from": { "zip": req.from_zip, "country": req.from_country },
            "address_to": { "zip": req.to_zip, "country": req.to_country },
            "parcels": [{
                "weight": (req.weight_oz / 16.0).to_string(), // Shippo wants lb by default
                "mass_unit": "lb",
                "length": req.length_in.to_string(),
                "width": req.width_in.to_string(),
                "height": req.height_in.to_string(),
                "distance_unit": "in",
            }],
            "async": false
        });

        let resp = self
            .client
            .post("https://api.goshippo.com/shipments/")
            .header("Authorization", format!("ShippoToken {}", self.api_token))
            .json(&body)
            .send()
            .await
            .map_err(|e| {
                if e.is_timeout() {
                    CarrierError::Timeout(name.to_string())
                } else {
                    CarrierError::RequestFailed(name.to_string(), e.to_string())
                }
            })?;

        let status = resp.status();
        let text = resp
            .text()
            .await
            .map_err(|e| CarrierError::RequestFailed(name.to_string(), e.to_string()))?;

        if !status.is_success() {
            return Err(CarrierError::RequestFailed(name.to_string(), text));
        }

        let parsed: serde_json::Value = serde_json::from_str(&text)
            .map_err(|e| CarrierError::ParseError(name.to_string(), e.to_string()))?;

        let rates = parsed
            .get("rates")
            .and_then(|r| r.as_array())
            .ok_or_else(|| {
                CarrierError::ParseError(name.to_string(), "missing rates array".into())
            })?;

        let mut out = Vec::new();
        for r in rates {
            let rate_val = r
                .get("amount")
                .and_then(|v| v.as_str())
                .and_then(|s| s.parse::<f64>().ok());
            let (Some(rate), Some(service), Some(currency), Some(provider)) = (
                rate_val,
                r.get("servicelevel")
                    .and_then(|s| s.get("name"))
                    .and_then(|v| v.as_str()),
                r.get("currency").and_then(|v| v.as_str()),
                r.get("provider").and_then(|v| v.as_str()),
            ) else {
                continue;
            };

            let delivery_days = r
                .get("estimated_days")
                .and_then(|v| v.as_i64())
                .map(|d| d as i32);

            out.push(CarrierRate {
                carrier: provider.to_string(),
                service: service.to_string(),
                rate,
                currency: currency.to_string(),
                delivery_days,
            });
        }

        Ok(out)
    }
}