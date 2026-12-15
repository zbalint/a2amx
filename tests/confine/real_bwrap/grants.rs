use super::*;

fn real_bwrap_or_skip(what: &str) -> anyhow::Result<Option<PathBuf>> {
    match confine::resolve_bwrap(None) {
        Ok(path) => Ok(Some(path)),
        Err(error) if !require_bwrap() => {
            eprintln!("skipping {what}: {error:#}");
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

fn grant_plan(
    fixture: &Fixture,
    grant: &str,
    path_var: Option<OsString>,
    bwrap: PathBuf,
) -> anyhow::Result<confine::Plan> {
    confine::plan_with_path(
        &ConfineRequest {
            grants: vec![grant.into()],
            ..ConfineRequest::default()
        },
        confine::PlanTarget {
            harness: Harness::Generic,
            cwd: &fixture.cwd,
            host: &fixture.host(),
        },
        path_var,
    )
    .map(|plan| plan.with_bwrap(bwrap))
}

fn run_in_sandbox(
    plan: &confine::Plan,
    script: String,
    what: &str,
) -> anyhow::Result<std::process::ExitStatus> {
    let wrapped = plan.wrap(vec!["sh".into(), "-c".into(), script])?;
    Command::new(&wrapped[0])
        .args(&wrapped[1..])
        .status()
        .context(format!("run {what}"))
}

#[test]
fn ssh_grant_runs_ssh_query_through_bwrap() -> anyhow::Result<()> {
    let Some(bwrap) = real_bwrap_or_skip("SSH bwrap probe")? else {
        return Ok(());
    };
    match Command::new("ssh").arg("-V").output() {
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            eprintln!("skipping SSH bwrap probe: ssh is not installed");
            return Ok(());
        }
        Err(error) => return Err(error).context("probe ssh availability"),
    }
    let fixture = Fixture::new();
    let plan = grant_plan(&fixture, "ssh", std::env::var_os("PATH"), bwrap)?;
    let wrapped = plan.wrap(vec!["ssh".into(), "-G".into(), "example.invalid".into()])?;
    match Command::new(&wrapped[0]).args(&wrapped[1..]).status() {
        Ok(status) => {
            assert_eq!(status.code(), Some(0));
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            eprintln!("skipping SSH bwrap probe: ssh is not installed");
        }
        Err(error) => return Err(error).context("run SSH bwrap probe"),
    }
    Ok(())
}

#[test]
fn real_bubblewrap_cargo_grant_keeps_credentials_and_bin_protected() -> anyhow::Result<()> {
    let fixture = Fixture::new();
    let cargo = fixture.home.join(".cargo");
    let credentials = cargo.join("credentials.toml");
    let cargo_bin = cargo.join("bin");
    std::fs::create_dir_all(&cargo_bin)?;
    std::fs::write(&credentials, "credentials")?;
    std::fs::write(cargo_bin.join("installed"), "binary")?;
    let Some(bwrap) = real_bwrap_or_skip("cargo grant bwrap test")? else {
        return Ok(());
    };
    let path_var = OsString::from(format!("{}:/usr/bin", cargo_bin.display()));
    let plan = grant_plan(&fixture, "cargo", Some(path_var), bwrap)?;
    let new_file = cargo.join("new");
    let bin_file = cargo_bin.join("new");
    let script = format!(
        "set -eu; test ! -s '{}'; ! printf x > '{}'; ! printf x > '{}'; printf y > '{}'",
        credentials.display(),
        credentials.display(),
        bin_file.display(),
        new_file.display()
    );
    let status = run_in_sandbox(&plan, script, "cargo grant bwrap probe")?;
    assert_eq!(status.code(), Some(0));
    assert_eq!(std::fs::read_to_string(&credentials)?, "credentials");
    assert_eq!(std::fs::read_to_string(&new_file)?, "y");
    assert!(!bin_file.exists());
    Ok(())
}

#[test]
fn real_bubblewrap_hides_nested_credentials_but_allows_cache_writes() -> anyhow::Result<()> {
    let fixture = Fixture::new();
    let cargo = fixture.home.join(".cargo");
    std::fs::create_dir_all(&cargo)?;
    std::fs::write(cargo.join("credentials.toml"), "credentials")?;
    std::fs::write(fixture.cwd.join("Cargo.toml"), "")?;
    let Some(bwrap) = real_bwrap_or_skip("nested credential bwrap test")? else {
        return Ok(());
    };
    let plan = grant_plan(&fixture, "cargo", None, bwrap)?;
    let credentials = cargo.join("credentials.toml");
    let new_file = cargo.join("new");
    let script = format!(
        "set -eu; test ! -s '{}'; printf x > '{}'",
        credentials.display(),
        new_file.display()
    );
    let status = run_in_sandbox(&plan, script, "nested credential bwrap probe")?;
    assert_eq!(status.code(), Some(0));
    assert_eq!(std::fs::read_to_string(&credentials)?, "credentials");
    assert_eq!(std::fs::read_to_string(&new_file)?, "x");
    Ok(())
}

#[test]
fn real_bubblewrap_cache_grant_hides_the_token_and_writes_the_cache() -> anyhow::Result<()> {
    let fixture = Fixture::new();
    let cache = fixture.home.join(".cache");
    let token = cache.join("huggingface/token");
    std::fs::create_dir_all(token.parent().expect("token parent"))?;
    std::fs::write(&token, "token")?;
    let Some(bwrap) = real_bwrap_or_skip("cache grant bwrap test")? else {
        return Ok(());
    };
    let plan = grant_plan(&fixture, "cache", None, bwrap)?;
    let new_file = cache.join("new");
    let script = format!(
        "set -eu; test ! -s '{}'; printf x > '{}'",
        token.display(),
        new_file.display()
    );
    let status = run_in_sandbox(&plan, script, "cache grant bwrap probe")?;
    assert_eq!(status.code(), Some(0));
    assert_eq!(std::fs::read_to_string(&token)?, "token");
    assert_eq!(std::fs::read_to_string(&new_file)?, "x");
    Ok(())
}
