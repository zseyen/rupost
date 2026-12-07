#[allow(dead_code)]
mod common;

#[path = "history_report_suite/history_cli_test.rs"]
mod history_cli_test;
#[path = "history_report_suite/history_concurrency_test.rs"]
mod history_concurrency_test;
#[path = "history_report_suite/html_report_integration_test.rs"]
mod html_report_integration_test;
#[path = "history_report_suite/incident_bundle_test.rs"]
mod incident_bundle_test;
#[path = "history_report_suite/junit_schema_test.rs"]
mod junit_schema_test;
#[path = "history_report_suite/report_schema_test.rs"]
mod report_schema_test;
#[path = "history_report_suite/snapshot_contract_test.rs"]
mod snapshot_contract_test;
#[path = "history_report_suite/snapshot_replay_test.rs"]
mod snapshot_replay_test;
