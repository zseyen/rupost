#[allow(dead_code)]
mod common;

#[path = "cli_suite/ast_command_test.rs"]
mod ast_command_test;
#[path = "cli_suite/ast_exit_code_test.rs"]
mod ast_exit_code_test;
#[path = "cli_suite/auto_routing_test.rs"]
mod auto_routing_test;
#[path = "cli_suite/binary_contract_test.rs"]
mod binary_contract_test;
#[path = "cli_suite/binary_output_golden_test.rs"]
mod binary_output_golden_test;
#[path = "cli_suite/cli_plugin_route_test.rs"]
mod cli_plugin_route_test;
#[path = "cli_suite/diagnose_integration_test.rs"]
mod diagnose_integration_test;
#[path = "cli_suite/export_integration_test.rs"]
mod export_integration_test;
#[path = "cli_suite/generate_integration_test.rs"]
mod generate_integration_test;
#[path = "cli_suite/generator_keep_credentials_test.rs"]
mod generator_keep_credentials_test;
#[path = "cli_suite/import_curl_test.rs"]
mod import_curl_test;
#[path = "cli_suite/mock_integration_test.rs"]
mod mock_integration_test;
#[path = "cli_suite/signal_interrupt_test.rs"]
mod signal_interrupt_test;
#[path = "cli_suite/template_test.rs"]
mod template_test;
#[path = "cli_suite/user_agent_test.rs"]
mod user_agent_test;
