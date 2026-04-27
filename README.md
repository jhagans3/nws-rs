# nws-rs

Rust HTTP service that fetches weather from the U.S. National Weather Service (NWS) API.

The service supports:
- direct weather lookup by latitude/longitude
- storing named cities in memory
- weather lookup by stored city name

## What this service does
- `GET /weather?lat=<f64>&lon=<f64>` fetches weather for explicit coordinates.
- `PUT /city/{name}` stores coordinates for a city name in an in-memory map.
- `GET /weather/{city}` fetches weather for a previously stored city.
- Weather responses are normalized to:
  - `forecast`
  - `temperature`
  - `temperature_class` (`cold`, `moderate`, `hot`, `unknown`)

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

Server listens on the loopback interface, port `3000`.

### Example requests
Store a city:
```bash
curl -X PUT "http://127.0.0.1:3000/city/portland" \
  -H "content-type: application/json" \
  -d '{"lat":45.523062,"lon":-122.676482}'
```

Get weather by coordinates:
```bash
curl "http://127.0.0.1:3000/weather?lat=37.7749&lon=-122.4194"
```

Get weather by city name:
```bash
curl "http://127.0.0.1:3000/weather/portland"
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
Gets weather for coordinates passed as query params.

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
- On failure, handler returns an error string body.
- Upstream/network/parse failures in NWS calls are propagated via `anyhow` and mapped to a string response by the route handler.

### `PUT /city/{name}`
Stores coordinates for a city in memory.

#### Path parameters
- `name` (required, string; stored case-insensitively by converting to lowercase)

#### Request body
```json
{
  "lat": 45.523062,
  "lon": -122.676482
}
```

#### Success response
- HTTP `200`
- JSON string message:
  - `"Stored coordinates for <name>"`

### `GET /weather/{city}`
Gets weather using coordinates previously stored for `{city}`.

#### Path parameters
- `city` (required, string; lookup is case-insensitive)

#### Success response
- HTTP `200`
- JSON weather payload (same shape as `GET /weather`)

#### Error behavior
- If city is missing from in-memory state, returns error string (`City '<name>' not found`), mapped by Axum to a `404` response in current implementation.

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
  - Initializes shared app state (`AppState`) containing an `RwLock<HashMap<String, LocationQuery>>` for city storage.
  - Creates an Axum router with three routes:
    - `GET /weather`
    - `GET /weather/{city}`
    - `PUT /city/{name}`
  - Binds a Tokio TCP listener on loopback port `3000`.
  - Starts serving requests with `axum::serve`.

- `put_city`
  - Extracts `{name}` from path and `LocationQuery` from JSON body.
  - Stores city coordinates in shared state under a lowercase key.
  - Returns a confirmation message.

- `get_weather`
  - Extracts query parameters into `LocationQuery { lat, lon }`.
  - Calls `fetch_nws_weather`.
  - Converts the domain result into `Json<WeatherResponse>` or string error.

- `get_weather_by_city`
  - Looks up `{city}` in shared state (lowercase key).
  - If found, calls `fetch_nws_weather` with stored coordinates.
  - If missing, returns `Err(String)` which currently maps to `400`.

- `fetch_nws_weather`
  - Builds a `reqwest::Client` with:
    - custom user-agent
    - 5-second timeout
  - Calls `https://api.weather.gov/points/{lat},{lon}`.
  - Extracts `properties.forecastHourly`.
  - Calls that hourly URL.
  - Reads `properties.periods[0]` and maps data into `WeatherResponse`.

### Core Architecture

This `main.rs` file implements a Rust web server using the **Axum** framework that proxies the National Weather Service (NWS) API and manages an in-memory database of city coordinates.

1.  **State Management (`AppState`)**:
    *   It uses a `HashMap` wrapped in a `RwLock` and `Arc`. This allows thread-safe, concurrent access to a "database" of cities. `RwLock` allows many readers at once but only one writer.

2.  **API Endpoints**:
    *   `GET /weather`: Fetches weather based on `lat` and `lon` query parameters.
    *   `PUT /city/{name}`: Stores a city's coordinates in the internal state.
    *   `GET /weather/{city}`: Looks up a city's coordinates from the state and then fetches its weather from the NWS.

### Key Components

*   **`fetch_nws_weather`**: The engine of the app. It performs a two-step process required by the NWS:
    1.  Hits the `/points` endpoint to convert coordinates into a specific forecast URL.
    2.  Hits that specific URL to get the actual weather data.
    3.  Categorizes the temperature (e.g., "hot", "cold", "moderate").

*   **Handlers**:
    *   `put_city`: Uses `Path` and `Json` extractors to receive data and updates the shared `HashMap`.
    *   `get_weather_by_city`: Demonstrates error handling in Axum by returning a `Result` where the error is a tuple of `(StatusCode, String)`. This ensures a `404` is returned if a city is missing.

*   **Type Safety**:
    *   The code uses `serde` to automatically convert JSON requests into Rust structs (`LocationQuery`) and back into JSON responses (`WeatherResponse`).

### Testing
The file includes an integrated test suite using `axum_test`. It spins up a `TestServer` to verify:
*   Direct weather fetching by coordinates.
*   The full workflow of storing a city and then requesting its weather.
*   Proper error responses (404) for unknown cities.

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

Other targeted tests:
```bash
cargo test test_weather::test_city_workflow -- --exact
cargo test test_weather::test_city_not_found -- --exact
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
- Weather tests trigger real NWS requests through handler logic, so reliability depends on network and upstream API availability.
- `test_city_workflow` validates storing a city and then fetching its weather.
- `test_city_not_found` validates missing-city behavior (`400` in current Axum error mapping).

## Dependency note
- `rovo` is declared in `Cargo.toml` but is not currently used in `src/main.rs`.
