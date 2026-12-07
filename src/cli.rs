//! Command-line shape.

use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};

use crate::harness::{Deliver, Harness};
use crate::prefix::parse_prefix;

#[derive(Debug, Parser)]
#[command(name = "a2amx", version = crate::VERSION)]
pub struct Cli {
    /// a2amx directory. Defaults to A2AMX_HOME, else $HOME/.a2amx.
    #[arg(long, global = true, env = "A2AMX_HOME")]
    pub home: Option<PathBuf>,

    /// Prefix key used by an attached client. Defaults to client.toml, then C-b.
    #[arg(
        long,
        global = true,
        env = "A2AMX_PREFIX",
        value_parser = parse_prefix
    )]
    pub prefix: Option<u8>,
    /// Seconds without owner input before an interactive attachment becomes a viewer.
    /// Defaults to client.toml, then 300 seconds.
    #[arg(long, global = true, env = "A2AMX_VIEWER_AFTER")]
    pub viewer_after: Option<u64>,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, clap::Args)]
#[group(skip)]
pub struct ConfineFlags {
    #[arg(long = "confine-write")]
    pub confine_write: Vec<String>,
    #[arg(long = "confine-hide")]
    pub confine_hide: Vec<String>,
    #[arg(long = "confine-unhide")]
    pub confine_unhide: Vec<String>,
    /// Set to false to show the optional home credential locations that are hidden by default.
    #[arg(long = "confine-default-hides", value_name = "BOOL")]
    pub confine_default_hides: Option<bool>,
    /// Grant a named capability to a confined session; repeatable.
    #[arg(long = "confine-grant")]
    pub confine_grant: Vec<String>,
    /// Return a credential environment variable to the confined session; repeatable.
    #[arg(long = "confine-keep-env")]
    pub confine_keep_env: Vec<String>,
}

