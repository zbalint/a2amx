use super::*;

mod plan;
mod setup;
mod validation;
mod wrap;

fn plan_for(
    fixture: &Fixture,
    harness: Harness,
    request: ConfineRequest,
) -> anyhow::Result<confine::Plan> {
    confine::plan(&request, harness, &fixture.cwd, &fixture.host())
}

fn canon(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).expect("canonical path")
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}
