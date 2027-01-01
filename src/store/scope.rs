/// One session within one daemon run.
#[derive(Debug, Clone)]
pub(crate) struct BootSession {
    pub(crate) boot: String,
    pub(crate) session: String,
}

impl BootSession {
    pub(crate) fn new(boot: &str, session: &str) -> Self {
        Self {
            boot: boot.to_owned(),
            session: session.to_owned(),
        }
    }
}

/// Which open messages fail together.
#[derive(Debug, Clone)]
pub(crate) enum FailScope {
    Boot(String),
    Recipient(BootSession),
}

/// Which messages a listing covers.
#[derive(Debug, Clone)]
pub(crate) enum ListScope {
    AllHistory,
    Recipient(BootSession),
}
