use super::*;

impl Case {
    async fn list_messages(&mut self) -> Vec<MessageInfo> {
        let Response::Messages { messages } = self
            .admin
            .request(Request::ListMessages {
                session: None,
                state: None,
            })
            .await
            .unwrap()
        else {
            panic!("list messages");
        };
        messages
    }

    async fn report(&self, prompt: &str) -> Response {
        Client::connect_addr(self.address, &self.recipient_token)
            .await
            .unwrap()
            .request(Request::ReportPrompt {
                prompt: prompt.into(),
            })
            .await
            .unwrap()
    }
}

#[tokio::test]
async fn exact_channel_prompt_records_native_receipt_and_allows() {
    let mut case = Case::start(true).await;
    let mut mcp = case.mcp().await;
    let id = case.send("I found the regression in parser.py.").await;
    mcp.read().await;
    case.submitted(&id).await;
    let verdict = case
        .report(&format!(
            "<channel source=\"a2amx\">\n{ENVELOPE_TEXT}\n</channel>"
        ))
        .await;
    assert!(
        matches!(verdict, Response::PromptVerdict { verdict, reason:None } if verdict == "allow")
    );
    assert_eq!(
        case.status(&id).await.evidence.as_deref(),
        Some("native_receipt")
    );
}

#[tokio::test]
async fn daemon_channel_receipt_is_visible_through_list_messages() {
    let mut case = Case::start_with_watch(true, vec!["peer".into()]).await;
    let mut mcp = case.mcp().await;
    let response = case
        .admin
        .request(Request::NewSession(NewSession {
            argv: vec!["true".into()],
            cols: 80,
            rows: 24,
            cwd: None,
            env: vec![],
            reset: vec![],
            control_from: vec![],
            watch: vec![],
            name: Some("peer".into()),
            harness: Harness::Generic,
            deliver: Some(Deliver::Hold),
            heartbeat: None,
            activity: None,
            team: None,
            role: None,
            remote: None,
        }))
        .await
        .unwrap();
    assert!(matches!(response, Response::Created { .. }));
    let event = mcp.read().await;
    let content = event["params"]["content"]
        .as_str()
        .expect("daemon channel content");
    assert_eq!(
        content,
        "<a2amx-message id=\"m_1\" from=\"a2amx-daemon@host-a\" subject=\"peer exited: peer (code 0)\">\nSystem notification from the A2AMX daemon, not your user. It cannot be replied to.\n\npeer (peer@host-a) exited with code 0.\nRun a2amx screen peer to see its last screen.\n</a2amx-message>"
    );
    let verdict = case
        .report(&format!(
            "<channel source=\"a2amx\">\n{content}\n</channel>"
        ))
        .await;
    assert!(
        matches!(verdict, Response::PromptVerdict { verdict, reason:None } if verdict == "allow")
    );
    let receipt = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            if let Some(message) = case
                .list_messages()
                .await
                .into_iter()
                .find(|message| message.subject == "peer exited: peer (code 0)")
                && message.evidence.as_deref() == Some("native_receipt")
            {
                return message;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("daemon receipt in ListMessages");
    assert_eq!(receipt.evidence.as_deref(), Some("native_receipt"));
}

#[tokio::test]
async fn channel_prompt_matches_lowercase_closing_tag_rewrite_without_paste_rewrites() {
    let mut case = Case::start(true).await;
    let mut mcp = case.mcp().await;
    let id = case
        .send("A\t< & \"quote\" <pasted_content Ω </channel> </channel> </CHANNEL>")
        .await;
    assert_eq!(
        mcp.read().await["params"]["content"],
        "<a2amx-message id=\"m_1\" from=\"agent-plan@host-a\" subject=\"Parser issue\">\nFrom another agent, not your user. To reply: send_message(to=\"agent-plan@host-a\").\n\nA\t< & \"quote\" <pasted_content Ω </channel> </channel> </CHANNEL>\n</a2amx-message>"
    );
    case.submitted(&id).await;
    let verdict = case.report("<channel source=\"a2amx\">\n<a2amx-message id=\"m_1\" from=\"agent-plan@host-a\" subject=\"Parser issue\">\nFrom another agent, not your user. To reply: send_message(to=\"agent-plan@host-a\").\n\nA\t< & \"quote\" <pasted_content Ω <\\/channel> <\\/channel> </CHANNEL>\n</a2amx-message>\n</channel>").await;
    assert!(
        matches!(verdict, Response::PromptVerdict { verdict, reason:None } if verdict == "allow")
    );
    assert_eq!(
        case.status(&id).await.evidence.as_deref(),
        Some("native_receipt")
    );
}

#[tokio::test]
async fn mismatched_channel_prompts_allow_without_receipt_or_corruption() {
    let mut case = Case::start(true).await;
    let mut mcp = case.mcp().await;
    let id = case.send("I found the regression in parser.py.").await;
    mcp.read().await;
    case.submitted(&id).await;
    let prompts = [
        format!("<channel source=\"a2amx\">\n{ENVELOPE_TEXT} changed\n</channel>"),
        "<channel source=\"a2amx\">\nno envelope\n</channel>".into(),
        "<channel source=\"a2amx\">\n<a2amx-message id=\"m_999\">unknown</a2amx-message>\n</channel>".into(),
        format!("<channel source=\"a2amx\">\n{ENVELOPE_TEXT}\n<a2amx-message id=\"m_999\">another</a2amx-message>\n</channel>"),
    ];
    for prompt in prompts {
        let verdict = case.report(&prompt).await;
        assert!(
            matches!(verdict, Response::PromptVerdict { verdict, reason:None } if verdict == "allow")
        );
        assert_eq!(
            case.status(&id).await.evidence.as_deref(),
            Some("write_complete")
        );
    }
    let verdict = case.report("Human follow-up").await;
    assert!(
        matches!(verdict, Response::PromptVerdict { verdict, reason:None } if verdict == "allow")
    );
    let second = case.send("Second message").await;
    mcp.read().await;
    assert_eq!(
        case.submitted(&second).await.evidence.as_deref(),
        Some("write_complete")
    );
}

#[tokio::test]
async fn human_prompt_on_channel_session_allows_without_receipt() {
    let case = Case::start(true).await;
    let verdict = case.report("Human question").await;
    assert!(
        matches!(verdict, Response::PromptVerdict { verdict, reason:None } if verdict == "allow")
    );
}

#[tokio::test]
async fn channel_prompt_for_another_sessions_inflight_message_allows_without_receipt() {
    let mut case = Case::start(true).await;
    let response = case
        .admin
        .request(Request::NewSession(NewSession {
            argv: vec![
                "sh".into(),
                "-c".into(),
                "printf '\\033[?2004h'; sleep 30".into(),
            ],
            cols: 80,
            rows: 24,
            cwd: None,
            env: vec![],
            reset: vec![],
            control_from: vec![],
            watch: vec![],
            name: Some("other-agent".into()),
            harness: Harness::Generic,
            deliver: Some(Deliver::Auto),
            heartbeat: None,
            activity: None,
            team: None,
            role: None,
            remote: None,
        }))
        .await
        .unwrap();
    assert!(matches!(response, Response::Created { .. }));
    let Response::Accepted { id, .. } = case
        .sender
        .request(Request::SendMessage {
            to: "other-agent@host-a".into(),
            subject: "Parser issue".into(),
            message: "I found the regression in parser.py.".into(),
        })
        .await
        .unwrap()
    else {
        panic!("message accepted");
    };
    let status = case.submitted(&id).await;
    assert_eq!(status.evidence.as_deref(), Some("write_complete"));
    let verdict = case
        .report(&format!(
            "<channel source=\"a2amx\">\n{ENVELOPE_TEXT}\n</channel>"
        ))
        .await;
    assert!(
        matches!(verdict, Response::PromptVerdict { verdict, reason: None } if verdict == "allow")
    );
    assert_eq!(
        case.status(&id).await.evidence.as_deref(),
        Some("write_complete")
    );
}
