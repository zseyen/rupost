#[allow(dead_code)]
mod common;

#[path = "runner_suite/batch_testing_test.rs"]
mod batch_testing_test;
#[path = "runner_suite/capture_integration_test.rs"]
mod capture_integration_test;
#[path = "runner_suite/contract_drift_test.rs"]
mod contract_drift_test;
#[path = "runner_suite/cookie_isolation_test.rs"]
mod cookie_isolation_test;
#[path = "runner_suite/cookie_persistence_test.rs"]
mod cookie_persistence_test;
#[path = "runner_suite/cookie_test.rs"]
mod cookie_test;
#[path = "runner_suite/debug_on_failure_test.rs"]
mod debug_on_failure_test;
#[path = "runner_suite/error_test.rs"]
mod error_test;
#[path = "runner_suite/markdown_integration_test.rs"]
mod markdown_integration_test;
#[path = "runner_suite/no_history_test.rs"]
mod no_history_test;
#[cfg(unix)]
#[path = "runner_suite/on_failure_test.rs"]
mod on_failure_test;
#[path = "runner_suite/preflight_and_seed_test.rs"]
mod preflight_and_seed_test;
#[path = "runner_suite/query_params_test.rs"]
mod query_params_test;
#[path = "runner_suite/replay_contract_test.rs"]
mod replay_contract_test;
#[path = "runner_suite/response_body_cap_test.rs"]
mod response_body_cap_test;
#[path = "runner_suite/scenarios_integration_test.rs"]
mod scenarios_integration_test;
#[path = "runner_suite/single_request_test.rs"]
mod single_request_test;
#[path = "runner_suite/source_location_test.rs"]
mod source_location_test;
#[path = "runner_suite/standalone_portable_test.rs"]
mod standalone_portable_test;
#[path = "runner_suite/timing_diagnostics_test.rs"]
mod timing_diagnostics_test;
#[path = "runner_suite/var_state_test.rs"]
mod var_state_test;
