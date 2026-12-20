use super::*;

async fn assert_viewer_mouse_is_not_forwarded(top_rows: Option<u16>) -> anyhow::Result<()> {
    let (dir, daemon, server) = start_fake_daemon(top_rows).await?;
    let mut attached = PtyHarness::spawn(&cli_args(dir.path(), &["attach", "s1"]), dir.path())?;
    attached.wait_for_text("ALPHA", WAIT)?;
    attached.send(&[2, b'v'])?;
    daemon
        .wait_for_frame(ClientFrame::Mode { viewer: true })
        .await;
    let resize_count = daemon.count_frames(|frame| matches!(frame, ClientFrame::Resize { .. }));
    if top_rows == Some(0) {
        attached.send(&[2, b's'])?;
        eventually(|| {
            let count = daemon.count_frames(|frame| matches!(frame, ClientFrame::Resize { .. }));
            async move { (count == resize_count + 1).then_some(()) }
        })
        .await;
    }
    let expected_resize_count = resize_count + usize::from(top_rows == Some(0));

    let raw_before_mouse = attached.raw_output().to_vec();
    attached.send(b"\x1b[<0;10;5M\x1b[<0;10;5m\x1b[<35;10;5M")?;
    attached.send(b"\x1b[<64;10;5M")?;
    eventually(|| {
        let changed = attached.raw_output().len() > raw_before_mouse.len();
        async move { changed.then_some(()) }
    })
    .await;
    attached.wait_for_text("[scroll: q to exit]", WAIT)?;
    let raw_after_mouse = attached.raw_output();
    let suffix = &raw_after_mouse[raw_before_mouse.len()..];
    assert!(
        !suffix
            .windows(b"VIEW MODE".len())
            .any(|window| window == b"VIEW MODE"),
        "complete mouse report showed the viewer overlay in raw output"
    );
    attached.wait_for_text("[scroll: q to exit]", WAIT)?;
    assert!(
        !attached.screen_text().contains("VIEW MODE"),
        "mouse report showed the viewer overlay"
    );
    assert!(
        !daemon
            .frames()
            .iter()
            .any(|frame| matches!(frame, ClientFrame::Input(_))),
        "viewer forwarded a mouse frame: {:?}",
        daemon.frames()
    );
    assert_eq!(
        daemon.count_frames(|frame| matches!(frame, ClientFrame::Resize { .. })),
        expected_resize_count,
        "viewer status toggle or mouse path resized the daemon: {:?}",
        daemon.frames()
    );
    attached.send(b"q")?;
    attached.wait_for_text("ALPHA", WAIT)?;
    attached.send(&[2, b'd'])?;
    attached.wait_for_text("[detached from s1]", WAIT)?;
    assert_eq!(attached.wait_exit(WAIT)?, 0);
    server.abort();
    let _ = server.await;
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn viewer_team_click_acts_on_release_and_keeps_viewer_mode() -> anyhow::Result<()> {
    let (dir, daemon, server) = start_fake_daemon(None).await?;
    let mut attached = PtyHarness::spawn(&cli_args(dir.path(), &["attach", "s1"]), dir.path())?;
    attached.wait_for_text("ALPHA", WAIT)?;
    attached.send(&[2, b'v'])?;
    daemon
        .wait_for_frame(ClientFrame::Mode { viewer: true })
        .await;
    attached.send(b"\x1b[<0;30;1M\x1b[<0;30;1m")?;
    attached.wait_for_text("BETA", WAIT)?;
    let attaches = daemon.attach_viewers();
    assert_eq!(attaches.get(1).map(|(_, viewer)| *viewer), Some(true));
    assert!(
        !daemon
            .frames()
            .iter()
            .any(|frame| matches!(frame, ClientFrame::Input(_))),
        "viewer team click forwarded input: {:?}",
        daemon.frames()
    );
    attached.send(&[2, b'd'])?;
    attached.wait_for_text("[detached from s2]", WAIT)?;
    assert_eq!(attached.wait_exit(WAIT)?, 0);
    server.abort();
    let _ = server.await;
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn viewer_mouse_reports_are_dropped_with_and_without_team_rows() -> anyhow::Result<()> {
    assert_viewer_mouse_is_not_forwarded(None).await?;
    assert_viewer_mouse_is_not_forwarded(Some(0)).await?;
    Ok(())
}
