use super::*;

/// The daemon refuses `session` with exactly `expected`.
async fn assert_new_session_refused(client: &mut Client, session: NewSession, expected: &str) {
    assert_eq!(
        client.request(Request::NewSession(session)).await.unwrap(),
        Response::Error {
            message: expected.into()
        },
        "{expected}"
    );
}

mod launch;
mod registry;
mod validation;
