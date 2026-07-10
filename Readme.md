# rate-shop

A small Rust service that fetches shipping rates from multiple carriers concurrently,
normalizes them into one schema, and stays resilient when a carrier fails or times out.

## What's inside

- **Trait-based carrier abstraction** (`src/carrier.rs`) — every carrier implements the
  same `Carrier` trait, so adding a new one is a new file, not a rewrite.
- **Real integration**: Shippo (sandbox/test mode).
- **Simulated carrier** (`src/carriers/mock.rs`) — lets you trigger failures on demand
  to demo resilience without depending on a real API breaking at the right moment.
- **Concurrency**: all carriers are called at once via `tokio`, each with its own timeout.
- **Circuit breaker** (`src/breaker.rs`): after repeated failures, a carrier is skipped
  for a cooldown period instead of being hammered on every request.
- **/health endpoint**: shows live breaker state per carrier.

## Requirements

- Rust (stable) + Cargo — install via [rustup.rs](https://rustup.rs) if you don't have it
- A free Shippo test token — sign up at [goshippo.com](https://goshippo.com), grab the
  token starting with `shippo_test_...` from your dashboard
- `curl` (and optionally `jq` for prettier output — `brew install jq` / `apt install jq`)

## Setup

```bash
git clone <your-repo-url>
cd rate-shop
export SHIPPO_API_TOKEN="shippo_test_your_token_here"
cargo run
```

Server starts on `http://localhost:3000`. Keep this terminal running and open a second
terminal for the commands below.

## Try it

### 1. Get rates (normal case)

```bash
curl -s -X POST http://localhost:3000/rates \
  -H "Content-Type: application/json" \
  -d '{
    "from_zip": "10001", "from_country": "US",
    "to_zip": "90210", "to_country": "US",
    "weight_oz": 16, "length_in": 10, "width_in": 8, "height_in": 4
  }' | jq
```

Returns rates from Shippo and the simulated carrier, merged and sorted by price.

### 2. Check carrier health

```bash
curl -s http://localhost:3000/health | jq
```

Both carriers should show `"breaker_state": "closed"` (i.e. healthy).

### 3. Simulate a carrier outage

```bash
curl -s -X POST http://localhost:3000/mock/toggle | jq
```

This flips the simulated carrier (`dhl-sim`) into a failing state.

### 4. Confirm the request still succeeds

```bash
curl -s -X POST http://localhost:3000/rates \
  -H "Content-Type: application/json" \
  -d '{
    "from_zip": "10001", "from_country": "US",
    "to_zip": "90210", "to_country": "US",
    "weight_oz": 16, "length_in": 10, "width_in": 8, "height_in": 4
  }' | jq
```

You'll still get Shippo's rate back, plus a `warnings` entry for `dhl-sim`.

### 5. Trip the circuit breaker

Run the same request 2 more times (3 failures total trips the breaker):

```bash
curl -s -X POST http://localhost:3000/rates -H "Content-Type: application/json" -d '{"from_zip":"10001","from_country":"US","to_zip":"90210","to_country":"US","weight_oz":16,"length_in":10,"width_in":8,"height_in":4}' | jq
curl -s -X POST http://localhost:3000/rates -H "Content-Type: application/json" -d '{"from_zip":"10001","from_country":"US","to_zip":"90210","to_country":"US","weight_oz":16,"length_in":10,"width_in":8,"height_in":4}' | jq
```

```bash
curl -s http://localhost:3000/health | jq
```

`dhl-sim` should now show `"breaker_state": "open"` — it's being skipped instead of
retried on every call.

### 6. Restore and recover

```bash
curl -s -X POST http://localhost:3000/mock/toggle | jq   # flip back to healthy
sleep 16                                                   # wait out the cooldown
curl -s -X POST http://localhost:3000/rates -H "Content-Type: application/json" -d '{"from_zip":"10001","from_country":"US","to_zip":"90210","to_country":"US","weight_oz":16,"length_in":10,"width_in":8,"height_in":4}' | jq
curl -s http://localhost:3000/health | jq
```

Breaker should move to `half_open` then back to `closed` after a successful call.

## Config

| Constant | Location | Default | Purpose |
|---|---|---|---|
| `PER_CARRIER_TIMEOUT` | `main.rs` | 5s | Max wait per carrier before treating as failed |
| `BREAKER_FAILURE_THRESHOLD` | `main.rs` | 3 | Consecutive failures before opening the breaker |
| `BREAKER_COOLDOWN` | `main.rs` | 15s | How long a breaker stays open before retrying |

## What's not built (by design, for scope)

- Retry with backoff before the breaker trips
- Real address validation ahead of the rate call
- Async/webhook-based rates for carriers that are slow rather than down
- Persistent breaker state (currently in-memory, resets on restart)

## License

MIT (or update as you prefer)