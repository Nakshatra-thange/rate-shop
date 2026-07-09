use async_trait::async_trait;
use serde_json::json;

use crate::carrier::{Carrier, CarrierError, CarrierRate, RateRequest};

pub struct EasyPostCarrier {
    api_key: String,
    client: reqwest::Client,
}

impl EasyPostCarrier {
    pub fn new(api_key: String) -> Self {
        Self {
            api_key,
            client: reqwest::Client::new(),
        }
    }
}

#[async_trait]
impl Carrier for EasyPostCarrier {
    fn name(&self) -> &'static str {
        "easypost"
    }

    async fn get_rates(&self, req: &RateRequest) -> Result<Vec<CarrierRate>, CarrierError> {
        let name = self.name();

        // EasyPost wants a shipment object; it returns rates across
        // whichever real carriers are enabled on the account.
        let body = json!({
            "shipment": {
                "from_address": {
                    "zip": req.from_zip,
                    "country": req.from_country,
                },
                "to_address": {
                    "zip": req.to_zip,
                    "country": req.to_country,
                },
                "parcel": {
                    "weight": req.weight_oz,
                    "length": req.length_in,
                    "width": req.width_in,
                    "height": req.height_in,
                }
            }
        });

        let resp = self
            .client
            .post("https://api.easypost.com/v2/shipments")
            .basic_auth(&self.api_key, Some(""))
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
                .get("rate")
                .and_then(|v| v.as_str())
                .and_then(|s| s.parse::<f64>().ok());
            let (Some(rate), Some(service), Some(currency), Some(carrier)) = (
                rate_val,
                r.get("service").and_then(|v| v.as_str()),
                r.get("currency").and_then(|v| v.as_str()),
                r.get("carrier").and_then(|v| v.as_str()),
            ) else {
                continue; 
            };

            let delivery_days = r
                .get("delivery_days")
                .and_then(|v| v.as_i64())
                .map(|d| d as i32);

            out.push(CarrierRate {
                carrier: carrier.to_string(),
                service: service.to_string(),
                rate,
                currency: currency.to_string(),
                delivery_days,
            });
        }

        Ok(out)
    }
}