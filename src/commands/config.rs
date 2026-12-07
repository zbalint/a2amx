use crate::config::ClientOverrides;
use crate::terminal::write_stdout;
use anyhow::{Context, anyhow};
use std::path::PathBuf;

pub(super) async fn run_config_show(
    home: PathBuf,
    client_overrides: ClientOverrides,
) -> anyhow::Result<()> {
    let env_value = match std::env::var("A2AMX_OWNER_AWAY_SECS") {
        Ok(value) => Some(
            value
                .parse::<u64>()
                .with_context(|| "A2AMX_OWNER_AWAY_SECS must be an integer")?,
        ),
        Err(std::env::VarError::NotPresent) => None,
        Err(error) => return Err(anyhow!("cannot read A2AMX_OWNER_AWAY_SECS: {error}")),
    };
    let layout = crate::layout::Layout::new(home);
    let output = tokio::task::spawn_blocking(move || {
        let mut output = crate::config::show_daemon(&layout, env_value)?;
        output.push('\n');
        output.push_str(&crate::config::show_gateway(&layout)?);
        output.push('\n');
        output.push_str(&crate::config::show_client(&layout, &client_overrides)?);
        Ok::<_, anyhow::Error>(output)
    })
    .await??;
    write_stdout(output.into_bytes()).await
}