#[derive(Debug, Subcommand)]
// The parsed command line is built once at startup; boxing `New` would only add indirection.
#[allow(clippy::large_enum_variant)]
pub enum Command {
    /// Manage the remote messaging gateway relay (Discord or Slack).
    Gateway {
        #[command(subcommand)]
        action: GatewayAction,
    },
    /// Manage the host daemon: start, status, stop.
    Daemon {
        #[command(subcommand)]
        action: DaemonAction,
    },
    /// Inspect daemon configuration.
    Config {
        #[command(subcommand)]
        action: ConfigAction,
    },
    /// Inspect confinement grants.
    Confine {
        #[command(subcommand)]
        action: ConfineAction,
    },
    /// Start a session running COMMAND and attach to it.
    New {
        #[arg(long)]
        detach: bool,
        #[arg(long)]
        name: Option<String>,
        /// Harness profile. Inferred from the command when omitted: claude, codex and omp are recognised by executable name, anything else is generic. omp delivers through an OMP extension; without it, messages wait (channel_down). codex hosts a private app-server and delivers through it.
        #[arg(long, value_enum)]
        harness: Option<Harness>,
        #[arg(long, value_enum)]
        deliver: Option<Deliver>,
        #[arg(long)]
        no_authorize_peers: bool,
        /// Claude only: deliver by typing into the terminal instead of through a channel.
        #[arg(long)]
        no_channel: bool,
        #[arg(long)]
        confine: bool,
        /// Enable remote human messaging as send-only or bidirectional.
        #[arg(long)]
        remote: Option<String>,
        #[command(flatten)]
        confine_flags: ConfineFlags,
        /// Slash command sequence used by `a2amx reset`; repeatable and ordered.
        #[arg(long)]
        reset: Vec<String>,
        /// Session names authorized to reset this session; repeatable and ordered.
        #[arg(long)]
        control_from: Vec<String>,
        /// Session names whose exit this session is told about.
        #[arg(long)]
        watch: Vec<String>,
        /// Notify this session when watched peers become working after this duration.
        #[arg(long)]
        activity_working_after: Option<String>,
        /// Notify this session when watched peers become idle after this duration.
        #[arg(long)]
        activity_idle_after: Option<String>,
        /// Send this session a digest of its watched peers when it has been idle this long, for example 30m.
        #[arg(long)]
        heartbeat: Option<String>,
        #[arg(trailing_var_arg = true, required = true)]
        command: Vec<String>,
    },
    /// List sessions.
    List {
        /// Also show each session's working directory and command.
        #[arg(long)]
        details: bool,
        /// Keep only sessions whose team name equals NAME.
        #[arg(long)]
        team: Option<String>,
        /// Keep only sessions visible to the named session.
        #[arg(long = "as")]
        viewer: Option<String>,
    },
    /// Start or stop sessions from a team file or NAME=EXECUTABLE arguments.
    Team {
        #[command(subcommand)]
        action: TeamAction,
    },
    /// Attach to a session.
    Attach {
        session: String,
        /// Take control from another attachment.
        #[arg(long)]
        force: bool,
    },
    /// Terminate a session.
    Kill {
        #[arg(required_unless_present = "exited")]
        session: Option<String>,
        /// Remove every exited session without prompting.
        #[arg(long, conflicts_with_all = ["session", "now", "yes"])]
        exited: bool,
        /// Do not ask for confirmation.
        #[arg(long)]
        yes: bool,
        /// Skip the graceful exit and stop at once.
        #[arg(long)]
        now: bool,
    },
    /// Run the target session's configured reset sequence.
    Reset { session: String },
    /// Explain a session's current state and the reasons behind it.
    Explain { session: String },
    /// Print a session's visible screen without attaching.
    Screen {
        session: String,
        /// Keep only the last N visible lines.
        #[arg(long)]
        rows: Option<usize>,
    },
    /// List messages.
    Messages {
        #[arg(long)]
        session: Option<String>,
        #[arg(
            long,
            value_parser = [
                "pending",
                "delivering",
                "submitted",
                "unsubmitted",
                "cancelled",
                "undeliverable"
            ]
        )]
        state: Option<String>,
    },
    /// Cancel a pending message.
    Cancel { message: String },
    /// Run the OMP extension's bridge to the daemon (reads and writes JSON lines on stdio).
    OmpBridge,
    /// Run the MCP server; --channel also delivers messages as Claude Code channel events.
    Mcp {
        #[arg(long)]
        channel: bool,
        /// Serve no tools when this process was not started by an a2amx session.
        #[arg(long)]
        optional: bool,
    },
    /// Render Claude Code or Antigravity's status line and optionally report its quota.
    Statusline {
        /// Report quota without printing the visible line.
        #[arg(long)]
        report: bool,
        /// Status-line payload format.
        #[arg(long, value_enum, default_value = "claude")]
        harness: StatuslineHarness,
    },
    /// Run the prompt-submit hook adapter (reads the harness payload on stdin).
    Hook,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum StatuslineHarness {
    Claude,
    Agy,
}

#[derive(Debug, Subcommand)]
pub enum ConfineAction {
    /// List the named confinement grants.
    List,
    /// Show the confinement mode and grants of running or exited sessions.
    Show {
        /// Session name or id; omit to show every session.
        session: Option<String>,
    },
    /// Print a grants line for the project markers and git remotes found in DIR.
    Suggest {
        /// Project directory; defaults to the current directory.
        dir: Option<PathBuf>,
    },
}

#[derive(Debug, Subcommand)]
pub enum ConfigAction {
    /// Show daemon configuration and value sources.
    Show,
}

