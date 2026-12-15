use ureq::Agent;

use super::config::NETWORK_TIMEOUT_LIMIT;

pub fn agent() -> Agent {
    Agent::config_builder()
        .timeout_connect(Some(NETWORK_TIMEOUT_LIMIT))
        .timeout_recv_response(Some(NETWORK_TIMEOUT_LIMIT))
        .build()
        .into()
}
