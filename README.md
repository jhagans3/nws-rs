# nws-rs

Small Rust HTTP service that exposes a single endpoint, `GET /weather`, and returns a normalized weather response using the U.S. National Weather Service (NWS) API.

## What this service does
- Accepts latitude/longitude query params.
- Calls NWS `points` API to resolve the location’s `forecastHourly` endpoint.
- Calls the hourly forecast endpoint and reads the first period.
- Returns a compact JSON payload:
  - `forecast`: short text forecast
  - `temperature`: numeric temperature from NWS
  - `temperature_class`: derived classification (`cold`, `moderate`, `hot`, `unknown`)

## Tech stack
- Rust (edition 2024)
- HTTP server: `axum`
- Async runtime: `tokio`
- HTTP client: `reqwest`
- Serialization: `serde`, `serde_json`
- Error handling: `anyhow`
- Test utilities: `axum-test`

## Quick start

### Build
```bash
cargo build
```

### Run
```bash
cargo run
```

Server binds to `127.0.0.1:3000`.

### Example request
```bash
curl "http://127.0.0.1:3000/weather?lat=37.7749&lon=-122.4194"
```

### Example response shape
```json
{
  "forecast": "Mostly Sunny",
  "temperature_class": "moderate",
  "temperature": 67
}
```

## API contract

### `GET /weather`

#### Query parameters
- `lat` (required, `f64`)
- `lon` (required, `f64`)

#### Success response
- HTTP `200`
- JSON:
  - `forecast: string`
  - `temperature_class: "cold" | "moderate" | "hot" | "unknown"`
  - `temperature: integer`

#### Error behavior
- Handler returns a string error body on failure.
- Upstream/network/parse failures in NWS calls are propagated via `anyhow` and mapped to a string response by the route handler.

## Temperature classification logic

Classification uses the unit from NWS (`temperatureUnit`):

- Fahrenheit:
  - `< 50` → `cold`
  - `>= 80` → `hot`
  - otherwise → `moderate`
- Celsius:
  - `< 10` → `cold`
  - `> 24` → `hot`
  - otherwise → `moderate`
- Any other unit → `unknown`

## High-level architecture

Current implementation is a single binary crate, with all application logic in `src/main.rs`.

- `main`
  - Creates an Axum router with one route (`/weather`).
  - Binds a Tokio TCP listener on `127.0.0.1:3000`.
  - Starts serving requests with `axum::serve`.

- `get_weather`
  - Extracts query parameters into `LocationQuery { lat, lon }`.
  - Calls `fetch_nws_weather`.
  - Converts the domain result into `Json<WeatherResponse>` or string error.

- `fetch_nws_weather`
  - Builds a `reqwest::Client` with:
    - custom user-agent
    - 5-second timeout
  - Calls `https://api.weather.gov/points/{lat},{lon}`.
  - Extracts `properties.forecastHourly`.
  - Calls that hourly URL.
  - Reads `properties.periods[0]` and maps data into `WeatherResponse`.

## Project layout
```text
.
├── Cargo.toml
└── src/
    └── main.rs
```

## Development commands

### Run tests
```bash
cargo test
```

### Run a single test
```bash
cargo test test_weather::test_get_weather -- --exact
```

### Format check
```bash
cargo fmt --all -- --check
```

### Lint
```bash
cargo clippy --all-targets --all-features
```

## Testing notes
- Tests use `axum-test::TestServer` with the in-process router.
- The current integration-style test triggers real NWS requests through handler logic, so test reliability depends on network and upstream API availability.

## Dependency note
- `rovo` is declared in `Cargo.toml` but is not currently used in `src/main.rs`.