#[derive(Debug, Subcommand)]
pub enum DaemonAction {
    /// Start the host daemon.
    Start {
        /// Listen address; repeatable. Defaults to loopback with an OS-chosen port.
        #[arg(long)]
        listen: Vec<std::net::SocketAddr>,
        #[arg(long)]
        host_name: Option<String>,
        /// Keep the daemon in the foreground.
        #[arg(long)]
        foreground: bool,
        /// Seconds the owner remains present after the last interactive attachment ends.
        /// The default comes from daemon.toml, then 60 seconds.
        #[arg(long, env = "A2AMX_OWNER_AWAY_SECS")]
        owner_away_secs: Option<u64>,
    },
    /// Show daemon state and sessions.
    Status,
    /// Stop the daemon. This ends every session.
    Stop {
        /// Do not ask for confirmation.
        #[arg(long)]
        yes: bool,
        /// Skip the graceful exit and stop at once.
        #[arg(long)]
        now: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum GatewayAction {
    /// Start the confined gateway relay.
    Up {
        /// Pair your chat account before starting message delivery.
        #[arg(long)]
        pair: bool,
        /// Run the confined gateway in this terminal until Ctrl-C instead of in the background.
        #[arg(long)]
        foreground: bool,
    },
    /// Stop the background gateway.
    Stop,
    /// Show whether the gateway is running.
    Status,
    /// Read a bot token (or, with --app, a Slack app-level token) from standard input and store it securely.
    Token {
        /// Store a Slack app-level token instead of a bot token.
        #[arg(long)]
        app: bool,
    },
    /// Internal: the unconfined relay that `up` starts inside the sandbox.
    #[command(hide = true)]
    Run {
        /// Pair your chat account before starting message delivery.
        #[arg(long)]
        pair: bool,
        /// Internal pairing step used by `gateway up --pair`.
        #[arg(long, hide = true, conflicts_with = "pair")]
        pair_only: bool,
    },
}
#[derive(Debug, Subcommand)]
pub enum TeamAction {
    /// Show the desired team's session states without changing anything.
    Status {
        /// Team file (default: a2amx.toml in the current directory, else the global team.toml in the a2amx config directory). A file without team is named after its directory.
        #[arg(long)]
        file: Option<PathBuf>,
    },
    /// Start the sessions that are not running.
    Up {
        /// Team file (default: a2amx.toml in the current directory, else the global team.toml in the a2amx config directory). Cannot be combined with NAME=EXECUTABLE items. A file without team is named after its directory.
        #[arg(long, conflicts_with = "items")]
        file: Option<PathBuf>,
        /// Do not attach to any session.
        #[arg(long)]
        detach: bool,
        /// Print the launch plan without starting sessions.
        #[arg(long, conflicts_with_all = ["detach", "items"])]
        dry_run: bool,
        /// Accept auto-detected grants for this run without saving them.
        #[arg(long)]
        yes: bool,
        /// NAME=EXECUTABLE; the first session is attached.
        items: Vec<String>,
    },
    /// Kill the team's sessions, running or exited.
    Down {
        /// Team file (default: a2amx.toml in the current directory, else the global team.toml in the a2amx config directory). Cannot be combined with NAME=EXECUTABLE items. A file without team is named after its directory.
        #[arg(long, conflicts_with = "names")]
        file: Option<PathBuf>,
        /// Session names (default: every name in the team file).
        names: Vec<String>,
        /// Skip the graceful exit and stop at once.
        #[arg(long)]
        now: bool,
    },

    /// Reset the team's sessions (clear their conversations).
    Reset {
        /// Team file (default: a2amx.toml in the current directory, else the global team.toml in the a2amx config directory). Cannot be combined with session names. A file without team is named after its directory.
        #[arg(long, conflicts_with = "names")]
        file: Option<PathBuf>,
        /// Session names (default: every name in the team file).
        names: Vec<String>,
        /// Do not reset this session; repeatable.
        #[arg(long)]
        except: Vec<String>,
        /// Include sessions with a human attachment.
        #[arg(long)]
        include_attached: bool,
        /// Do not ask for confirmation.
        #[arg(long)]
        yes: bool,
    },
}
