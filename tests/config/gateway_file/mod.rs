use super::*;

fn write_gateway_config(layout: &a2amx::layout::Layout, body: &str) {
    fs::write(layout.gateway_config(), body).unwrap();
    fs::set_permissions(layout.gateway_config(), fs::Permissions::from_mode(0o600)).unwrap();
}

mod bot_policy;
mod load_and_show;
mod provider_and_workspace;
mod template;
